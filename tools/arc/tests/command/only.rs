use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

fn written(name: &str, body: &str) -> PathBuf {
    let folder = crate::place::own(module_path!()).join(format!("only_{name}"));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("p.arcl");
    let text = format!(
        "arc 0.1.0\n\npart p {{\n  in t = 9 mm\n  body = block {{ length = 30 mm, width = 20 mm, height = t }}\n{body}}}\n"
    );
    fs::write(&path, text).unwrap();
    path
}

fn arc(path: &Path, rest: &[&str]) -> (i32, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg("verify")
        .arg(path)
        .args(rest)
        .output()
        .unwrap();
    (
        done.status.code().unwrap(),
        String::from_utf8(done.stdout).unwrap(),
    )
}

fn json(path: &Path, rest: &[&str]) -> (i32, Value) {
    let (code, text) = arc(path, &[rest, &["--json"]].concat());
    let found = serde_json::from_str(&text).unwrap_or_else(|wrong| panic!("{wrong}\n{text}"));
    (code, found)
}

#[test]
fn only_fail_keeps_the_failed_checks_and_the_pass_line() {
    let path = written("fail", "  check t > 20 mm, \"too thin\"\n");
    let (code, text) = arc(&path, &["--only", "fail"]);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("too thin") && text.contains("\nfail: "),
        "{text}"
    );
    assert!(
        !text.contains("not checked") && !text.contains("note:"),
        "{text}"
    );
    let (code, found) = json(&path, &["--only", "fail"]);
    assert_eq!(code, 1);
    let keys: Vec<&String> = found.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["pass", "problems", "sheets"]);
    assert_eq!(found["pass"], false);
    assert_eq!(found["problems"][0]["cause"], "check");
    assert!(
        found["problems"][0]["message"]
            .as_str()
            .unwrap()
            .contains("too thin")
    );
}

#[test]
fn a_design_without_a_rule_file_passes_with_a_note() {
    let path = written("bare", "");
    let (code, found) = json(&path, &[]);
    assert_eq!((code, &found["pass"]), (0, &Value::Bool(true)), "{found}");
    let rules = found["unchecked"].as_array().unwrap().iter();
    assert!(rules.clone().all(|one| one["kind"] != "rule"), "{found}");
    let notes = found["notes"].as_array().unwrap();
    assert!(
        notes
            .iter()
            .any(|one| one["message"].as_str().unwrap().contains("no rule file"))
    );
    let (code, text) = arc(&path, &["--only", "fail"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.starts_with("pass: "), "{text}");
    let (code, found) = json(&path, &["--only", "notes,unchecked"]);
    assert_eq!(code, 0);
    let keys: Vec<&String> = found.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["pass", "notes", "unchecked"]);
}

#[test]
fn a_folder_answers_with_its_pass() {
    let path = written("folder", "");
    let folder = path.parent().unwrap();
    let (code, text) = arc(folder, &["--json"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(text.lines().count(), 1, "{text}");
    let found: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(found["pass"], Value::Bool(true), "{found}");
    let design = &found["designs"]["p.arcl"];
    assert!(design["root"].get("facts").is_none(), "{design}");
    assert!(design["root"].get("pieces").is_none(), "{design}");
    let (code, found) = json(folder, &["--full"]);
    assert_eq!(code, 0);
    assert!(found["designs"]["p.arcl"]["root"]["facts"].is_array());
    let (code, found) = json(folder, &["--only", "fail"]);
    assert_eq!(code, 0);
    assert_eq!(found["problems"].as_array().map(Vec::len), Some(0));
}

#[test]
fn verify_json_is_slim_by_default_and_full_with_flag_even_as_the_gearbox_grows() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/parts/gearbox.arcl");
    let (code, slim_text) = arc(&path, &["--json"]);
    assert_eq!(code, 0, "{slim_text}");
    assert!(
        slim_text.len() < 96 * 1024,
        "slim json was {} bytes",
        slim_text.len()
    );
    let slim: Value = serde_json::from_str(&slim_text).unwrap();
    let checks = slim["design"]["checks"].as_array().unwrap();
    assert!(!checks.is_empty());
    assert!(checks.iter().all(|check| check.get("rests").is_none()));
    assert!(slim["design"]["root"].get("facts").is_none());
    assert!(slim["design"]["root"].get("pieces").is_none());
    let posed = slim["design"]["root"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .any(|node| {
            node.get("poses")
                .and_then(Value::as_array)
                .is_some_and(|poses| !poses.is_empty())
        });
    assert!(posed);
    let (code, full_text) = arc(&path, &["--full", "--json"]);
    assert_eq!(code, 0);
    let full: Value = serde_json::from_str(&full_text).unwrap();
    assert!(full["design"]["root"]["facts"].is_array());
    assert!(full["design"]["root"]["pieces"].is_array());
    assert!(full_text.len() > slim_text.len() * 10);
}
