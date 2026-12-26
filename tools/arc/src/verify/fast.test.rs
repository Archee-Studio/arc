use super::{Detail, HeadroomMode, Mode, Only, View, fast};

fn view<'a>(mode: Mode, only: &'a [Only]) -> View<'a> {
    View {
        mode,
        detail: Detail::Slim,
        only,
        headroom: HeadroomMode::Summary,
        errors: super::cascade::Errors::Suppress,
        diagnostics: false,
    }
}

#[test]
fn fast_verify_checks_gearbox_in_text_and_json_modes() {
    let path = format!("{}/tests/parts/gearbox.arcl", env!("CARGO_MANIFEST_DIR"));
    let (text, ok) = fast(&path, &[], None, None, view(Mode::Text, &[]))
        .map_err(crate::folder::find::Broken::shown)
        .unwrap();
    assert!(ok, "expected gearbox fast verify pass, got:\n{text}");
    assert!(text.contains("pass (fast):"));
    let (only_text, ok_only) = fast(&path, &[], None, None, view(Mode::Text, &[Only::Fail]))
        .map_err(crate::folder::find::Broken::shown)
        .unwrap();
    assert!(ok_only);
    assert!(only_text.contains("pass (fast):"));
    assert!(!only_text.contains("headroom"));
    let (json_text, ok_json) = fast(&path, &[], None, None, view(Mode::Json, &[]))
        .map_err(crate::folder::find::Broken::shown)
        .unwrap();
    assert!(ok_json);
    let parsed: serde_json::Value = serde_json::from_str(&json_text).unwrap();
    assert_eq!(parsed.get("pass"), Some(&serde_json::Value::Bool(true)));
    assert_eq!(parsed.get("fast"), Some(&serde_json::Value::Bool(true)));
    assert!(
        fast(
            &path,
            &["std/shop.arql".to_owned()],
            None,
            None,
            view(Mode::Text, &[]),
        )
        .is_err()
    );
    assert!(fast("sheet.dxf", &[], None, None, view(Mode::Text, &[])).is_err());
}

#[test]
fn fast_verify_supports_folder_with_only_fail() {
    let dir = std::env::temp_dir().join(format!("arc_fast_folder_{}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("ok.arcl"),
        "arc 0.1.0\npart ok {\n  let x = 10 mm\n  check x > 0 mm, \"pos\"\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("bad.arcl"),
        "arc 0.1.0\npart bad {\n  let y = 1 mm\n  check y > 5 mm, \"too small\"\n}\n",
    )
    .unwrap();
    let dir_str = dir.to_string_lossy().into_owned();
    let (text, ok) = fast(&dir_str, &[], None, None, view(Mode::Text, &[Only::Fail]))
        .map_err(crate::folder::find::Broken::shown)
        .unwrap();
    assert!(!ok, "expected fail for bad.arcl:\n{text}");
    assert!(text.contains("fail (fast):"), "{text}");
    assert!(text.contains("too small"), "{text}");
    std::fs::remove_file(dir.join("bad.arcl")).unwrap();
    let (ok_text, ok_pass) = fast(&dir_str, &[], None, None, view(Mode::Text, &[Only::Fail]))
        .map_err(crate::folder::find::Broken::shown)
        .unwrap();
    assert!(ok_pass, "expected pass after removing bad.arcl:\n{ok_text}");
    assert!(ok_text.contains("pass (fast):"), "{ok_text}");
    let _removed = std::fs::remove_dir_all(&dir);
}
