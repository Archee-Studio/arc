use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use arc_design::{
    FitClass, FitLimits, Library, MateClearance, Node, Value, bundled, bundled_parsed, design,
    fit_limits, mate_fit, part_is_exported, share,
};
use arc_syntax::Lines as _;
use clap::Args as Group;
use serde::{Deserialize, Serialize};

use crate::Outcome;

#[derive(Deserialize)]
struct EvalLabels {
    mate_label: String,
    hole_label: String,
}

fn eval_labels() -> &'static EvalLabels {
    static LABELS: OnceLock<EvalLabels> = OnceLock::new();
    LABELS.get_or_init(|| {
        serde_json::from_str(include_str!("eval_labels.json")).unwrap_or(EvalLabels {
            mate_label: "mate".to_owned(),
            hole_label: "hole".to_owned(),
        })
    })
}

#[derive(Group)]
pub(super) struct Args {
    #[arg(
        trailing_var_arg = true,
        allow_hyphen_values = true,
        required = true,
        help = "Arc expression to evaluate, e.g. `120 mm @ H7/k6` or `10 kW / (1460 rpm)`"
    )]
    expr: Vec<String>,
    #[arg(
        long,
        value_name = "MODEL.arcl",
        help = "Load a design file so expressions can reference its parts and facts"
    )]
    pub(super) file: Option<String>,
    #[arg(
        long = "use",
        value_name = "MODULE",
        help = "Extra std module(s) to import (auto-detected otherwise)"
    )]
    uses: Vec<String>,
    #[arg(long, help = "Evaluate each argument as a row and print a table")]
    table: bool,
    #[arg(long, conflicts_with = "json", help = "With --table, print CSV rows")]
    csv: bool,
    #[arg(long, help = "Print the evaluated result as JSON")]
    json: bool,
}

#[derive(Serialize)]
pub(crate) struct EvalFit {
    code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lower_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    upper_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    min_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hole_mm: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mate_mm: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    min_clearance_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_clearance_mm: Option<f64>,
}

#[derive(Serialize)]
pub(crate) struct EvalOutput {
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    expr: String,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    base: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fit: Option<EvalFit>,
}

