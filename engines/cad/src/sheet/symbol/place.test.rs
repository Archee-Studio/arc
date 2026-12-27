use std::f64::consts::TAU;
use std::path::PathBuf;

use arc_design::{Library, bodies, design};

use crate::flat::Path2;
use crate::paper::Item;
use crate::sheet::{Sheet, compose};

fn covered(nick: &str, more: &str) -> String {
    format!(
        "arc 0.1.0\nuse std/bearing\n\npart cover {{\n  plate = cylinder {{ d = 100 mm, length = 5 mm }}\n  nick = {nick}\n  join nick in plate.start\n}}\n\npart unit {{\n  cad = {{ views = [\"front\", \"left\"]{more} }}\n  boss = block {{ length = 6 mm, width = 6 mm, height = 6 mm }}\n  join boss on b.inner {{ at = 5 mm, across = 40 mm }}\n  b = bearing {{ size = \"6206\" }}\n  near = cover {{}}\n  far = cover {{}}\n  join near.plate on b.inner {{ at = -8 mm }}\n  join far.plate on b.inner {{ at = 20 mm }}\n}}\n"
    )
}

fn sheet(source: &str) -> Sheet {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../std");
    let library = Library::load("test", &|name| {
        if name == "test" {
            return Some(source.to_owned());
        }
        let stem = name.rsplit('/').next().unwrap_or(name);
        std::fs::read_to_string(root.join(format!("{stem}.arcl"))).ok()
    })
    .unwrap_or_else(|errs| panic!("load failed: {errs:?}"));
    let found = design(&library, None)
        .unwrap_or_else(|errs| panic!("design failed: {errs:?}"))
        .0;
    let made = bodies(&found.root).unwrap_or_else(|errs| panic!("bodies failed: {errs:?}"));
    let none = || Vec::new();
    let (sheet, _) = compose(&found, &made, &none);
    sheet
}

fn balls(sheet: &Sheet) -> usize {
    let whole = |item: &&Item| match item {
        Item::Stroke(stroke) => match stroke.path {
            Path2::Arc { sweep, radius, .. } => (sweep.abs() - TAU).abs() < 1e-3 && radius < 6.0,
            _ => false,
        },
        _ => false,
    };
    sheet.items.iter().filter(whole).count()
}

#[test]
fn a_covered_bearing_is_not_drawn_through_its_cover() {
    let slit = "block { length = 5 mm, width = 12 mm, height = 80 mm, cut = true }";
    let open = "cylinder { d = 60 mm, length = 5 mm, cut = true }";
    let (behind, seen) = (
        balls(&sheet(&covered(slit, ""))),
        balls(&sheet(&covered(open, ""))),
    );
    assert!(seen >= behind + 6, "seen {seen}, behind its cover {behind}");
}

fn between_plates(window: &str) -> String {
    format!(
        "arc 0.1.0\nuse std/bearing\n\npart cover {{\n  plate = cylinder {{ d = 100 mm, length = 5 mm }}\n  nick = cylinder {{ d = 34 mm, length = 5 mm, cut = true }}\n  join nick in plate.start\n}}\n\npart unit {{\n  cad = {{ views = [\"front\", \"left\"]{window} }}\n  boss = block {{ length = 6 mm, width = 6 mm, height = 6 mm }}\n  join boss on b.inner {{ at = -12 mm, across = 40 mm }}\n  b = bearing {{ size = \"6206\" }}\n  near = cover {{}}\n  far = cover {{}}\n  join near.plate on b.inner {{ at = -25 mm }}\n  join far.plate on b.inner {{ at = 36 mm }}\n}}\n"
    )
}

#[test]
fn a_window_beside_a_covered_bearing_does_not_show_it_whole() {
    let window = ", open = [{ of = \"boss\", view = \"left\", r = 14 mm }]";
    let shut = balls(&sheet(&between_plates("")));
    let beside = balls(&sheet(&between_plates(window)));
    assert_eq!(beside, shut);
}
