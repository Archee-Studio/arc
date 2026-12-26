use super::{sig_json, sig_text};

#[test]
fn std_module_sig_is_one_line_per_part_and_compact() {
    let (text, ok) = sig_text("std/wormgear").unwrap();
    assert!(ok);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 5, "{text}");
    assert!(text.len() <= 1536, "len={} > 1536:\n{text}", text.len());
    for part in [
        "worm_plan(",
        "worm_hold(",
        "end_of(",
        "worm_line(",
        "worm_body(",
    ] {
        assert!(text.contains(part), "missing {part} in:\n{text}");
    }
    assert!(text.contains("-> {"), "{text}");
    assert!(text.contains("module:length"), "{text}");
    assert!(text.contains("place"), "{text}");
    assert!(!text.contains("about"), "{text}");

    let (with_ext, ok_ext) = sig_text("std/wormgear.arcl").unwrap();
    assert!(ok_ext);
    assert_eq!(text, with_ext);

    let (json_text, ok_json) = sig_json("std/wormgear").unwrap();
    assert!(ok_json);
    let parsed: serde_json::Value = serde_json::from_str(&json_text).unwrap();
    assert_eq!(parsed.as_array().unwrap().len(), 5);
}

#[test]
fn missing_std_module_suggests_nearest() {
    let err = sig_text("std/wormger").unwrap_err();
    assert!(err.contains("did you mean `std/wormgear`?"), "{err}");
}

#[test]
fn workspace_file_sig_prints_inputs_and_outputs_without_prose() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("plan.arcl");
    std::fs::write(
        &file,
        "arc 0.1.0\n\npart plan {\n  about = \"calc plan\"\n  in w: length = 20 mm\n  in h = 10 mm\n  let tmp = w + h\n  area = w * h\n  seal ratio = w / h\n}\n\npart _priv {\n  x = 1\n}\n",
    )
    .unwrap();
    let (text, ok) = sig_text(file.to_str().unwrap()).unwrap();
    assert!(ok);
    assert_eq!(text, "plan(w:length=20 mm, h=10 mm) -> {area, ratio}\n");
}

#[test]
fn malformed_arcl_returns_parse_error_for_sig() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("broken.arcl");
    std::fs::write(&file, "arc 0.1.0\n\npart broken {\n  in w = \n").unwrap();
    let path = file.to_str().unwrap();

    let text_err = sig_text(path).unwrap_err();
    assert!(text_err.contains("problem"), "{text_err}");
    assert!(text_err.contains("broken.arcl"), "{text_err}");

    let json_err = sig_json(path).unwrap_err();
    assert!(json_err.contains("problem"), "{json_err}");
    assert!(json_err.contains("broken.arcl"), "{json_err}");
}
