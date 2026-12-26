mod index;

use std::path::Path;

use arc_design::{Ask, Library, Value, attempt, bundled};
use arc_syntax::{Lines as _, Member, Source, parse};
use clap::Args;
use serde::Serialize;

use super::is_prose_fact;
use crate::Outcome;
use crate::folder::find::Broken;
use crate::folder::project::{FsStore, LoadedProject};
use crate::help::card;
use crate::suggest;

const MAX_DEFAULT_LEN: usize = 24;
const MAX_RECORD_DEFAULT_LEN: usize = 20;

#[derive(Args)]
pub(crate) struct InspectArgs {
    #[arg(
        long,
        conflicts_with_all = ["since", "source", "kit", "out", "deep", "why", "fields", "names", "like", "paths", "params", "steps", "cost", "toon", "impact"],
        help = "Compact interface card for every part in the file (inputs, outputs, checks, joins)"
    )]
    pub(crate) sig: bool,
    #[arg(
        long,
        value_name = "NAME",
        conflicts_with_all = ["since", "source", "kit", "out", "deep", "why", "fields", "names", "like", "paths", "params", "steps", "cost", "toon", "sig"],
        help = "Show every downstream fact, check and placement that depends on NAME"
    )]
    pub(crate) impact: Option<String>,
}

#[derive(Serialize)]
struct InputSig {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    default: Option<String>,
}

#[derive(Serialize)]
struct PartSig {
    part: String,
    inputs: Vec<InputSig>,
    outputs: Vec<String>,
    checks: usize,
    joins: usize,
}

#[derive(Serialize)]
struct ImpactView {
    target: String,
    matched: Vec<String>,
    facts: Vec<String>,
    checks: Vec<String>,
    placements: Vec<String>,
}

fn load_library(file: &str) -> Result<Library, Broken> {
    let project = LoadedProject::load(Path::new(file), &[], &FsStore)?;
    Ok(project.library(file)?)
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn compact_default(raw: &str) -> String {
    let flat = collapse(raw);
    if flat.starts_with('{') && flat.len() > MAX_RECORD_DEFAULT_LEN {
        return "{...}".to_owned();
    }
    if flat.chars().count() <= MAX_DEFAULT_LEN {
        return flat;
    }
    let cut: String = flat
        .chars()
        .take(MAX_DEFAULT_LEN.saturating_sub(3))
        .collect();
    format!("{cut}...")
}

fn load_source_text(file: &str) -> Result<(String, String), String> {
    if card::library(file) {
        let with_ext = if file.ends_with(".arcl") {
            file.to_owned()
        } else {
            format!("{file}.arcl")
        };
        if let Some(raw) = bundled(&with_ext) {
            return Ok((with_ext, raw.to_owned()));
        }
    }
    if let Some(raw) = bundled(file) {
        return Ok((file.to_owned(), raw.to_owned()));
    }
    if file.starts_with("std/") {
        return Err(card::missing_library(file));
    }
    let path = Path::new(file);
    if !path.exists() {
        return Err(format!("path not found: {file}\n"));
    }
    let text = std::fs::read_to_string(path).map_err(|err| format!("read {file}: {err}\n"))?;
    Ok((file.to_owned(), text))
}

fn part_sigs(file: &str) -> Result<Vec<PartSig>, String> {
    let (label, text) = load_source_text(file)?;
    let source = Source::new(label.as_str(), text.as_str());
    let (parsed, reports) = parse(&source);
    if !reports.is_empty() {
        return Err(crate::folder::find::shown(&reports));
    }
    Ok(parsed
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
                            .map(compact_default);
                        inputs.push(InputSig {
                            name: input.name.text.clone(),
                            kind: input.kind.as_ref().map(|kind| kind.text.clone()),
                            default,
                        });
                    }
                    Member::Set(field) | Member::Seal(field) => {
                        if !is_prose_fact(&field.name.text) {
                            outputs.push(field.name.text.clone());
                        }
                    }
                    Member::Check { .. } => checks += 1,
                    Member::Join(_) => joins += 1,
                    Member::Let(_) | Member::When { .. } => {}
                }
            }
            PartSig {
                part: part.name.text.clone(),
                inputs,
                outputs,
                checks,
                joins,
            }
        })
        .collect())
}

