use arc_syntax::MachineFix;

use super::{apply_machine_fixes, compute_fix, unified_diff};

#[test]
fn applies_non_overlapping_edits_back_to_front() {
    let text = "arc 0.1.0\npart p { x = 10 mm }\n";
    let fixes = vec![
        MachineFix {
            title: "import std/bolt".to_owned(),
            file: "p.arcl".to_owned(),
            start: 10,
            end: 10,
            replacement: "use std/bolt\n".to_owned(),
        },
        MachineFix {
            title: "bump x".to_owned(),
            file: "p.arcl".to_owned(),
            start: 23,
            end: 28,
            replacement: "15 mm".to_owned(),
        },
        MachineFix {
            title: "overlapping ignored".to_owned(),
            file: "p.arcl".to_owned(),
            start: 22,
            end: 27,
            replacement: "99 mm".to_owned(),
        },
    ];
    let (updated, applied) = apply_machine_fixes(text, &fixes);
    assert_eq!(applied.len(), 2, "{applied:?}");
    assert_eq!(updated, "arc 0.1.0\nuse std/bolt\npart p { x = 15 mm }\n");
}

#[test]
fn dry_run_shows_the_change_and_leaves_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("demo.arcl");
    let src = "arc 0.1.0\npart demo {\n  b = taper_bearing { }\n  hole = cylinder { d = 8 mm, length = 10 mm, cut = true }\n  body = block { length = 20 mm, width = 20 mm, height = 20 mm }\n}\n";
    std::fs::write(&file, src).unwrap();
    let display = file.to_string_lossy().replace('\\', "/");

    let (updated, summary) = compute_fix(&file, &display, src, super::RunMode::DryRun).unwrap();
    assert!(summary.changed);
    assert!(summary.formatted);
    assert!(updated.contains("cut hole = cylinder"), "{updated}");
    assert!(summary.diff.contains("+  cut hole"), "{}", summary.diff);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), src);
}

#[test]
fn unified_diff_is_empty_when_unchanged() {
    assert!(unified_diff("a.arcl", "same\n", "same\n").is_empty());
}
