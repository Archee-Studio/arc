mod am;
mod asm;
mod cast;
mod cnc;
mod mold;
mod sheet;
mod weld;

use crate::judge::verify_cli;
use std::collections::BTreeSet;
use std::path::Path;

use arc::{LoadedProject, MemoryStore, SolveMode};
use arc_design::{bundled, share};
use arc_rules::judge;

pub(crate) const PACKS: [(&str, usize); 7] = [
    ("std/dfm_cast.arql", 24),
    ("std/dfm_cnc.arql", 20),
    ("std/dfm_sheet.arql", 23),
    ("std/dfm_mold.arql", 18),
    ("std/dfm_weld.arql", 16),
    ("std/dfm_am.arql", 14),
    ("std/dfm_asm.arql", 23),
];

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

pub(crate) fn assert_pack_good_and_bad(
    prefix: &str,
    pack: &str,
    good: &str,
    bad: &str,
    expected_rules: &[&str],
) {
    let mut expected: Vec<String> = expected_rules.iter().map(|s| (*s).to_owned()).collect();
    expected.sort();

    let (passed, failed, idle) = verify_loaded(&format!("{prefix}_good"), good, pack);
    assert!(idle.is_empty(), "{prefix}_good idle rules: {idle:?}");
    assert!(failed.is_empty(), "{prefix}_good failed rules: {failed:?}");
    assert_eq!(passed, expected, "{prefix}_good passed set mismatch");

    let (code, report) = verify_cli(&format!("{prefix}_good"), good, pack);
    assert_eq!(code, 0, "{prefix}_good cli report: {report}");
    let cli_failed: Vec<&str> = report["rules"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["pass"] == false)
        .map(|v| v["rule"].as_str().unwrap())
        .collect();
    assert!(
        cli_failed.is_empty(),
        "{prefix}_good cli failed: {cli_failed:?}"
    );

    let (bad_passed, bad_failed, bad_idle) = verify_loaded(&format!("{prefix}_bad"), bad, pack);
    assert!(bad_idle.is_empty(), "{prefix}_bad idle rules: {bad_idle:?}");
    assert!(
        bad_passed.is_empty(),
        "{prefix}_bad unexpectedly passed: {bad_passed:?}"
    );
    assert_eq!(bad_failed, expected, "{prefix}_bad failed set mismatch");

    let (bad_code, bad_report) = verify_cli(&format!("{prefix}_bad"), bad, pack);
    assert_eq!(bad_code, 1, "{prefix}_bad cli report: {bad_report}");
    let mut cli_bad_failed: Vec<String> = bad_report["rules"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["pass"] == false)
        .map(|v| v["rule"].as_str().unwrap().to_owned())
        .collect();
    cli_bad_failed.sort();
    cli_bad_failed.dedup();
    assert_eq!(cli_bad_failed, expected, "{prefix}_bad cli failed mismatch");
}

#[test]
fn all_seven_dfm_packs_are_embedded_and_parse_cleanly() {
    let shared = share();
    for (pack, expected_count) in PACKS {
        let name = pack.strip_prefix("std/").unwrap();
        assert!(
            shared.rules.iter().any(|(known, _)| *known == name),
            "{pack} missing from share().rules"
        );
        let text = bundled(pack).unwrap_or_else(|| panic!("{pack} missing from bundled()"));
        assert!(
            text.len() <= 20_480,
            "{pack} exceeds 20 KiB: {} B",
            text.len()
        );
        let src = arc_syntax::Source::new(pack, text);
        let (file, reports) = arc_syntax::parse(&src);
        assert!(reports.is_empty(), "{pack} parse reports: {reports:?}");
        assert_eq!(
            file.rules.len(),
            expected_count,
            "{pack} rule count mismatch"
        );
    }
}
