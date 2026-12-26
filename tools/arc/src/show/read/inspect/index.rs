use arc_design::share;
use arc_syntax::{ExprKind, Lines as _, Member, Part, Rule, Source, parse};
use serde::Serialize;

use crate::Outcome;

const MAX_DEFAULT: usize = 28;
const MAX_SUMMARY: usize = 160;
const SKIP_TABLES: &[&str] = &["outline", "open", "places", "marks", "medium", "ends"];

#[derive(Serialize)]
struct ParamSig {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    default: Option<String>,
}

#[derive(Serialize)]
struct PartEntry {
    kind: &'static str,
    module: String,
    name: String,
    inputs: Vec<ParamSig>,
    gives: Vec<String>,
    line: String,
}

#[derive(Serialize)]
struct TableEntry {
    kind: &'static str,
    module: String,
    name: String,
    columns: Vec<String>,
    rows: usize,
    line: String,
}

#[derive(Serialize)]
#[serde(untagged)]
enum StdEntry {
    Part(PartEntry),
    Table(TableEntry),
}

impl StdEntry {
    fn line(&self) -> &str {
        match self {
            Self::Part(one) => &one.line,
            Self::Table(one) => &one.line,
        }
    }
}

#[derive(Serialize)]
struct RuleEntry {
    pack: String,
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    summary: String,
    line: String,
}

pub(super) fn is_std(file: &str) -> bool {
    file == "std"
}

pub(super) fn is_rules(file: &str) -> bool {
    matches!(file, "rules" | "std/rules")
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn trim_to(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut end = max.saturating_sub(3);
    while !text.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    format!("{}...", text.get(..end).unwrap_or(""))
}

fn format_param(param: &ParamSig) -> String {
    match (&param.kind, &param.default) {
        (Some(kind), Some(default)) => format!("{}: {kind} = {default}", param.name),
        (Some(kind), None) => format!("{}: {kind}", param.name),
        (None, Some(default)) => format!("{} = {default}", param.name),
        (None, None) => param.name.clone(),
    }
}

fn part_entry(module: &str, part: &Part, source: &str) -> PartEntry {
    let mut inputs = Vec::new();
    let mut gives = Vec::new();
    for member in &part.members {
        match member {
            Member::In(input) => {
                let default = input
                    .value
                    .as_ref()
                    .and_then(|expr| source.get(expr.span.start..expr.span.end))
                    .map(|raw| trim_to(&collapse(raw), MAX_DEFAULT));
                inputs.push(ParamSig {
                    name: input.name.text.clone(),
                    kind: input.kind.as_ref().map(|kind| kind.text.clone()),
                    default,
                });
            }
            Member::Set(field) | Member::Seal(field) if field.name.text != "about" => {
                if !matches!(field.value.kind, ExprKind::Record { of: Some(_), .. }) {
                    gives.push(field.name.text.clone());
                }
            }
            Member::Set(_)
            | Member::Seal(_)
            | Member::Let(_)
            | Member::Join(_)
            | Member::Check { .. }
            | Member::When { .. } => {}
        }
    }
    let args: Vec<String> = inputs.iter().map(format_param).collect();
    let tail = if gives.is_empty() {
        String::new()
    } else {
        format!(" [gives: {}]", gives.join(", "))
    };
    let line = format!(
        "{module} :: part {}({}){tail}",
        part.name.text,
        args.join(", ")
    );
    PartEntry {
        kind: "part",
        module: module.to_owned(),
        name: part.name.text.clone(),
        inputs,
        gives,
        line,
    }
}

fn table_entries(module: &str, part: &Part) -> Vec<TableEntry> {
    let mut out = Vec::new();
    for member in &part.members {
        let (Member::Let(field) | Member::Set(field)) = member else {
            continue;
        };
        let field_name = field.name.text.as_str();
        if SKIP_TABLES.contains(&field_name) {
            continue;
        }
        let ExprKind::List(items) = &field.value.kind else {
            continue;
        };
        if items.is_empty() || (field_name != "rows" && items.len() < 2) {
            continue;
        }
        let mut columns = Vec::new();
        let mut all_records = true;
        for item in items {
            let ExprKind::Record { of: None, fields } = &item.kind else {
                all_records = false;
                break;
            };
            if fields.is_empty() {
                all_records = false;
                break;
            }
            for col in fields {
                if !columns.contains(&col.name.text) {
                    columns.push(col.name.text.clone());
                }
            }
        }
        if !all_records || columns.is_empty() {
            continue;
        }
        let name = if field_name == "rows" {
            part.name.text.clone()
        } else {
            format!("{}.{field_name}", part.name.text)
        };
        let rows = items.len();
        let line = format!(
            "{module} :: table {name}({}) [{rows} rows]",
            columns.join(", ")
        );
        out.push(TableEntry {
            kind: "table",
            module: module.to_owned(),
            name,
            columns,
            rows,
            line,
        });
    }
    out
}

fn collect_std() -> Vec<StdEntry> {
    let mut files: Vec<(&'static str, &'static str)> = share().parts.clone();
    files.sort_by_key(|(name, _)| *name);
    let mut out = Vec::new();
    for (file, text) in files {
        let module = format!("std/{file}");
        let source = Source::new(module.as_str(), text);
        let (parsed, _) = parse(&source);
        for part in &parsed.parts {
            out.push(StdEntry::Part(part_entry(&module, part, text)));
            for table in table_entries(&module, part) {
                out.push(StdEntry::Table(table));
            }
        }
    }
    out
}

fn extract_code(text: &str) -> Option<String> {
    for chunk in text.split('(').skip(1) {
        let Some((inside, _)) = chunk.split_once(')') else {
            continue;
        };
        let candidate = inside.trim();
        let has_dash = candidate.contains('-');
        let has_digit = candidate.chars().any(|ch| ch.is_ascii_digit());
        let valid = !candidate.is_empty()
            && candidate.len() <= 24
            && has_dash
            && has_digit
            && candidate
                .chars()
                .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '-');
        if valid {
            return Some(candidate.to_owned());
        }
    }
    None
}

