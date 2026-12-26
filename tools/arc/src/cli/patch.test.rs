use super::{PatchMode, PatchSpec, compute_patch};

const SAMPLE: &str = r#"arc 0.1.0
part shaft {
  in d = 20 mm
  let length = 120 mm
  check pos: d > 0 mm
}
"#;

#[test]
fn patches_existing_field_inserts_new_field_and_adds_check() {
    let sets = vec!["d=25 mm".to_owned(), "wall=4 mm".to_owned()];
    let checks = vec!["pos: d > 5 mm".to_owned(), "slender: length > d".to_owned()];
    let spec = PatchSpec {
        part: "shaft",
        sets: &sets,
        checks: &checks,
        joins: &[],
    };
    let (updated, report) = compute_patch("shaft.arcl", SAMPLE, spec, PatchMode::DryRun).unwrap();
    assert!(report.changed);
    assert!(updated.contains("in d = 25 mm"), "{updated}");
    assert!(updated.contains("let wall = 4 mm"), "{updated}");
    assert!(updated.contains("check pos: d > 5 mm"), "{updated}");
    assert!(updated.contains("check slender: length > d"), "{updated}");
    assert!(!report.diff.is_empty());
}

#[test]
fn errors_cleanly_when_part_missing() {
    let sets = vec!["d=10 mm".to_owned()];
    let spec = PatchSpec {
        part: "missing",
        sets: &sets,
        checks: &[],
        joins: &[],
    };
    let err = compute_patch("shaft.arcl", SAMPLE, spec, PatchMode::Apply).unwrap_err();
    assert!(err.contains("part `missing` not found"), "{err}");
    assert!(err.contains("shaft"), "{err}");
}

#[test]
fn patches_join_at_length_on_existing_join() {
    let src = r#"arc 0.1.0
part pin {
  in d = 10 mm
}
part plate {
  in t = 8 mm
}
part asm {
  a = pin {}
  b = plate {}
  join a on b { at = 2 mm }
}
"#;
    let joins = vec!["b=5 mm".to_owned()];
    let spec = PatchSpec {
        part: "asm",
        sets: &[],
        checks: &[],
        joins: &joins,
    };
    let (updated, report) = compute_patch("asm.arcl", src, spec, PatchMode::Apply).unwrap();
    assert!(report.changed);
    assert!(updated.contains("at = 5 mm"), "{updated}");
}

#[test]
fn handles_trailing_backslash_and_raw_strings_with_braces() {
    let src = "arc 0.1.0\npart note_part {\n  let note = \"C:\\dir\\\"\n  let raw = \"\"\"5 } pipe\"\"\"\n  in d = 10 mm\n}\n";
    let sets = vec!["wall=3 mm".to_owned()];
    let spec = PatchSpec {
        part: "note_part",
        sets: &sets,
        checks: &[],
        joins: &[],
    };
    let (updated, report) = compute_patch("note.arcl", src, spec, PatchMode::Apply).unwrap();
    assert!(report.changed);
    assert!(updated.contains("let note = \"C:\\dir\\\""), "{updated}");
    assert!(
        updated.contains("let raw = \"\"\"5 } pipe\"\"\""),
        "{updated}"
    );
    assert!(updated.contains("let wall = 3 mm"), "{updated}");
}
