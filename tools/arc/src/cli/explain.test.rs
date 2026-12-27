use std::fs;
use std::path::{Path, PathBuf};

use arc_syntax::{CODES, lookup_code};
use regex::Regex;

use super::{Args, run};

fn ask(code: &str) -> Result<String, String> {
    run(Args {
        code: Some(code.to_owned()),
        list: false,
        json: false,
    })
    .map(|(text, _)| text)
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !matches!(name.as_str(), "target" | "node_modules" | "tests" | ".git") {
                sources(&path, found);
            }
        } else if name.ends_with(".rs") && !name.ends_with(".test.rs") {
            found.push(path);
        }
    }
}

#[test]
fn an_arc_code_is_explained_like_any_other() {
    for code in [
        "ARC1001", "ARC1002", "ARC1003", "ARC1004", "ARC1005", "ARC1006", "ARC1007",
    ] {
        let text = ask(code).unwrap_or_else(|err| panic!("{code}: {err}"));
        assert!(text.starts_with(code), "{text}");
        assert!(text.contains("fix:"), "{text}");
    }
    assert!(ask("arc1002").is_ok());
    let err = ask("ARC9999").unwrap_err();
    assert!(err.contains("ARC codes"), "{err}");
}

#[test]
fn every_code_arc_can_print_has_an_explanation() {
    let pattern = Regex::new(r#""((?:ARC|E|W)[0-9]{4})""#).unwrap();
    let mut files = Vec::new();
    for folder in ["compiler", "engines", "files", "tools", "std"] {
        sources(&root().join(folder), &mut files);
    }
    assert!(files.len() > 100, "{} files read", files.len());
    let mut missing = Vec::new();
    let mut seen = 0;
    for file in files {
        let text = fs::read_to_string(&file).unwrap_or_default();
        for found in pattern.captures_iter(&text) {
            let code = &found[1];
            seen += 1;
            if lookup_code(code).is_none() {
                missing.push(format!("{code} in {}", file.display()));
            }
        }
    }
    assert!(seen > 20, "{seen} codes read");
    assert!(missing.is_empty(), "no explanation for: {missing:?}");
}

#[test]
fn the_codes_the_error_page_lists_are_all_explained() {
    let page = fs::read_to_string(root().join("docs/guide/errors.md")).unwrap();
    let pattern = Regex::new(r"`(ARC[0-9]{4})`").unwrap();
    let listed: Vec<&str> = pattern
        .captures_iter(&page)
        .filter_map(|found| found.get(1).map(|one| one.as_str()))
        .collect();
    assert!(listed.len() >= 7, "{listed:?}");
    for code in &listed {
        assert!(lookup_code(code).is_some(), "{code} is not explained");
    }
    for entry in CODES.iter().filter(|entry| entry.code.starts_with("ARC")) {
        assert!(
            listed.contains(&entry.code),
            "{} is not on the page",
            entry.code
        );
    }
}
