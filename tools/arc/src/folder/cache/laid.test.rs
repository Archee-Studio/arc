use arc_design::{Library, design};

use super::{compose_on, kept, key};

const SHAFT: &str = include_str!("../../../tests/parts/shaft.arcl");

fn solve(text: &str) -> (arc_design::Design, Vec<arc_solid::Body>) {
    let owned = text.to_owned();
    let library = Library::load("shaft.arcl", &|_| Some(owned.clone()))
        .unwrap_or_else(|_| panic!("shaft parses"));
    design(&library, None).unwrap_or_else(|_| panic!("shaft solves"))
}

#[test]
fn a_kept_sheet_reads_back_exactly_as_laid() {
    let dir = tempfile::tempdir().unwrap_or_else(|_| panic!("temp dir"));
    let (design, bodies) = solve(SHAFT);
    let fresh = compose_on(Some(dir.path()), &design, &bodies);
    let key = key(&design, &bodies).unwrap_or_else(|| panic!("a key"));
    let back = kept(dir.path(), &key).unwrap_or_else(|| panic!("a kept sheet"));
    assert_eq!(back.0, fresh.0);
    let lines = |notes: &[arc_cad::Note]| -> Vec<String> {
        notes.iter().map(|note| note.0.clone()).collect()
    };
    assert_eq!(lines(&back.1), lines(&fresh.1));
}

#[test]
fn any_change_to_the_design_lays_a_new_sheet() {
    let (design, bodies) = solve(SHAFT);
    let mut named = design.clone();
    named.root.name.push('x');
    assert_ne!(key(&design, &bodies), key(&named, &bodies));
    let fewer = bodies.get(1..).unwrap_or_default();
    assert_ne!(key(&design, &bodies), key(&design, fewer));
}

#[test]
fn a_damaged_entry_is_dropped() {
    let dir = tempfile::tempdir().unwrap_or_else(|_| panic!("temp dir"));
    let path = dir.path().join("k.cbor");
    let _wrote = std::fs::write(&path, b"damaged");
    assert!(kept(dir.path(), "k").is_none());
    assert!(!path.exists());
}
