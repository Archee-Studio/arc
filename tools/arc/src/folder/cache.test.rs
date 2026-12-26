use std::cell::Cell;

use arc_design::{Ask, Library, Value, attempt, design};

use super::Shelf;
use super::key;
use super::through;
use super::through_geo;

const SHAFT: &str = include_str!("../../tests/parts/shaft.arcl");

fn loaded(text: &str) -> Library {
    let owned = text.to_owned();
    Library::load("shaft.arcl", &|_| Some(owned.clone()))
        .unwrap_or_else(|_| panic!("the shaft reads"))
}

fn shelf() -> (tempfile::TempDir, Shelf) {
    let dir = tempfile::tempdir().unwrap_or_else(|_| panic!("a temp dir"));
    let shelf = Shelf::at(dir.path().join("solve"), 1 << 30);
    (dir, shelf)
}

#[test]
fn a_hit_gives_back_the_same_design_without_a_solve() {
    let (_dir, shelf) = shelf();
    let library = loaded(SHAFT);
    let found = key("build", &library, None, &Ask::default());
    let solves = Cell::new(0);
    let solve = || {
        solves.set(solves.get() + 1);
        design(&library, None)
    };
    let first = through(Some(&shelf), found.as_deref(), solve);
    let first = first.unwrap_or_else(|_| panic!("the shaft works out"));
    let again = through(Some(&shelf), found.as_deref(), || {
        solves.set(solves.get() + 1);
        design(&library, None)
    });
    let again = again.unwrap_or_else(|_| panic!("the shaft comes back"));
    assert_eq!(solves.get(), 1);
    assert_eq!(again, first);
    let json = |solved: &super::Solved| serde_json::to_string(&solved.0).unwrap_or_default();
    assert_eq!(json(&again), json(&first));
}

#[test]
fn any_edit_to_an_input_is_a_miss() {
    let library = loaded(SHAFT);
    let ask = Ask::default();
    let base = key("build", &library, None, &ask);
    assert!(base.is_some());
    let edited = loaded(&format!("{SHAFT}\n"));
    assert_ne!(key("build", &edited, None, &ask), base);
    assert_ne!(key("other", &library, None, &ask), base);
    assert_ne!(key("build", &library, Some("shaft"), &ask), base);
    let light = Ask {
        light: true,
        ..Ask::default()
    };
    assert_ne!(key("build", &library, None, &light), base);
    let custom_hints = Ask {
        hints: &["custom"],
        ..Ask::default()
    };
    assert_ne!(key("build", &library, None, &custom_hints), base);
    assert_eq!(key("build", &library, None, &ask), base);
}

#[test]
fn a_broken_entry_is_a_miss_and_is_dropped() {
    let (_dir, shelf) = shelf();
    let name = "0".repeat(64);
    let _made = std::fs::create_dir_all(&shelf.dir);
    let _wrote = std::fs::write(shelf.path(&name), b"not cbor");
    assert!(shelf.get(&name).is_none());
    assert!(!shelf.path(&name).exists());
}

#[test]
fn an_entry_under_another_key_is_a_miss() {
    let (_dir, shelf) = shelf();
    let library = loaded(SHAFT);
    let (design, bodies) = design(&library, None).unwrap_or_else(|_| panic!("the shaft works out"));
    shelf.put("a", &design, &bodies);
    let _moved = std::fs::rename(shelf.path("a"), shelf.path("b"));
    assert!(shelf.get("b").is_none());
}

#[test]
fn the_oldest_entries_go_first_past_the_cap() {
    let dir = tempfile::tempdir().unwrap_or_else(|_| panic!("a temp dir"));
    let library = loaded(SHAFT);
    let (design, bodies) = design(&library, None).unwrap_or_else(|_| panic!("the shaft works out"));
    let roomy = Shelf::at(dir.path().to_path_buf(), u64::MAX);
    roomy.put("old", &design, &bodies);
    let size = std::fs::metadata(roomy.path("old")).map_or(0, |meta| meta.len());
    let past = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    if let Ok(file) = std::fs::File::options().write(true).open(roomy.path("old")) {
        let _set = file.set_modified(past);
    }
    let tight = Shelf::at(dir.path().to_path_buf(), size + size / 2);
    tight.put("new", &design, &bodies);
    assert!(!tight.path("old").exists());
    assert!(tight.get("new").is_some());
}

#[test]
fn off_turns_the_shelf_away() {
    assert!(super::place(Some("off".into())).is_none());
    let asked = super::place(Some("/tmp/arc-solve".into()));
    assert_eq!(asked, Some("/tmp/arc-solve".into()));
}