fn words_of(expr: &str) -> BTreeSet<String> {
    expr.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

fn is_fit_token(token: &str) -> bool {
    let Some(at) = token.find(|c: char| c.is_ascii_digit()) else {
        return false;
    };
    let (letters, digits) = token.split_at(at);
    !letters.is_empty()
        && letters.len() <= 2
        && letters.bytes().all(|b| b.is_ascii_alphabetic())
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
}

fn split_paired_fit(expr: &str) -> Option<(&str, &str, &str)> {
    let (lhs, rhs) = expr.rsplit_once('@')?;
    let spec = rhs.trim();
    if let Some((hole, mate)) = spec.split_once('/') {
        let (hole, mate) = (hole.trim(), mate.trim());
        if is_fit_token(hole) && is_fit_token(mate) {
            return Some((lhs.trim(), hole, mate));
        }
    }
    None
}

fn detect_imports(expr: &str, extra: &[String]) -> Vec<String> {
    let tokens = words_of(expr);
    let mut mods = BTreeSet::new();
    for item in extra {
        let normalized = if item.starts_with("std/") {
            item.trim_end_matches(".arcl").to_owned()
        } else {
            format!("std/{}", item.trim_end_matches(".arcl"))
        };
        mods.insert(normalized);
    }
    let known = share();
    for (file, _) in &known.parts {
        let Some(stem) = file.strip_suffix(".arcl") else {
            continue;
        };
        let key = format!("std/{file}");
        let Some(parsed) = bundled_parsed(&key) else {
            continue;
        };
        let matched =
            parsed.file.parts.iter().any(|part| {
                tokens.contains(&part.name.text) && part_is_exported(&parsed.file, part)
            });
        if matched {
            mods.insert(format!("std/{stem}"));
        }
    }
    mods.into_iter().collect()
}

fn desugar_member_access(expr: &str) -> (Option<String>, String) {
    let trimmed = expr.trim();
    if let Some(close) = trimmed.rfind('}')
        && let Some(after) = trimmed.get(close + 1..)
        && let Some(field) = after.strip_prefix('.')
    {
        let field = field.trim();
        let valid_field = !field.is_empty()
            && field
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.');
        if valid_field && let Some(head) = trimmed.get(..=close) {
            return (
                Some(format!("eval_item = {head}")),
                format!("eval_item.{field}"),
            );
        }
    }
    (None, trimmed.to_owned())
}

fn solve_expr(
    expr: &str,
    extra_uses: &[String],
    extra_lets: &[(String, String)],
) -> Result<Value, String> {
    let imports = detect_imports(expr, extra_uses);
    let (bind, target) = desugar_member_access(expr);
    let mut source = String::from("arc 0.1.0\n");
    for imp in &imports {
        source.line(format_args!("use {imp}"));
    }
    source.line(format_args!("part eval_tmp {{"));
    for (name, literal) in extra_lets {
        source.line(format_args!("  let {name} = {literal}"));
    }
    if let Some(line) = bind {
        source.line(format_args!("  {line}"));
    }
    source.line(format_args!("  result = {target}"));
    source.line(format_args!("}}"));
    let library = Library::load("eval.arcl", &|name| {
        if name == "eval.arcl" {
            Some(source.clone())
        } else {
            bundled(name).map(str::to_owned)
        }
    })
    .map_err(|reports| crate::folder::find::shown(&reports))?;
    let (solved, _) =
        design(&library, None).map_err(|reports| crate::folder::find::shown(&reports))?;
    solved
        .root
        .fact("result")
        .cloned()
        .ok_or_else(|| "expression produced no value\n".to_owned())
}

fn value_to_arc_literal(value: &Value) -> Option<String> {
    match value {
        Value::Number(qty) => {
            if !qty.base.is_finite() {
                return None;
            }
            let (shown_num, shown_unit) = qty.shown();
            if shown_unit.is_empty() {
                Some(shown_num)
            } else {
                Some(format!("{shown_num} {shown_unit}"))
            }
        }
        Value::Flag(b) => Some(b.to_string()),
        Value::Text(s) => {
            let clean = s.replace(['\r', '\n'], " ").replace('"', "'");
            Some(format!("\"{clean}\""))
        }
        _ => None,
    }
}

fn collect_model_facts(node: &Node, prefix: &str, out: &mut BTreeMap<String, String>) {
    for fact in &node.facts {
        let Some(lit) = value_to_arc_literal(&fact.value) else {
            continue;
        };
        let full = if prefix.is_empty() {
            fact.name.clone()
        } else {
            format!("{prefix}.{}", fact.name)
        };
        out.insert(full, lit.clone());
        if prefix.is_empty() {
            out.entry(fact.name.clone()).or_insert(lit);
        }
    }
    for child in &node.nodes {
        let next = if prefix.is_empty() {
            child.name.clone()
        } else {
            format!("{prefix}.{}", child.name)
        };
        collect_model_facts(child, &next, out);
    }
}

pub(crate) fn load_model_facts(file: &str) -> Result<BTreeMap<String, String>, String> {
    let (mut solved, bodies) = crate::folder::find::build(file, None)?;
    crate::show::weigh::fill(&mut solved, &bodies);
    let mut facts = BTreeMap::new();
    let root_name = solved.root.name.clone();
    collect_model_facts(&solved.root, &root_name, &mut facts);
    collect_model_facts(&solved.root, "", &mut facts);
    Ok(facts)
}

fn substitute_facts(
    expr: &str,
    facts: &BTreeMap<String, String>,
) -> (String, Vec<(String, String)>) {
    let bytes = expr.as_bytes();
    let mut out = String::with_capacity(expr.len());
    let mut bindings: Vec<(String, String)> = Vec::new();
    let mut assigned: BTreeMap<String, String> = BTreeMap::new();
    let mut idx = 0_usize;
    let mut in_string = false;
    while let Some(&b) = bytes.get(idx) {
        if in_string {
            if let Some(ch) = expr.get(idx..).and_then(|s| s.chars().next()) {
                out.push(ch);
                if ch == '"' || ch == '\n' {
                    in_string = false;
                }
                idx += ch.len_utf8();
            } else {
                break;
            }
            continue;
        }
        if b == b'"' {
            in_string = true;
            out.push('"');
            idx += 1;
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = idx;
            while let Some(&c) = bytes.get(idx) {
                if c.is_ascii_alphanumeric() || c == b'_' || c == b'.' {
                    idx += 1;
                } else {
                    break;
                }
            }
            let token = expr.get(start..idx).unwrap_or("");
            let trimmed = token.trim_end_matches('.');
            let trailing_dots = token.get(trimmed.len()..).unwrap_or("");
            let prev_is_dot = start > 0 && bytes.get(start - 1) == Some(&b'.');
            if !prev_is_dot && let Some(literal) = facts.get(trimmed) {
                let alias = assigned.entry(trimmed.to_owned()).or_insert_with(|| {
                    let name = format!("_ctx{}", bindings.len());
                    bindings.push((name.clone(), literal.clone()));
                    name
                });
                out.push_str(alias);
                out.push_str(trailing_dots);
            } else {
                out.push_str(token);
            }
            continue;
        }
        if let Some(ch) = expr.get(idx..).and_then(|s| s.chars().next()) {
            out.push(ch);
            idx += ch.len_utf8();
        } else {
            break;
        }
    }
    (out, bindings)
}

fn fit_class_label(kind: FitClass) -> &'static str {
    match kind {
        FitClass::Clearance => "clearance",
        FitClass::Transition => "transition",
        FitClass::Interference => "interference",
    }
}

