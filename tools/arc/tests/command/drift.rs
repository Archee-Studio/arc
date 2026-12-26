use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use arc::Cause;

const ALL_TOPICS: [&str; 9] = [
    "guide", "quick", "errors", "calc", "draw", "sheet", "checks", "autocad", "build",
];

fn arc_bin() -> &'static str {
    env!("CARGO_BIN_EXE_arc")
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn temp_dir(name: &str) -> Result<PathBuf, String> {
    let dir = crate::place::own(module_path!())
        .join("arc_drift")
        .join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|err| format!("clean {}: {err}", dir.display()))?;
    }
    fs::create_dir_all(&dir).map_err(|err| format!("mkdir {}: {err}", dir.display()))?;
    Ok(dir)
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

#[test]
fn all_examples_parse_and_verify() -> Result<(), String> {
    let examples_dir = repo_root().join("tools/arc/tests/parts");
    let work = temp_dir("examples")?;
    let mut seen = 0_usize;
    let mut failures = Vec::new();
    let mut paths = Vec::new();
    for entry in fs::read_dir(&examples_dir).map_err(|err| format!("read examples: {err}"))? {
        let path = entry.map_err(|err| format!("entry: {err}"))?.path();
        let ext = path.extension().and_then(|value| value.to_str());
        if matches!(ext, Some("arcl" | "arql")) {
            let name = path
                .file_name()
                .ok_or_else(|| format!("no filename for {}", path.display()))?;
            let dest = work.join(name);
            fs::copy(&path, &dest)
                .map_err(|err| format!("copy {} -> {}: {err}", path.display(), dest.display()))?;
            if ext == Some("arcl") {
                paths.push(dest);
            }
        }
    }
    paths.sort();
    for file in paths {
        seen += 1;
        let label = file
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("?");
        if let Err(err) = run_arc(&["verify", "--fast", file.to_string_lossy().as_ref()]) {
            failures.push(format!("{label}: {err}"));
        }
    }
    if let Err(err) = fs::remove_dir_all(&work) {
        eprintln!("cleanup {}: {err}", work.display());
    }
    if seen == 0 {
        return Err("no .arcl examples found".to_owned());
    }
    if !failures.is_empty() {
        return Err(failures.join("\n---\n"));
    }
    Ok(())
}

#[test]
fn errors_md_is_bijective_with_cause_and_all_topics_resolve() -> Result<(), String> {
    let root = repo_root();
    let record_src = fs::read_to_string(root.join("tools/arc/src/folder/record.rs"))
        .map_err(|err| format!("read record.rs: {err}"))?;
    let enum_body = record_src
        .split_once("pub enum Cause {")
        .and_then(|(_, rest)| rest.split_once('}'))
        .map(|(body, _)| body)
        .ok_or_else(|| "missing pub enum Cause".to_owned())?;
    let declared_count = enum_body
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && line.ends_with(','))
        .count();
    let causes = [
        Cause::Text,
        Cause::Check,
        Cause::Rule,
        Cause::Clash,
        Cause::Miss,
        Cause::Engine,
        Cause::Assembly,
        Cause::Strength,
    ];
    if declared_count != causes.len() {
        return Err(format!(
            "Cause has {declared_count} variants, test lists {}",
            causes.len()
        ));
    }
    let errors_md = run_arc(&["--skill", "errors"])?;
    for cause in causes {
        let json = serde_json::to_string(&cause).map_err(|err| format!("serde cause: {err}"))?;
        let needle = format!("| `{}` |", json.trim_matches('"'));
        if !errors_md.contains(&needle) {
            return Err(format!("errors.md missing {needle}"));
        }
    }
    for topic in ALL_TOPICS {
        let text = run_arc(&["--skill", topic])?;
        if text.trim().is_empty() {
            return Err(format!("arc --skill {topic} returned empty output"));
        }
    }
    Ok(())
}

#[test]
fn std_sig_and_rules_sig_are_live_and_clean() -> Result<(), String> {
    let root = repo_root();
    let std_sig = run_arc(&["read", "std", "--sig", "--full"])?;
    let rules_sig = run_arc(&["read", "rules", "--sig", "--full"])?;
    let std_mods: BTreeSet<&str> = std_sig
        .lines()
        .filter_map(|line| line.split_once(" :: ").map(|(m, _)| m))
        .collect();
    let rule_mods: BTreeSet<&str> = rules_sig
        .lines()
        .filter_map(|line| line.split_once(" :: ").map(|(m, _)| m))
        .collect();
    let mut missing = Vec::new();
    let mut paths = Vec::new();
    for folder in ["std/parts", "std/robots", "std/rules"] {
        for entry in
            fs::read_dir(root.join(folder)).map_err(|err| format!("read {folder}: {err}"))?
        {
            paths.push(entry.map_err(|err| format!("entry: {err}"))?.path());
        }
    }
    for path in paths {
        if !path.is_file() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .ok_or_else(|| format!("bad filename: {}", path.display()))?;
        let text = fs::read_to_string(&path).map_err(|err| format!("read {name}: {err}"))?;
        if text.trim().is_empty() {
            continue;
        }
        let key = format!("std/{name}");
        if name.ends_with(".arcl")
            && (text.contains("\npart ") || text.contains("\ntable "))
            && !std_mods.contains(key.as_str())
        {
            missing.push(format!("std --sig missing {key}"));
        }
        if name.ends_with(".arql") && text.contains("\nrule ") && !rule_mods.contains(key.as_str())
        {
            missing.push(format!("rules --sig missing {key}"));
        }
    }
    if !missing.is_empty() {
        return Err(missing.join("\n"));
    }
    Ok(())
}

#[test]
fn search_material_and_drafting_synonyms_return_hits() -> Result<(), String> {
    for (query, expected) in [
        ("material S235", "material"),
        ("sheet A3 first angle", "sheet = \"A3\""),
        ("GX200", "material"),
        ("304", "material"),
        ("cutaway", "open"),
    ] {
        let out = run_arc(&["search", query])?;
        if out.contains("nothing fits") || !out.contains(expected) {
            return Err(format!("arc search `{query}` missed `{expected}`:\n{out}"));
        }
    }
    Ok(())
}
