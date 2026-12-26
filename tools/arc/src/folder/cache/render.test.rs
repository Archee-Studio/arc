use std::time::{Duration, SystemTime};

use super::Kept;
use super::Shelf;
use super::entry_key;
use super::sheet_base;
use super::solid_base;
use arc_design::{Library, design};

const SHAFT: &str = include_str!("../../../tests/parts/shaft.arcl");

fn solve(text: &str) -> (arc_design::Design, Vec<arc_solid::Body>) {
    let owned = text.to_owned();
    let lib = Library::load("shaft.arcl", &|_| Some(owned.clone()))
        .unwrap_or_else(|_| panic!("shaft parses"));
    design(&lib, None).unwrap_or_else(|_| panic!("shaft solves"))
}

#[test]
fn roundtrip_and_miss_on_corrupt_or_renamed_entry() {
    let dir = tempfile::tempdir().unwrap_or_else(|_| panic!("temp dir"));
    let shelf = Shelf::at(dir.path().to_path_buf(), 1 << 24);
    let key = entry_key("flat", "base", "dxf");
    let notes = vec!["note one".to_owned()];
    shelf.put(&Kept {
        key: &key,
        bytes: b"payload",
        about: "A4 at scale 1:1",
        notes: &notes,
        lost_a_size: true,
    });
    let hit = shelf.get(&key).unwrap_or_else(|| panic!("cache hit"));
    assert_eq!(hit.bytes, b"payload");
    assert_eq!(hit.about, "A4 at scale 1:1");
    assert_eq!(hit.notes, notes);
    assert!(hit.lost_a_size);

    let moved_key = entry_key("flat", "other", "dxf");
    let _moved = std::fs::rename(shelf.path(&key), shelf.path(&moved_key));
    assert!(shelf.get(&moved_key).is_none());
    assert!(!shelf.path(&moved_key).exists());

    let _wrote = std::fs::write(shelf.path(&key), b"corrupt");
    assert!(shelf.get(&key).is_none());
    assert!(!shelf.path(&key).exists());
}

#[test]
fn oldest_entries_evict_past_cap() {
    let dir = tempfile::tempdir().unwrap_or_else(|_| panic!("temp dir"));
    let roomy = Shelf::at(dir.path().to_path_buf(), u64::MAX);
    roomy.put(&Kept {
        key: "old",
        bytes: &vec![1u8; 2048],
        about: "a",
        notes: &[],
        lost_a_size: false,
    });
    let size = std::fs::metadata(roomy.path("old")).map_or(0, |meta| meta.len());
    let past = SystemTime::now() - Duration::from_secs(60);
    if let Ok(file) = std::fs::File::options().write(true).open(roomy.path("old")) {
        let _set = file.set_modified(past);
    }
    let tight = Shelf::at(dir.path().to_path_buf(), size + size / 2);
    tight.put(&Kept {
        key: "new",
        bytes: &vec![2u8; 2048],
        about: "b",
        notes: &[],
        lost_a_size: false,
    });
    assert!(!tight.path("old").exists());
    assert!(tight.get("new").is_some());
}

#[test]
fn keys_change_with_geometry_source_and_form() {
    let (design, bodies) = solve(SHAFT);
    let base_a = sheet_base(&design, &bodies, Some("arc-source:aaa:shaft.arcl:shaft;"))
        .unwrap_or_else(|| panic!("base_a"));
    let base_b = sheet_base(&design, &bodies, Some("arc-source:bbb:shaft.arcl:shaft;"))
        .unwrap_or_else(|| panic!("base_b"));
    let base_none = sheet_base(&design, &bodies, None).unwrap_or_else(|| panic!("base_none"));
    assert_ne!(base_a, base_b);
    assert_ne!(base_a, base_none);

    assert_ne!(
        entry_key("flat", &base_a, "dxf"),
        entry_key("flat", &base_a, "pdf")
    );
    assert_ne!(
        entry_key("flat", &base_a, "png"),
        entry_key("flat", &base_a, "zoom")
    );

    let solid_a = solid_base(&design, &bodies).unwrap_or_else(|| panic!("solid_a"));
    let edited = SHAFT.replace("length = 80 mm", "length = 85 mm");
    let (design2, bodies2) = solve(&edited);
    let solid_b = solid_base(&design2, &bodies2).unwrap_or_else(|| panic!("solid_b"));
    assert_ne!(solid_a, solid_b);
}

