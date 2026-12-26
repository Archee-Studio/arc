use std::path::Path;

use super::*;

#[test]
fn resolves_inline_kv_pairs_and_cleans_up_temp_file() {
    let temp_path = {
        let resolved = resolve(Some("d=25 mm,len=40mm,count=3,offset=-5mm"))
            .unwrap()
            .unwrap();
        let text = std::fs::read_to_string(resolved.as_str()).unwrap();
        let val: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(val["d"], "25 mm");
        assert_eq!(val["len"], "40mm");
        assert_eq!(val["count"], 3.0);
        assert_eq!(val["offset"], "-5mm");
        resolved.as_str().to_owned()
    };
    assert!(!Path::new(&temp_path).exists());
}

#[test]
fn resolves_inline_json_and_quoted_values() {
    let resolved = resolve(Some("{\"span\":\"5 cm\",\"depth\":30}"))
        .unwrap()
        .unwrap();
    let text = std::fs::read_to_string(resolved.as_str()).unwrap();
    let val: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(val["span"], "5 cm");
    assert_eq!(val["depth"], 30);

    let quoted = resolve(Some("a='12 mm',b=\"8 mm\"")).unwrap().unwrap();
    let text = std::fs::read_to_string(quoted.as_str()).unwrap();
    let val: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(val["a"], "12 mm");
    assert_eq!(val["b"], "8 mm");
}

#[test]
fn passes_through_stdin_and_missing_file_and_rejects_bad_inline() {
    let stdin = resolve(Some("-")).unwrap().unwrap();
    assert_eq!(stdin.as_str(), "-");

    let missing = resolve(Some("missing.json")).unwrap().unwrap();
    assert_eq!(missing.as_str(), "missing.json");

    assert!(resolve(Some("d=")).is_err());
    assert!(resolve(Some("=10mm")).is_err());
    assert!(resolve(Some("d=10mm,bad")).is_err());
    assert!(resolve(Some("{bad json")).is_err());
    assert!(resolve(Some("d=\"10mm")).is_err());
}
