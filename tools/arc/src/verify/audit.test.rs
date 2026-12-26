use super::{compute, format_text};

#[test]
fn computes_quality_metrics_on_single_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("sample.arcl");
    let long_line = format!("  note_text = \"{}\"", "x".repeat(130));
    let src = format!(
        "arc 0.1.0\n// top comment\n\npart housing {{\n  in bore = 40 mm given \"bearing seat\"\n  in wall = 10 mm\n  let pad = 5 mm\n  body = block {{ length = 100 mm, width = 60 mm, height = wall }}\n  datum = 12 mm assumed \"fixture stop\"\n{long_line}\n  join body on body\n  check bore >= 20 mm\n  check wall >= 5 mm\n}}\n"
    );
    std::fs::write(&file, src).unwrap();

    let report = compute(file.to_str().unwrap_or_default()).unwrap();
    assert_eq!(report.files, 1);
    assert_eq!(report.comment_lines, 1);
    assert_eq!(report.inputs_total, 2);
    assert_eq!(report.provenance_tagged, 1);
    assert!((report.provenance_pct - 50.0).abs() < 1e-6);
    assert_eq!(report.parts_total, 1);
    assert_eq!(report.checks_total, 2);
    assert!((report.check_density - 2.0).abs() < 1e-6);
    assert_eq!(report.join_count, 1);
    assert_eq!(report.magic_length_literals, 4);
    assert_eq!(report.mm_token_count, 8);
    assert_eq!(report.lines_gt_120, 1);
    assert!(report.max_line_len > 120);

    let text = format_text(&report);
    assert!(text.contains("provenance_pct"));
    assert!(text.contains("50.0%"));
    assert!(text.contains("magic_length_literals"));
    assert!(text.contains("check_density"));
    assert!(text.contains("lines_gt_120"));
}

#[test]
fn computes_folder_metrics_with_zero_inputs() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("a.arcl"),
        "arc 0.1.0\npart a {\n  body = block { length = 10 mm, width = 10 mm, height = 10 mm }\n}\n",
    )
    .unwrap();
    let report = compute(dir.path().to_str().unwrap_or_default()).unwrap();
    assert_eq!(report.files, 1);
    assert_eq!(report.inputs_total, 0);
    assert!((report.provenance_pct - 100.0).abs() < 1e-6);
    assert_eq!(report.magic_length_literals, 3);
}

#[test]
fn strict_audit_fails_on_lint_warnings_and_reports_effects() {
    let dir = tempfile::tempdir().unwrap();
    let dirty = dir.path().join("dirty.arcl");
    std::fs::write(
        &dirty,
        "arc 0.1.0\npart housing {\n  material = \"GX15\"\n  cad = { medium = \"oil\" }\n  x = missing_var\n  body = block { length = 20 mm, width = 20 mm, height = 20 mm }\n}\n",
    )
    .unwrap();
    let path = dirty.to_str().unwrap();
    let (text, ok_non_strict) =
        super::run_with_policy(path, super::Format::Text, super::Gate::Normal).unwrap();
    assert!(ok_non_strict);
    assert!(text.contains("effects_unhandled"), "{text}");
    assert!(text.contains("effect [cast]"), "{text}");
    assert!(text.contains("effect [lubricated]"), "{text}");

    let (_, ok_strict) =
        super::run_with_policy(path, super::Format::Text, super::Gate::Strict).unwrap();
    assert!(!ok_strict, "strict audit must fail on lint warnings");

    let clean = dir.path().join("clean.arcl");
    std::fs::write(
        &clean,
        "arc 0.1.0\npart p {\n  body = block { length = 10 mm, width = 10 mm, height = 10 mm }\n}\n",
    )
    .unwrap();
    let (_, clean_strict) = super::run_with_policy(
        clean.to_str().unwrap(),
        super::Format::Text,
        super::Gate::Strict,
    )
    .unwrap();
    assert!(clean_strict, "clean file should pass strict audit");
}