fn strip_url(text: &str) -> &str {
    for mark in ["; https://", "; http://", " https://", " http://"] {
        if let Some((head, _)) = text.split_once(mark) {
            return head.trim_end_matches([';', ',', ' ']);
        }
    }
    text.trim()
}

fn rule_summary(rule: &Rule) -> (Option<String>, String) {
    if let Some(say) = &rule.say {
        let flat = collapse(say);
        let code = extract_code(&flat);
        let body = trim_to(strip_url(&flat), MAX_SUMMARY);
        return (code, body);
    }
    let binds: Vec<String> = rule
        .binds
        .iter()
        .map(|(var, kind)| format!("{} in {}", var.text, kind.text))
        .collect();
    let body = if binds.is_empty() {
        "rule check".to_owned()
    } else {
        format!("for {}", binds.join(", "))
    };
    (None, body)
}

fn collect_rules() -> Vec<RuleEntry> {
    let mut files: Vec<(&'static str, &'static str)> = share().rules.clone();
    files.sort_by_key(|(name, _)| *name);
    let mut out = Vec::new();
    for (file, text) in files {
        let pack = format!("std/{file}");
        let source = Source::new(pack.as_str(), text);
        let (parsed, _) = parse(&source);
        for rule in &parsed.rules {
            let id = rule.name.text.clone();
            let (code, summary) = rule_summary(rule);
            let line = format!("{pack} :: {id}: {summary}");
            out.push(RuleEntry {
                pack: pack.clone(),
                id,
                code,
                summary,
                line,
            });
        }
    }
    out
}

pub(super) fn std_text() -> Outcome {
    let mut out = String::new();
    for entry in collect_std() {
        out.line(format_args!("{}", entry.line()));
    }
    Ok((out, true))
}

pub(super) fn std_json() -> Outcome {
    let entries = collect_std();
    let text = serde_json::to_string_pretty(&entries)
        .map(|raw| format!("{raw}\n"))
        .map_err(|err| format!("{err}\n"))?;
    Ok((text, true))
}

pub(super) fn rules_text() -> Outcome {
    let mut out = String::new();
    for entry in collect_rules() {
        out.line(format_args!("{}", entry.line));
    }
    Ok((out, true))
}

pub(super) fn rules_json() -> Outcome {
    let entries = collect_rules();
    let text = serde_json::to_string_pretty(&entries)
        .map(|raw| format!("{raw}\n"))
        .map_err(|err| format!("{err}\n"))?;
    Ok((text, true))
}
