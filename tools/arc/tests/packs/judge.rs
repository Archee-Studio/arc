use std::collections::BTreeSet;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;

use arc::{LoadedProject, MemoryStore, SolveMode};
use arc_rules::judge;
use serde_json::Value;

pub(crate) fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn digest(pack: &str, body: &str) -> String {
    let mut hasher = DefaultHasher::new();
    (pack, body).hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

pub(crate) fn verify_cli(name: &str, body: &str, pack: &str) -> (i32, Value) {
    let dir = crate::place::own(module_path!()).join(digest(pack, body));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.arcl"));
    fs::write(&path, format!("arc 0.1.0\n\n{body}")).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(root())
        .args(["verify", path.to_str().unwrap(), pack, "--json"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(done.stdout).unwrap();
    let stderr = String::from_utf8(done.stderr).unwrap();
    assert!(stderr.is_empty(), "{name}: stderr={stderr}");
    let report: Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|err| panic!("{name}: invalid json {err}: {stdout}"));
    (done.status.code().unwrap(), report)
}

pub(crate) fn verify_loaded(
    name: &str,
    body: &str,
    pack: &str,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut store = MemoryStore::new();
    let file = format!("{name}.arcl");
    store.insert(&file, format!("arc 0.1.0\n\n{body}"));
    let project = LoadedProject::load(Path::new(&file), &[pack.to_owned()], &store)
        .unwrap_or_else(|err| panic!("{name}: load failed: {err}"));
    assert_eq!(project.rules.len(), 1, "{name}: expected 1 rule pack");
    let (design, _) = project
        .solve(&file, None, &[], SolveMode::Full)
        .unwrap_or_else(|err| panic!("{name}: solve failed: {err:?}"));
    let source = project.rules[0].source();
    let judged =
        judge(&design, &source).unwrap_or_else(|err| panic!("{name}: judge failed: {err:?}"));
    let passed: BTreeSet<String> = judged
        .verdicts
        .iter()
        .filter(|v| v.pass)
        .map(|v| v.rule.clone())
        .collect();
    let failed: BTreeSet<String> = judged
        .verdicts
        .iter()
        .filter(|v| !v.pass)
        .map(|v| v.rule.clone())
        .collect();
    let idle: BTreeSet<String> = judged.idle.iter().map(|i| i.rule.clone()).collect();
    (
        passed.into_iter().collect(),
        failed.into_iter().collect(),
        idle.into_iter().collect(),
    )
}

pub(crate) fn assert_pack(prefix: &str, pack: &str, good: &str, bad: &str, rules: &[&str]) {
    let mut expected: Vec<String> = rules.iter().map(|s| (*s).to_owned()).collect();
    expected.sort();

    let (passed, failed, idle) = verify_loaded(&format!("{prefix}_good"), good, pack);
    assert!(idle.is_empty(), "{prefix}_good idle: {idle:?}");
    assert!(failed.is_empty(), "{prefix}_good failed: {failed:?}");
    assert_eq!(passed, expected, "{prefix}_good passed mismatch");

    let (code, report) = verify_cli(&format!("{prefix}_good"), good, pack);
    assert_eq!(code, 0, "{prefix}_good cli: {report}");

    let (bad_passed, bad_failed, bad_idle) = verify_loaded(&format!("{prefix}_bad"), bad, pack);
    assert!(bad_idle.is_empty(), "{prefix}_bad idle: {bad_idle:?}");
    assert!(bad_passed.is_empty(), "{prefix}_bad passed: {bad_passed:?}");
    assert_eq!(bad_failed, expected, "{prefix}_bad failed mismatch");

    let (bad_code, bad_report) = verify_cli(&format!("{prefix}_bad"), bad, pack);
    assert_eq!(bad_code, 1, "{prefix}_bad cli: {bad_report}");
    let mut cli_failed: Vec<String> = bad_report["rules"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["pass"] == false)
        .map(|v| v["rule"].as_str().unwrap().to_owned())
        .collect();
    cli_failed.sort();
    cli_failed.dedup();
    assert_eq!(cli_failed, expected, "{prefix}_bad cli failed mismatch");
}
