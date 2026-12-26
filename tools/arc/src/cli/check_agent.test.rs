use std::fmt::Write as _;

use super::*;

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("arc_check_agent_{}_{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn check_agent_reports_pass_and_json() {
    let dir = temp_dir("pass");
    let file = dir.join("sample.arcl");
    let text = "arc 0.1.0\n\npart sample {\n  d = 20 mm\n  material = \"S235\"\n  body = cylinder { d = d, length = 30 mm }\n  check d > 10 mm\n}\n";
    std::fs::write(&file, text).unwrap();
    let path_str = file.to_string_lossy().into_owned();
    let (digest_text, ok) = run_request(&Request {
        file: &path_str,
        part: None,
        params: None,
        rules: &[],
        json: false,
        policy: Policy::default(),
    })
    .unwrap();
    assert!(ok, "{digest_text}");
    assert!(digest_text.lines().count() < 30);
    assert!(digest_text.len() <= MAX_BYTES, "{}", digest_text.len());
    assert!(digest_text.contains("PASS"));
    assert!(digest_text.contains("clashes 0"));
    assert!(digest_text.contains("float 0"));
    assert!(digest_text.contains("dep 0"));
    assert!(digest_text.contains("m6"));
    assert!(digest_text.contains("facts:"));
    assert!(digest_text.contains("bbox "));
    let (digest_json, ok_json) = run_request(&Request {
        file: &path_str,
        part: None,
        params: None,
        rules: &[],
        json: true,
        policy: Policy::default(),
    })
    .unwrap();
    assert!(ok_json);
    assert!(digest_json.len() <= MAX_BYTES, "{}", digest_json.len());
    let val: serde_json::Value = serde_json::from_str(&digest_json).unwrap();
    assert_eq!(val["pass"], serde_json::Value::Bool(true));
    assert_eq!(val["checks_passed"], serde_json::json!(1));
    assert_eq!(val["clashes"], serde_json::json!(0));
    assert_eq!(val["floating"], serde_json::json!(0));
    assert_eq!(val["deprecations"], serde_json::json!(0));
    assert!(val["m6"].is_object());
    assert!(val["m6_collisions"].is_number());
    assert!(val["facts"]["bbox_mm"].is_array());
    assert!(val["facts"]["mass_kg"].is_number());
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn check_agent_caps_huge_failures_and_reports_fix_hints() {
    let dir = temp_dir("huge");
    let file = dir.join("huge.arcl");
    let mut text = String::from("arc 0.1.0\n\npart huge {\n  in d = 10 mm\n");
    for i in 0..80 {
        let _w = writeln!(text, "  check c{i}: d > 20 mm, \"need wider span {i}\"");
    }
    text.push_str("  body = cylinder { d = d, length = 30 mm }\n}\n");
    std::fs::write(&file, text).unwrap();
    let path_str = file.to_string_lossy().into_owned();

    let (digest_text, ok) = run_request(&Request {
        file: &path_str,
        part: None,
        params: None,
        rules: &[],
        json: false,
        policy: Policy::default(),
    })
    .unwrap();
    assert!(!ok);
    assert!(digest_text.lines().count() <= MAX_LINES, "{digest_text}");
    assert!(digest_text.len() <= MAX_BYTES, "len={}", digest_text.len());
    assert!(digest_text.contains("fixes:"), "{digest_text}");

    let (digest_json, ok_json) = run_request(&Request {
        file: &path_str,
        part: None,
        params: None,
        rules: &[],
        json: true,
        policy: Policy::default(),
    })
    .unwrap();
    assert!(!ok_json);
    assert!(digest_json.len() <= MAX_BYTES, "len={}", digest_json.len());
    let val: serde_json::Value = serde_json::from_str(&digest_json).unwrap();
    assert_eq!(val["pass"], serde_json::Value::Bool(false));
    assert_eq!(val["truncated"], serde_json::Value::Bool(true));
    assert!(!val["fixes"].as_array().unwrap().is_empty());

    let (swapped_text, swapped_ok) = run_request(&Request {
        file: &path_str,
        part: None,
        params: Some("d=25mm"),
        rules: &[],
        json: false,
        policy: Policy::default(),
    })
    .unwrap();
    assert!(swapped_ok, "{swapped_text}");
    assert!(swapped_text.contains("PASS"));
    drop(std::fs::remove_dir_all(&dir));
}

#[test]
fn check_agent_parses_brief_m6_and_flags_medium_and_mark_face_warnings() {
    let parsed =
        parse_brief_m6("PASS | checks 2/2 | clashes 0 | rules 0/0 | m6 1/2/3/4 | proofs 0/0")
            .expect("should parse m6 tuple");
    assert!(!parsed.clean);
    assert_eq!(parsed.total, 10);
    assert_eq!(parsed.balloon_overlaps, 1);
    assert_eq!(parsed.text_overlaps, 2);
    assert_eq!(parsed.frame_touches, 3);
    assert_eq!(parsed.duplicate_overprints, 4);
    assert!(parse_brief_m6("PASS | checks 2/2 | m6 - | proofs 0/0").is_none());

    let dir = temp_dir("cad_warn");
    let file = dir.join("box.arcl");
    let text = concat!(
        "arc 0.1.0\n\n",
        "part housing {\n",
        "  material = \"S235\"\n",
        "  body = block { length = 60 mm, width = 40 mm, height = 30 mm }\n",
        "  cad = {\n",
        "    views = [\"front\", \"top\"]\n",
        "    medium = { of = \"cavity\", level = 10 mm }\n",
        "    marks = [{ datum = \"A\", face = \"ghost.side\" }]\n",
        "  }\n",
        "}\n",
    );
    std::fs::write(&file, text).unwrap();
    let path_str = file.to_string_lossy().into_owned();
    let (out, ok) = run_request(&Request {
        file: &path_str,
        part: None,
        params: None,
        rules: &[],
        json: true,
        policy: Policy::default(),
    })
    .unwrap();
    let val: serde_json::Value = serde_json::from_str(&out).unwrap();
    let lints = val["lints"].as_array().unwrap();
    assert!(
        lints.iter().any(|l| l["message"]
            .as_str()
            .is_some_and(|m| m.contains("cad.medium") && m.contains("no covering cad.open"))),
        "{ok} {out}"
    );
    assert!(
        lints.iter().any(|l| l["message"]
            .as_str()
            .is_some_and(|m| m.contains("unknown face `ghost.side`"))),
        "{ok} {out}"
    );
    assert!(val["sheets"].is_string(), "{out}");
    drop(std::fs::remove_dir_all(&dir));
}
