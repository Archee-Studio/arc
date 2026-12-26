use std::path::{Path, PathBuf};

use arc_syntax::{Lines as _, Member, Source, parse};
use serde::Serialize;

use crate::Outcome;

const MAX_DEFAULT_LEN: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct InputSig {
    pub(crate) name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) default: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PartSig {
    pub(crate) file: String,
    pub(crate) part: String,
    pub(crate) inputs: Vec<InputSig>,
    pub(crate) outputs: Vec<String>,
    pub(crate) checks: usize,
    pub(crate) joins: usize,
    pub(crate) line: String,
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn trim_to(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let cut: String = text.chars().take(max.saturating_sub(3)).collect();
    format!("{cut}...")
}

fn skip_dir(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(|name| name.to_str()),
        Some(".git" | "target" | "node_modules")
    )
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|err| format!("read dir {}: {err}\n", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("read entry {}: {err}\n", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            if !skip_dir(&path) {
                collect_files(root, &path, out)?;
            }
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("arcl") {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        out.push((rel, path));
    }
    Ok(())
}

fn format_input(input: &InputSig) -> String {
    match (&input.kind, &input.default) {
        (Some(kind), Some(default)) => format!("{}: {kind} = {default}", input.name),
        (Some(kind), None) => format!("{}: {kind}", input.name),
        (None, Some(default)) => format!("{} = {default}", input.name),
        (None, None) => input.name.clone(),
    }
}

fn extract_file(rel: &str, text: &str) -> Vec<PartSig> {
    let source = Source::new(rel, text.to_owned());
    let (parsed, _) = parse(&source);
    parsed
        .parts
        .iter()
        .filter(|part| arc_design::part_is_exported(&parsed, part))
        .map(|part| {
            let mut inputs = Vec::new();
            let mut outputs = Vec::new();
            let mut checks = 0_usize;
            let mut joins = 0_usize;
            for member in &part.members {
                match member {
                    Member::In(input) => {
                        let default = input
                            .value
                            .as_ref()
                            .and_then(|expr| text.get(expr.span.start..expr.span.end))
                            .map(|raw| trim_to(&collapse(raw), MAX_DEFAULT_LEN));
                        inputs.push(InputSig {
                            name: input.name.text.clone(),
                            kind: input.kind.as_ref().map(|kind| kind.text.clone()),
                            default,
                        });
                    }
                    Member::Set(field) | Member::Seal(field) => {
                        if !crate::show::read::is_prose_fact(&field.name.text) {
                            outputs.push(field.name.text.clone());
                        }
                    }
                    Member::Check { .. } => checks += 1,
                    Member::Join(_) => joins += 1,
                    Member::Let(_) | Member::When { .. } => {}
                }
            }
            let in_params: Vec<String> = inputs.iter().map(format_input).collect();
            let line = format!(
                "{rel}::{}({}) -> [{}] | {checks} checks | {joins} joins",
                part.name.text,
                in_params.join(", "),
                outputs.join(", ")
            );
            PartSig {
                file: rel.to_owned(),
                part: part.name.text.clone(),
                inputs,
                outputs,
                checks,
                joins,
                line,
            }
        })
        .collect()
}

pub(crate) fn scan(target: &Path, filter: Option<&str>) -> Result<Vec<PartSig>, String> {
    if !target.exists() {
        return Err(format!("path not found: {}\n", target.display()));
    }
    let mut files = Vec::new();
    if target.is_file() {
        if target.extension().and_then(|ext| ext.to_str()) != Some("arcl") {
            return Err(format!(
                "`{}` is not a .arcl file or folder\n",
                target.display()
            ));
        }
        let rel = target.file_name().map_or_else(
            || target.to_string_lossy().replace('\\', "/"),
            |name| name.to_string_lossy().into_owned(),
        );
        files.push((rel, target.to_path_buf()));
    } else if target.is_dir() {
        collect_files(target, target, &mut files)?;
    } else {
        return Err(format!(
            "`{}` is not a .arcl file or folder\n",
            target.display()
        ));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let needle = filter.map(str::to_ascii_lowercase);
    let mut sigs = Vec::new();
    for (rel, path) in files {
        let text = std::fs::read_to_string(&path)
            .map_err(|err| format!("read {}: {err}\n", path.display()))?;
        for sig in extract_file(&rel, &text) {
            if let Some(sub) = needle.as_deref()
                && !sig.line.to_ascii_lowercase().contains(sub)
            {
                continue;
            }
            sigs.push(sig);
        }
    }
    Ok(sigs)
}

pub(crate) fn text(path: &str, filter: Option<&str>) -> Outcome {
    let sigs = scan(Path::new(path), filter)?;
    let mut out = String::new();
    for sig in &sigs {
        out.line(format_args!("{}", sig.line));
    }
    Ok((out, true))
}

pub(crate) fn json(path: &str, filter: Option<&str>) -> Outcome {
    let sigs = scan(Path::new(path), filter)?;
    let mut out = serde_json::to_string_pretty(&sigs).map_err(|err| format!("{err}\n"))?;
    out.push('\n');
    Ok((out, true))
}

#[cfg(test)]
#[path = "sig.test.rs"]
mod tests;