fn paired_fit_info(nom: f64, hole: &str, mate_code: &str) -> Option<EvalFit> {
    let hole_lim: FitLimits = fit_limits(nom, hole)?;
    let mate_lim: FitLimits = fit_limits(nom, mate_code)?;
    let mate: MateClearance = mate_fit(nom, hole, nom, mate_code)?;
    Some(EvalFit {
        code: format!("{hole}/{mate_code}"),
        class: Some(fit_class_label(mate.kind).to_owned()),
        lower_mm: None,
        upper_mm: None,
        min_mm: None,
        max_mm: None,
        hole_mm: Some([hole_lim.lower_mm, hole_lim.upper_mm]),
        mate_mm: Some([mate_lim.lower_mm, mate_lim.upper_mm]),
        min_clearance_mm: Some(mate.min_clearance_mm),
        max_clearance_mm: Some(mate.max_clearance_mm),
    })
}

fn single_fit_info(nom: f64, code: &str) -> Option<EvalFit> {
    let lim = fit_limits(nom, code)?;
    Some(EvalFit {
        code: code.to_owned(),
        class: None,
        lower_mm: Some(lim.lower_mm),
        upper_mm: Some(lim.upper_mm),
        min_mm: Some(lim.min_mm(nom)),
        max_mm: Some(lim.max_mm(nom)),
        hole_mm: None,
        mate_mm: None,
        min_clearance_mm: None,
        max_clearance_mm: None,
    })
}

#[cfg(test)]
pub(crate) fn evaluate_expr(expr: &str, extra_uses: &[String]) -> Result<EvalOutput, String> {
    evaluate_expr_with_facts(expr, extra_uses, &BTreeMap::new(), None)
}

pub(crate) fn evaluate_expr_with_facts(
    expr: &str,
    extra_uses: &[String],
    facts: &BTreeMap<String, String>,
    label: Option<String>,
) -> Result<EvalOutput, String> {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return Err(
            "give an expression to evaluate, e.g. `arc eval '10 kW / (1460 rpm)'`\n".to_owned(),
        );
    }
    let (value, paired) = if let Some((lhs, hole, mate_code)) = split_paired_fit(trimmed) {
        let (rewritten, lets) = substitute_facts(lhs, facts);
        (
            solve_expr(&rewritten, extra_uses, &lets)?,
            Some((hole, mate_code)),
        )
    } else {
        let (rewritten, lets) = substitute_facts(trimmed, facts);
        (solve_expr(&rewritten, extra_uses, &lets)?, None)
    };
    let text = value.to_string();
    let (num_value, base, unit, fit) = match &value {
        Value::Number(qty) => {
            let fit = if let Some((hole, mate_code)) = paired {
                paired_fit_info(qty.base, hole, mate_code)
            } else {
                qty.fit
                    .as_deref()
                    .and_then(|code| single_fit_info(qty.base, code))
            };
            let (shown_num, shown_unit) = qty.shown();
            let parsed_num = shown_num.parse::<f64>().unwrap_or(qty.base);
            let display = (!shown_unit.is_empty()).then_some(shown_unit);
            (Some(parsed_num), Some(qty.base), display, fit)
        }
        _ => (None, None, None, None),
    };
    Ok(EvalOutput {
        label,
        expr: trimmed.to_owned(),
        text,
        value: num_value,
        base,
        unit,
        fit,
    })
}

