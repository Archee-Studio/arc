use super::{Args, GateLevel, SpecArgs, SpecCmd, run_gate, run_spec};

#[test]
fn gate_all_passes_clean_design_and_stops_at_l0_when_spec_unchecked() {
    let dir = std::env::temp_dir().join(format!("arc_gate_l0_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let spec_path = dir.join("spec.arcl");
    let design_path = dir.join("bracket.arcl");
    std::fs::write(&spec_path, "arc 0.2.0\nexport seal span = 100 mm\n").unwrap();
    std::fs::write(
        &design_path,
        "arc 0.1.0\npart bracket {\n  body = block { length = 100 mm, width = 40 mm, height = 10 mm }\n}\n",
    )
    .unwrap();

    let (text, ok) = run_spec(SpecArgs {
        cmd: SpecCmd::Check {
            spec: spec_path.to_string_lossy().into_owned(),
            design: design_path.to_string_lossy().into_owned(),
            json: false,
            part: None,
            params: None,
        },
    })
    .unwrap();
    assert!(!ok, "{text}");
    assert!(text.contains("L0 [FAIL]"), "{text}");
    assert!(text.contains("span"), "{text}");

    let (all_json, all_ok) = run_gate(&Args {
        level: GateLevel::All,
        path: design_path.to_string_lossy().into_owned(),
        json: true,
        spec: None,
        dossier: None,
        part: None,
        params: None,
        rules: Vec::new(),
    })
    .unwrap();
    assert!(!all_ok, "{all_json}");
    let val: serde_json::Value = serde_json::from_str(&all_json).unwrap();
    assert_eq!(val["stopped_at"], serde_json::json!("L0"));
    assert_eq!(val["stages"].as_array().unwrap().len(), 1);
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn gate_all_passes_full_valid_project_and_checks_fv46_dossier_parity() {
    let dir = std::env::temp_dir().join(format!("arc_gate_ok_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let spec_path = dir.join("spec.arcl");
    let design_path = dir.join("plate.arcl");
    let dossier_path = dir.join("dossier.md");
    std::fs::write(&spec_path, "arc 0.2.0\nexport seal plate_len = 80 mm\n").unwrap();
    std::fs::write(
        &design_path,
        "arc 0.1.0\npart plate {\n  in plate_len = 80 mm\n  body = block { length = plate_len, width = 40 mm, height = 10 mm }\n  check len_ok: plate_len >= 60 mm\n}\n",
    )
    .unwrap();
    std::fs::write(&dossier_path, "# Report\n- plate_len = 80 mm\n").unwrap();

    let (json, ok) = run_gate(&Args {
        level: GateLevel::All,
        path: design_path.to_string_lossy().into_owned(),
        json: true,
        spec: None,
        dossier: None,
        part: None,
        params: None,
        rules: Vec::new(),
    })
    .unwrap();
    assert!(ok, "{json}");
    let val: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(val["pass"], serde_json::json!(true));
    assert_eq!(val["stages"].as_array().unwrap().len(), 5);
    assert!(
        val["stages"][4]["summary"]
            .as_str()
            .unwrap()
            .contains("FV46 1/1 matched"),
        "{json}"
    );

    std::fs::write(&dossier_path, "# Report\n- plate_len = 95 mm\n").unwrap();
    let (l4_text, l4_ok) = run_gate(&Args {
        level: GateLevel::L4,
        path: design_path.to_string_lossy().into_owned(),
        json: false,
        spec: None,
        dossier: None,
        part: None,
        params: None,
        rules: Vec::new(),
    })
    .unwrap();
    assert!(!l4_ok, "{l4_text}");
    assert!(l4_text.contains("fv46_dossier_mismatch"), "{l4_text}");
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn gate_applies_params_before_l1_and_sorts_entry_files() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("z_last.arcl"),
        "arc 0.1.0\npart z {\n  in d = 10 mm\n  check min_d: d >= 20 mm\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("a_first.arcl"),
        "arc 0.1.0\npart a {\n  in d = 10 mm\n  check min_d: d >= 20 mm\n}\n",
    )
    .unwrap();
    let params = dir.path().join("params.json");
    std::fs::write(&params, r#"{"d": "25 mm"}"#).unwrap();

    let (json, ok) = run_gate(&Args {
        level: GateLevel::L1,
        path: dir.path().to_string_lossy().into_owned(),
        json: true,
        spec: None,
        dossier: None,
        part: None,
        params: Some(params.to_string_lossy().into_owned()),
        rules: Vec::new(),
    })
    .unwrap();
    assert!(ok, "{json}");
    assert_eq!(
        super::entry_file(&dir.path().to_string_lossy()).unwrap(),
        dir.path().join("a_first.arcl").to_string_lossy()
    );
}

#[test]
fn parity_parses_decimal_comma_thousands_and_rejects_non_finite() {
    assert_eq!(super::parity::parse_number_token("12,5"), Some(12.5));
    assert_eq!(super::parity::parse_number_token("1,250.5"), Some(1250.5));
    assert_eq!(super::parity::parse_number_token("1.250,5"), Some(1250.5));
    assert_eq!(super::parity::parse_number_token("inf"), None);
    assert_eq!(super::parity::parse_number_token("-inf"), None);
    assert_eq!(super::parity::parse_number_token("NaN"), None);
}
