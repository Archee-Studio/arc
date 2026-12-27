use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

const ARCHETYPES: [&str; 10] = [
    "bracket",
    "shaft",
    "housing",
    "plate",
    "valve",
    "enclosure",
    "fixture",
    "frame",
    "drive",
    "sheet",
];

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_arc")
}

fn run(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(bin()).args(args).output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = crate::place::own(module_path!())
        .join("arc_init")
        .join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(dir.parent().unwrap()).unwrap();
    dir
}

#[test]
fn init_list_prints_all_ten_archetypes() {
    let (code, stdout, stderr) = run(&["init", "--list"]);
    assert_eq!(code, 0, "{stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 10, "{stdout}");
    for kind in ARCHETYPES {
        assert!(
            lines.iter().any(|line| line.starts_with(kind)),
            "missing {kind} in:\n{stdout}"
        );
    }
}

#[test]
fn all_ten_archetypes_scaffold_and_verify() {
    const CONTRACT_ARCHETYPES: [&str; 6] =
        ["drive", "housing", "enclosure", "valve", "fixture", "frame"];
    let mut failures = Vec::new();
    for kind in ARCHETYPES {
        let dir = temp_dir(kind);
        let dir_str = dir.to_str().unwrap();
        let (code, stdout, stderr) = run(&["init", "--kind", kind, dir_str]);
        if code != 0 {
            failures.push(format!("{kind} init failed:\n{stdout}\n{stderr}"));
            continue;
        }
        assert!(dir.join("Arc.toml").is_file(), "{kind} missing Arc.toml");
        assert!(dir.join("spec.arql").is_file(), "{kind} missing spec.arql");
        assert!(
            dir.join(format!("{kind}.arcl")).is_file(),
            "{kind} missing {kind}.arcl"
        );
        let contract = dir.join("contract.json");
        if CONTRACT_ARCHETYPES.contains(&kind) {
            assert!(contract.is_file(), "{kind} missing contract.json");
            let text = fs::read_to_string(&contract).unwrap();
            let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(parsed["version"], 1, "{kind} contract version");
            for key in ["datums", "fits", "sizes", "power"] {
                assert_eq!(
                    parsed[key].as_array().map(Vec::len),
                    Some(0),
                    "{kind} starts with a lock on {key} nobody asked for"
                );
            }
            assert!(
                stdout.contains("contract.json"),
                "{kind} init should mention contract.json:\n{stdout}"
            );
        } else {
            assert!(
                !contract.exists(),
                "{kind} unexpectedly wrote contract.json"
            );
        }
        let (vcode, vout, verr) = run(&["verify", dir_str]);
        if vcode != 0 {
            failures.push(format!("{kind} verify failed:\n{vout}\n{verr}"));
        }
        fs::remove_dir_all(&dir).unwrap();
    }
    assert!(failures.is_empty(), "{}", failures.join("\n---\n"));
}

#[test]
fn an_unknown_kind_names_the_nearest_one() {
    let (code, _, stderr) = run(&["init", "--kind", "braket"]);
    assert_eq!(code, 2);
    assert!(stderr.contains("did you mean `bracket`"), "{stderr}");
}

#[test]
fn std_card_is_compact_live_synced_and_fast() {
    let started = Instant::now();
    let (code, stdout, stderr) = run(&["read", "std", "--card"]);
    let elapsed = started.elapsed();
    assert_eq!(code, 0, "{stderr}");
    assert!(
        stdout.len() <= 4096,
        "card exceeded 4096 bytes: {}",
        stdout.len()
    );
    assert!(stdout.contains("Write | Not"), "{stdout}");
    assert!(stdout.contains("Grammar:"), "{stdout}");
    assert!(stdout.contains("std:"), "{stdout}");
    if !cfg!(all(
        debug_assertions,
        any(target_os = "linux", target_os = "macos")
    )) {
        assert!(elapsed.as_millis() < 1000, "too slow: {elapsed:?}");
    }

    let std_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std/parts");
    let mut missing = Vec::new();
    for entry in fs::read_dir(std_dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("arcl") {
            continue;
        }
        let stem = path.file_stem().unwrap().to_str().unwrap();
        let text = fs::read_to_string(&path).unwrap();
        if text.contains("\npart ") && !stdout.contains(stem) {
            missing.push(stem.to_owned());
        }
    }
    assert!(missing.is_empty(), "std --card missed modules: {missing:?}");
}

#[test]
fn targeted_std_card_stays_within_twenty_lines() {
    for args in [
        &["read", "std", "--card", "worm"][..],
        &["read", "std/worm.arcl", "worm", "--card"],
    ] {
        let (code, stdout, stderr) = run(args);
        assert_eq!(code, 0, "{args:?}: {stderr}");
        let lines = stdout.lines().count();
        assert!(lines <= 20, "{args:?}: {lines} lines:\n{stdout}");
        assert!(stdout.contains("in:"), "{stdout}");
        assert!(stdout.contains("module"), "{stdout}");
        assert!(stdout.contains("example:"), "{stdout}");
    }
    let (code, _, stderr) = run(&["read", "std", "--card", "wormy"]);
    assert_eq!(code, 2);
    assert!(stderr.contains("did you mean"), "{stderr}");
}

#[test]
fn did_you_mean_covers_module_param_and_table_row_typos() {
    let (code, _, stderr) = run(&["read", "std/shel"]);
    assert_eq!(code, 2);
    assert!(stderr.contains("did you mean `std/shell`"), "{stderr}");

    let dir = temp_dir("dym");
    fs::create_dir_all(&dir).unwrap();
    let use_typo = dir.join("use_typo.arcl");
    fs::write(&use_typo, "arc 0.1.0\nuse std/shel\npart p {}\n").unwrap();
    let (code, _, stderr) = run(&["verify", use_typo.to_str().unwrap()]);
    assert_eq!(code, 2);
    assert!(stderr.contains("did you mean `use std/shell`"), "{stderr}");

    let param_typo = dir.join("param_typo.arcl");
    fs::write(
        &param_typo,
        "arc 0.1.0\npart p {\n  b = cylinder { d = 10 mm, lnegth = 20 mm }\n}\n",
    )
    .unwrap();
    let (code, _, stderr) = run(&["verify", param_typo.to_str().unwrap()]);
    assert_eq!(code, 2);
    assert!(stderr.contains("did you mean `length`"), "{stderr}");
    assert!(stderr.contains("it takes"), "{stderr}");

    let row_typo = dir.join("row_typo.arcl");
    fs::write(
        &row_typo,
        "arc 0.1.0\npart p {\n  let rows = [{ name = \"6205\", d = 25 mm }, { name = \"6206\", d = 30 mm }]\n  picked = pick(rows, \"name\", \"6205x\")\n}\n",
    )
    .unwrap();
    let (code, _, stderr) = run(&["verify", row_typo.to_str().unwrap()]);
    assert_eq!(code, 2);
    assert!(stderr.contains("did you mean `6205`"), "{stderr}");

    fs::remove_dir_all(&dir).unwrap();
}