fn render_text(out: &EvalOutput) -> String {
    let mut text = String::new();
    match &out.fit {
        Some(fit) if fit.min_clearance_mm.is_some() => {
            let nom = out.base.unwrap_or(0.0);
            let labels = eval_labels();
            let [hl, hu] = fit.hole_mm.unwrap_or([0.0, 0.0]);
            let [sl, su] = fit.mate_mm.unwrap_or([0.0, 0.0]);
            let min_c = fit.min_clearance_mm.unwrap_or(0.0);
            let max_c = fit.max_clearance_mm.unwrap_or(0.0);
            let class = fit.class.as_deref().unwrap_or("fit");
            text.line(format_args!("{nom:.3} mm @ {} ({class})", fit.code));
            text.line(format_args!(
                "  {:<6} [{hl:+.4}, {hu:+.4}] mm  ({:.4}..{:.4} mm)",
                labels.hole_label,
                nom + hl,
                nom + hu
            ));
            text.line(format_args!(
                "  {:<6} [{sl:+.4}, {su:+.4}] mm  ({:.4}..{:.4} mm)",
                labels.mate_label,
                nom + sl,
                nom + su
            ));
            text.line(format_args!("  clear  [{min_c:+.4}, {max_c:+.4}] mm"));
        }
        Some(fit) => {
            let lo = fit.lower_mm.unwrap_or(0.0);
            let hi = fit.upper_mm.unwrap_or(0.0);
            let mn = fit.min_mm.unwrap_or(0.0);
            let mx = fit.max_mm.unwrap_or(0.0);
            text.line(format_args!("{}", out.text));
            text.line(format_args!(
                "  fit {}  [{lo:+.4}, {hi:+.4}] mm  ({mn:.4}..{mx:.4} mm)",
                fit.code
            ));
        }
        None => {
            text.line(format_args!("{}", out.text));
        }
    }
    text
}

fn split_label(raw: &str) -> (Option<String>, &str) {
    if let Some((lhs, rhs)) = raw.split_once('=') {
        let label = lhs.trim();
        let rhs_trim = rhs.trim();
        let is_label = !label.is_empty()
            && !rhs.starts_with('=')
            && !label.ends_with(['!', '<', '>'])
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.');
        if is_label && !rhs_trim.is_empty() {
            return (Some(label.to_owned()), rhs_trim);
        }
    }
    (None, raw.trim())
}

fn csv_cell(raw: &str) -> String {
    if raw.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", raw.replace('"', "\"\""))
    } else {
        raw.to_owned()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TableFormat {
    Text,
    Csv,
}

fn render_table(rows: &[EvalOutput], format: TableFormat) -> String {
    let mut out = String::new();
    if format == TableFormat::Csv {
        out.line(format_args!("label,value,unit,text,expr"));
        for row in rows {
            let label = row.label.as_deref().unwrap_or("");
            let value = row.value.map_or_else(String::new, |v| v.to_string());
            let unit = row.unit.as_deref().unwrap_or("");
            out.line(format_args!(
                "{},{},{},{},{}",
                csv_cell(label),
                csv_cell(&value),
                csv_cell(unit),
                csv_cell(&row.text),
                csv_cell(&row.expr)
            ));
        }
    } else {
        out.line(format_args!("label | value | unit | expr"));
        for row in rows {
            let label = row.label.as_deref().unwrap_or("-");
            let value = row
                .value
                .map_or_else(|| row.text.clone(), |v| v.to_string());
            let unit = row.unit.as_deref().unwrap_or("-");
            out.line(format_args!("{label} | {value} | {unit} | {}", row.expr));
        }
    }
    out
}

pub(super) fn run(args: Args) -> Outcome {
    let facts = match args.file.as_deref() {
        Some(path) => load_model_facts(path)?,
        None => BTreeMap::new(),
    };
    if args.table {
        let mut rows = Vec::with_capacity(args.expr.len());
        for raw in &args.expr {
            let (label, expr) = split_label(raw);
            rows.push(evaluate_expr_with_facts(expr, &args.uses, &facts, label)?);
        }
        let text = if args.json {
            let body = serde_json::to_string_pretty(&rows).map_err(|err| format!("{err}\n"))?;
            format!("{body}\n")
        } else {
            let format = if args.csv {
                TableFormat::Csv
            } else {
                TableFormat::Text
            };
            render_table(&rows, format)
        };
        return Ok((text, true));
    }
    let expr = args.expr.join(" ");
    let out = evaluate_expr_with_facts(&expr, &args.uses, &facts, None)?;
    let text = if args.json {
        let body = serde_json::to_string_pretty(&out).map_err(|err| format!("{err}\n"))?;
        format!("{body}\n")
    } else {
        render_text(&out)
    };
    Ok((text, true))
}

#[cfg(test)]
#[path = "eval.test.rs"]
mod tests;