fn format_sig_line(sig: &PartSig) -> String {
    let inputs: Vec<String> = sig
        .inputs
        .iter()
        .map(|input| match (&input.kind, &input.default) {
            (Some(kind), Some(default)) => format!("{}:{kind}={default}", input.name),
            (Some(kind), None) => format!("{}:{kind}", input.name),
            (None, Some(default)) => format!("{}={default}", input.name),
            (None, None) => input.name.clone(),
        })
        .collect();
    let head = format!("{}({})", sig.part, inputs.join(", "));
    if sig.outputs.is_empty() {
        head
    } else {
        format!("{head} -> {{{}}}", sig.outputs.join(", "))
    }
}

pub(crate) fn sig_text(file: &str) -> Outcome {
    if index::is_std(file) {
        return index::std_text();
    }
    if index::is_rules(file) {
        return index::rules_text();
    }
    let sigs = part_sigs(file)?;
    let mut out = String::new();
    for sig in &sigs {
        out.line(format_args!("{}", format_sig_line(sig)));
    }
    Ok((out, true))
}

pub(crate) fn sig_json(file: &str) -> Outcome {
    if index::is_std(file) {
        return index::std_json();
    }
    if index::is_rules(file) {
        return index::rules_json();
    }
    let sigs = part_sigs(file)?;
    let text = serde_json::to_string_pretty(&sigs)
        .map(|raw| format!("{raw}\n"))
        .map_err(|err| format!("{err}\n"))?;
    Ok((text, true))
}

fn compute_impact(file: &str, target: &str) -> Result<ImpactView, Broken> {
    let library = load_library(file)?;
    let ask = Ask {
        study: true,
        light: true,
        ..crate::engine::ask()
    };
    let (design, _) = attempt(&library, None, &ask)?;
    let mut matched = Vec::new();
    let suffix = format!(".{target}");
    for node in design.root.walk() {
        for fact in &node.facts {
            if matches!(fact.value, Value::Thing { .. }) {
                continue;
            }
            let full = format!("{}.{}", node.path, fact.name);
            if full == target || full.ends_with(&suffix) {
                matched.push(full);
            }
        }
    }
    matched.sort();
    matched.dedup();
    if matched.is_empty() {
        let mut available = Vec::new();
        for node in design.root.walk() {
            for fact in &node.facts {
                if !matches!(fact.value, Value::Thing { .. }) {
                    available.push(format!("{}.{}", node.path, fact.name));
                }
            }
        }
        let fix = suggest::format_fix(
            target,
            available.iter().map(String::as_str),
            "check the path name",
        );
        return Err(Broken::Plain(format!(
            "no value matching `{target}` in {file}\n    fix: {fix}\n"
        )));
    }
    let reached = design
        .study
        .as_deref()
        .map(|study| study.impact(&matched))
        .unwrap_or_default();
    let mut facts = Vec::new();
    let mut checks = Vec::new();
    let mut placements = Vec::new();
    for entry in reached {
        if let Some((path, rest)) = entry.rsplit_once(" check ") {
            let label = rest
                .parse::<usize>()
                .ok()
                .and_then(|idx| design.checks.get(idx))
                .map_or_else(|| entry.clone(), |check| format!("{path}: {}", check.test));
            checks.push(label);
        } else if let Some(path) = entry.strip_suffix(" place") {
            placements.push(path.to_owned());
        } else {
            facts.push(entry);
        }
    }
    Ok(ImpactView {
        target: target.to_owned(),
        matched,
        facts,
        checks,
        placements,
    })
}

pub(crate) fn impact_text(file: &str, target: &str) -> Outcome {
    let view = compute_impact(file, target).map_err(Broken::shown)?;
    let mut out = String::new();
    out.line(format_args!(
        "impact {} ({} matched, {} facts, {} checks, {} placements)",
        view.target,
        view.matched.len(),
        view.facts.len(),
        view.checks.len(),
        view.placements.len()
    ));
    for item in &view.facts {
        out.line(format_args!("  fact   {item}"));
    }
    for item in &view.checks {
        out.line(format_args!("  check  {item}"));
    }
    for item in &view.placements {
        out.line(format_args!("  place  {item}"));
    }
    Ok((out, true))
}

pub(crate) fn impact_json(file: &str, target: &str) -> Outcome {
    let view = compute_impact(file, target).map_err(Broken::shown)?;
    let text = serde_json::to_string_pretty(&view)
        .map(|raw| format!("{raw}\n"))
        .map_err(|err| format!("{err}\n"))?;
    Ok((text, true))
}

#[cfg(test)]
#[path = "inspect.test.rs"]
mod tests;