#[test]
fn non_geometry_edits_keep_solid_and_sheet_base_stable_on_disk() {
    let dir = tempfile::tempdir().unwrap_or_else(|_| panic!("temp dir"));
    let path = dir.path().join("plate.arcl");
    let path_str = path.to_string_lossy().into_owned();
    let base_src = "arc 0.1.0\n\npart plate {\n  in l = 80 mm\n  body = cylinder { d = 40 mm, length = l }\n  cad = { title = \"T1\", notes = [\"N1\"] }\n  dossier = { rev = \"A\" }\n}\n\nneed n1 {\n  must = \"hold load\"\n  given_by = \"person\"\n  verified_by = \"test\"\n}\n";
    let comment_and_need = "arc 0.1.0\n\npart plate {\n  in l = 80 mm\n  body = cylinder { d = 40 mm, length = l }\n  cad = { title = \"T1\", notes = [\"N1\"] }\n  dossier = { rev = \"B\" }\n}\n\nneed n1 {\n  must = \"hold revised load\"\n  given_by = \"person\"\n  verified_by = \"test\"\n}\n";
    let cad_edit = "arc 0.1.0\n\npart plate {\n  in l = 80 mm\n  body = cylinder { d = 40 mm, length = l }\n  cad = { title = \"T2\", notes = [\"N2\"] }\n  dossier = { rev = \"B\" }\n}\n\nneed n1 {\n  must = \"hold revised load\"\n  given_by = \"person\"\n  verified_by = \"test\"\n}\n";
    let solve_file = |src: &str| {
        std::fs::write(&path, src).unwrap_or_else(|_| panic!("write plate"));
        let lib = crate::folder::find::library(&path_str).unwrap_or_else(|e| panic!("lib: {e}"));
        design(&lib, None).unwrap_or_else(|e| panic!("solve: {e:?}"))
    };

    let (d1, b1) = solve_file(base_src);
    let solid1 = solid_base(&d1, &b1).unwrap_or_else(|| panic!("solid1"));
    let sheet1 = sheet_base(&d1, &b1, None).unwrap_or_else(|| panic!("sheet1"));

    let (d2, b2) = solve_file(comment_and_need);
    let solid2 = solid_base(&d2, &b2).unwrap_or_else(|| panic!("solid2"));
    let sheet2 = sheet_base(&d2, &b2, None).unwrap_or_else(|| panic!("sheet2"));
    assert_eq!(solid1, solid2);
    assert_eq!(sheet1, sheet2);

    let (d3, b3) = solve_file(cad_edit);
    let solid3 = solid_base(&d3, &b3).unwrap_or_else(|| panic!("solid3"));
    let sheet3 = sheet_base(&d3, &b3, None).unwrap_or_else(|| panic!("sheet3"));
    assert_eq!(solid1, solid3);
    assert_ne!(sheet1, sheet3);
}

#[test]
fn an_outline_that_keeps_its_bounds_still_moves_the_keys() {
    let (design, bodies) = solve(SHAFT);
    let mut bent = bodies.clone();
    let shape = bent
        .iter_mut()
        .flat_map(|body| &mut body.leaves)
        .map(|leaf| &mut leaf.shape)
        .next()
        .unwrap_or_else(|| panic!("a leaf"));
    let (arc_solid::Shape::Turn { outline, .. } | arc_solid::Shape::Extrude { outline, .. }) =
        shape;
    let first = outline.vertices.first_mut();
    first.unwrap_or_else(|| panic!("a corner")).y += 0.01;
    assert_ne!(
        sheet_base(&design, &bodies, None),
        sheet_base(&design, &bent, None)
    );
    assert_ne!(solid_base(&design, &bodies), solid_base(&design, &bent));
}
