use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use arc::Cause;
use serde_json::Value;

fn arc_bin() -> &'static str {
    env!("CARGO_BIN_EXE_arc")
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run_arc(args: &[&str]) -> Result<String, String> {
    let output = Command::new(arc_bin())
        .args(args)
        .output()
        .map_err(|err| format!("spawn arc {:?}: {err}", args))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !output.status.success() {
        return Err(format!(
            "arc {:?} failed ({}):\nstdout:\n{stdout}\nstderr:\n{stderr}",
            args, output.status
        ));
    }
    Ok(stdout)
}

fn extract_arcl_block(markdown: &str) -> Option<String> {
    let (_, rest) = markdown.split_once("```arcl\n")?;
    let (code, _) = rest.split_once("\n```")?;
    Some(format!("{code}\n"))
}

fn temp_file(name: &str) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("arc_sig_test_{}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|err| format!("create temp dir: {err}"))?;
    Ok(dir.join(name))
}

#[test]
fn std_sig_lists_all_live_parts_and_tables() -> Result<(), String> {
    let text = run_arc(&["read", "std", "--sig", "--full"])?;
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return Err("arc read std --sig returned empty output".to_owned());
    }
    let mut modules = BTreeSet::new();
    let mut part_count = 0_usize;
    let mut table_count = 0_usize;
    for line in &lines {
        let Some((module, rest)) = line.split_once(" :: ") else {
            return Err(format!("malformed std sig line: {line}"));
        };
        if !module.starts_with("std/") || !module.ends_with(".arcl") {
            return Err(format!("unexpected std module path: {line}"));
        }
        if rest.starts_with("part ") {
            part_count += 1;
        } else if rest.starts_with("table ") {
            table_count += 1;
        } else {
            return Err(format!("unexpected std sig entry kind: {line}"));
        }
        modules.insert(module);
    }
    for required in ["std/gear.arcl", "std/bearing.arcl", "std/shell.arcl"] {
        if !modules.contains(required) {
            return Err(format!("std --sig missing {required}"));
        }
    }
    if part_count == 0 || table_count == 0 {
        return Err(format!(
            "expected parts and tables, got parts={part_count} tables={table_count}"
        ));
    }
    let json_text = run_arc(&["read", "std", "--sig", "--json"])?;
    let parsed: Value =
        serde_json::from_str(&json_text).map_err(|err| format!("parse std --sig --json: {err}"))?;
    let Some(items) = parsed.as_array() else {
        return Err("std --sig --json did not return a JSON array".to_owned());
    };
    if items.len() != lines.len() {
        return Err(format!(
            "std --sig line count ({}) != json len ({})",
            lines.len(),
            items.len()
        ));
    }
    Ok(())
}

#[test]
fn rules_sig_lists_all_live_arql_packs() -> Result<(), String> {
    let text = run_arc(&["read", "rules", "--sig", "--full"])?;
    let alias = run_arc(&["read", "std/rules", "--sig", "--full"])?;
    if text != alias {
        return Err("arc read rules --sig and arc read std/rules --sig diverged".to_owned());
    }
    let lines: Vec<&str> = text.lines().collect();
    let mut packs = BTreeSet::new();
    let mut saw_cast_19 = false;
    for line in &lines {
        let Some((pack, rest)) = line.split_once(" :: ") else {
            return Err(format!("malformed rules sig line: {line}"));
        };
        if !pack.starts_with("std/") || !pack.ends_with(".arql") || !rest.contains(": ") {
            return Err(format!("unexpected rules sig line: {line}"));
        }
        if line.contains("DFM-CAST-19") {
            saw_cast_19 = true;
        }
        packs.insert(pack);
    }
    if packs.len() < 60 {
        return Err(format!(
            "expected >= 60 .arql packs in rules --sig, got {}",
            packs.len()
        ));
    }
    if !saw_cast_19 {
        return Err("rules --sig missing DFM-CAST-19".to_owned());
    }
    let json_text = run_arc(&["read", "rules", "--sig", "--json"])?;
    let parsed: Value = serde_json::from_str(&json_text)
        .map_err(|err| format!("parse rules --sig --json: {err}"))?;
    let Some(items) = parsed.as_array() else {
        return Err("rules --sig --json did not return a JSON array".to_owned());
    };
    if items.len() != lines.len() {
        return Err(format!(
            "rules --sig line count ({}) != json len ({})",
            lines.len(),
            items.len()
        ));
    }
    Ok(())
}

#[test]
fn quick_errors_topics_work() -> Result<(), String> {
    let root = repo_root();
    let quick = run_arc(&["--skill", "quick"])?;
    let errors = run_arc(&["--skill", "errors"])?;
    if !quick.contains("Write") || !quick.contains("arc read std --sig") {
        return Err("arc --skill quick missing expected card content".to_owned());
    }
    if !errors.contains("DFM-CAST-19") || !errors.contains("std/casing") {
        return Err("arc --skill errors missing the common mistakes".to_owned());
    }
    let all_causes = [
        Cause::Text,
        Cause::Check,
        Cause::Rule,
        Cause::Clash,
        Cause::Miss,
        Cause::Engine,
        Cause::Assembly,
        Cause::Strength,
    ];
    let record_src = fs::read_to_string(root.join("tools/arc/src/folder/record.rs"))
        .map_err(|err| format!("read record.rs: {err}"))?;
    let enum_body = record_src
        .split_once("pub enum Cause {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(body, _)| body)
        .ok_or_else(|| "could not locate pub enum Cause in record.rs".to_owned())?;
    let declared_count = enum_body
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && line.ends_with(','))
        .count();
    if declared_count != all_causes.len() {
        return Err(format!(
            "Cause enum has {declared_count} variants, test checks {}",
            all_causes.len()
        ));
    }
    for cause in all_causes {
        let name =
            serde_json::to_string(&cause).map_err(|err| format!("serialize cause: {err}"))?;
        let bare = name.trim_matches('"');
        let needle = format!("| `{bare}` |");
        if !errors.contains(&needle) {
            return Err(format!("errors.md missing Cause row for {needle}"));
        }
    }
    Ok(())
}

#[test]
fn quick_md_canonical_snippet_verifies_cleanly() -> Result<(), String> {
    let quick_path = repo_root().join("docs/guide/quick.md");
    let markdown =
        fs::read_to_string(&quick_path).map_err(|err| format!("read quick.md: {err}"))?;
    let snippet = extract_arcl_block(&markdown)
        .ok_or_else(|| "quick.md missing fenced ```arcl snippet".to_owned())?;
    let file = temp_file("quick_canonical.arcl")?;
    fs::write(&file, &snippet).map_err(|err| format!("write temp snippet: {err}"))?;
    let result = run_arc(&["verify", file.to_string_lossy().as_ref()]);
    if let Err(err) = fs::remove_file(&file) {
        eprintln!("cleanup temp file failed: {err}");
    }
    if let Some(parent) = file.parent()
        && let Err(err) = fs::remove_dir(parent)
    {
        eprintln!("cleanup temp dir failed: {err}");
    }
    let out = result?;
    if out.contains("fail") && !out.contains("0 fail") {
        return Err(format!("canonical quick.md snippet failed verify:\n{out}"));
    }
    Ok(())
}