#[test]
fn geo_hit_patches_cad_metadata_without_full_solve() {
    let (_dir, shelf) = shelf();
    let v1 = SHAFT.replace(
        "cad = { turn = -90 deg }",
        "cad = { turn = -90 deg, title = \"v1\", notes = [\"note-1\"] }\n  dossier = { revision = \"A\" }",
    );
    let v2 = SHAFT.replace(
        "cad = { turn = -90 deg }",
        "cad = { turn = -90 deg, title = \"v2\", notes = [\"note-2\"] }\n  dossier = { revision = \"B\" }",
    );
    assert_ne!(v1, SHAFT);
    assert_ne!(v2, v1);

    let ask = Ask::default();
    let lib1 = loaded(&v1);
    let full = Cell::new(0);
    let light = Cell::new(0);
    let first = through_geo(
        Some(&shelf),
        "build",
        &lib1,
        None,
        &ask,
        || {
            full.set(full.get() + 1);
            attempt(&lib1, None, &ask)
        },
        |light_ask| {
            light.set(light.get() + 1);
            attempt(&lib1, None, light_ask)
        },
    )
    .unwrap_or_else(|_| panic!("v1 solves"));
    assert_eq!((full.get(), light.get()), (1, 0));

    let lib2 = loaded(&v2);
    let second = through_geo(
        Some(&shelf),
        "build",
        &lib2,
        None,
        &ask,
        || {
            full.set(full.get() + 1);
            attempt(&lib2, None, &ask)
        },
        |light_ask| {
            light.set(light.get() + 1);
            attempt(&lib2, None, light_ask)
        },
    )
    .unwrap_or_else(|_| panic!("v2 patches"));
    assert_eq!((full.get(), light.get()), (1, 1));
    assert_eq!(second.1, first.1);
    assert_eq!(
        second.0.root.hint("cad", "title").and_then(Value::text),
        Some("v2")
    );
    assert_eq!(
        second
            .0
            .root
            .hint("dossier", "revision")
            .and_then(Value::text),
        Some("B")
    );
    let note = match second.0.root.hint("cad", "notes") {
        Some(Value::List(items)) => items.first().and_then(Value::text),
        _ => None,
    };
    assert_eq!(note, Some("note-2"));

    let repeat = through_geo(
        Some(&shelf),
        "build",
        &lib2,
        None,
        &ask,
        || {
            full.set(full.get() + 1);
            attempt(&lib2, None, &ask)
        },
        |light_ask| {
            light.set(light.get() + 1);
            attempt(&lib2, None, light_ask)
        },
    )
    .unwrap_or_else(|_| panic!("v2 repeat hits exact"));
    assert_eq!((full.get(), light.get()), (1, 1));
    assert_eq!(repeat.1, first.1);

    let v3 = SHAFT.replace("length = 80 mm", "length = 95 mm");
    assert_ne!(v3, SHAFT);
    let lib3 = loaded(&v3);
    let _third = through_geo(
        Some(&shelf),
        "build",
        &lib3,
        None,
        &ask,
        || {
            full.set(full.get() + 1);
            attempt(&lib3, None, &ask)
        },
        |light_ask| {
            light.set(light.get() + 1);
            attempt(&lib3, None, light_ask)
        },
    )
    .unwrap_or_else(|_| panic!("v3 misses"));
    assert_eq!((full.get(), light.get()), (2, 1));
}

#[test]
fn get_geo_keeps_file_on_geo_hex_mismatch_and_keys_swaps() {
    let (_dir, shelf) = shelf();
    let lib = loaded(SHAFT);
    let ask_a = Ask {
        swaps: vec![
            (arc_design::Spot { file: 0, start: 10 }, 1.0),
            (arc_design::Spot { file: 0, start: 20 }, 2.0),
        ],
        ..Ask::default()
    };
    let ask_a_reordered = Ask {
        swaps: vec![
            (arc_design::Spot { file: 0, start: 20 }, 2.0),
            (arc_design::Spot { file: 0, start: 10 }, 1.0),
        ],
        ..Ask::default()
    };
    let ask_b = Ask {
        swaps: vec![(arc_design::Spot { file: 0, start: 10 }, 3.0)],
        ..Ask::default()
    };
    let ka = key("build", &lib, None, &ask_a);
    let ka2 = key("build", &lib, None, &ask_a_reordered);
    let kb = key("build", &lib, None, &ask_b);
    assert!(ka.is_some());
    assert_eq!(ka, ka2);
    assert_ne!(ka, kb);

    let (design, bodies) = design(&lib, None).unwrap_or_else(|_| panic!("shaft solves"));
    let k = ka.unwrap_or_default();
    shelf.put_geo(&k, "aaa", None, &design, &bodies);
    assert!(shelf.path(&k).exists());
    assert!(shelf.get_geo(&k, "bbb").is_none());
    assert!(shelf.path(&k).exists());
    assert!(shelf.get_geo(&k, "aaa").is_some());
}
