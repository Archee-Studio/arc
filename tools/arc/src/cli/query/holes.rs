use std::path::Path;

use arc_design::{Design, Node, Value, attempt};
use arc_syntax::{Expr, ExprKind, Lines as _, Member, Source};
use clap::Args as Group;
use serde::Serialize;

use crate::Outcome;
use crate::folder::project::{FsStore, LoadedProject};

#[derive(Group)]
pub(crate) struct Args {
    #[arg(help = "Path to a .arcl file")]
    file: String,
    #[arg(long, help = "Print JSON array of typed holes and ranked candidates")]
    json: bool,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct HoleCandidate {
    pub(crate) value: String,
    pub(crate) passing: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) headroom: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct HoleEntry {
    pub(crate) part: String,
    pub(crate) field: String,
    pub(crate) line: usize,
    pub(crate) kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) solved_value: Option<String>,
    pub(crate) constraints: Vec<String>,
    pub(crate) candidates: Vec<HoleCandidate>,
}

fn find_domain_values(design: Option<&Design>, part: &str, domain_text: &str) -> Vec<Value> {
    let Some(design) = design else {
        return Vec::new();
    };
    let clean = domain_text.trim();
    if let Some(node) = design
        .root
        .walk()
        .find(|n| n.name == part || n.of == part || n.path.ends_with(&format!(".{part}")))
    {
        if let Some(Value::List(items)) = node.fact(clean) {
            return items.clone();
        }
        for child in &node.nodes {
            if let Some(Value::List(items)) = child.fact(clean) {
                return items.clone();
            }
        }
    }
    if let Some(node) = design
        .root
        .walk()
        .find(|n| n.fact(clean).is_some_and(|v| matches!(v, Value::List(_))))
        && let Some(Value::List(items)) = node.fact(clean)
    {
        return items.clone();
    }
    Vec::new()
}

fn collect_inline_list(expr: &Expr, source: &str) -> Vec<String> {
    match &expr.kind {
        ExprKind::List(items) => items
            .iter()
            .filter_map(|item| source.get(item.span.start..item.span.end))
            .map(|s| s.trim().to_owned())
            .collect(),
        _ => Vec::new(),
    }
}

fn collect_constraints(node: &Node, field: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(host) = &node.host {
        out.push(format!("joined on {host}"));
    }
    for fact in &node.facts {
        if fact.name != field && fact.formula.contains(field) {
            out.push(format!("used by {} = {}", fact.name, fact.formula));
        }
    }
    if out.len() > 5 {
        out.truncate(5);
    }
    out
}

fn rank_candidates(
    solved: Option<&Value>,
    values: Vec<Value>,
    inline: Vec<String>,
) -> Vec<HoleCandidate> {
    let target = solved.and_then(Value::number).map(|q| q.base);
    let mut out = Vec::new();
    if !values.is_empty() {
        for value in values {
            let num = value.number().map(|q| q.base);
            let (passing, headroom) = match (target, num) {
                (Some(t), Some(v)) if t.abs() > 1e-12 => {
                    let ratio = (v - t) / t.abs();
                    (v + 1e-9 >= t, Some((ratio * 1000.0).round() / 1000.0))
                }
                _ => (true, None),
            };
            out.push(HoleCandidate {
                value: value.to_string(),
                passing,
                headroom,
            });
        }
        out.sort_by(|a, b| {
            b.passing.cmp(&a.passing).then_with(|| {
                a.headroom
                    .unwrap_or(f64::INFINITY)
                    .abs()
                    .total_cmp(&b.headroom.unwrap_or(f64::INFINITY).abs())
            })
        });
        out.truncate(5);
        return out;
    }
    for text in inline.into_iter().take(5) {
        let passing = solved
            .map(|v| v.to_string())
            .is_none_or(|s| s == text || text.contains(&s));
        out.push(HoleCandidate {
            value: text,
            passing,
            headroom: None,
        });
    }
    out
}

fn find_ast_domain_list(
    parsed: &arc_syntax::File,
    source: &str,
    part: &str,
    domain_text: &str,
) -> Vec<String> {
    let clean = domain_text.trim();
    for p in &parsed.parts {
        if p.name.text != part {
            continue;
        }
        for member in &p.members {
            let (Member::Set(f) | Member::Let(f) | Member::Seal(f)) = member else {
                continue;
            };
            if f.name.text == clean {
                let items = collect_inline_list(&f.value, source);
                if !items.is_empty() {
                    return items;
                }
            }
        }
    }
    Vec::new()
}

fn inspect_expr(
    parsed: &arc_syntax::File,
    source: &Source,
    part: &str,
    field: &str,
    expr: &Expr,
    design: Option<&Design>,
    out: &mut Vec<HoleEntry>,
) {
    let line = source.text.get(..expr.span.start).map_or(1, |prefix| {
        prefix.bytes().filter(|&b| b == b'\n').count() + 1
    });
    let node = design.and_then(|d| {
        d.root
            .walk()
            .find(|n| n.name == part || n.of == part || n.path.ends_with(&format!(".{part}")))
    });
    let solved = node.and_then(|n| n.fact(field));
    let constraints = node.map_or_else(Vec::new, |n| collect_constraints(n, field));
    match &expr.kind {
        ExprKind::Hole => {
            out.push(HoleEntry {
                part: part.to_owned(),
                field: field.to_owned(),
                line,
                kind: "hole".to_owned(),
                solved_value: solved.map(ToString::to_string),
                constraints,
                candidates: Vec::new(),
            });
        }
        ExprKind::HolePick { domain } => {
            let domain_text = source
                .text
                .get(domain.span.start..domain.span.end)
                .unwrap_or("")
                .trim();
            let mut inline = collect_inline_list(domain, &source.text);
            let vals = find_domain_values(design, part, domain_text);
            if vals.is_empty() && inline.is_empty() {
                inline = find_ast_domain_list(parsed, &source.text, part, domain_text);
            }
            let candidates = rank_candidates(solved, vals, inline);
            out.push(HoleEntry {
                part: part.to_owned(),
                field: field.to_owned(),
                line,
                kind: format!("? in {domain_text}"),
                solved_value: solved.map(ToString::to_string),
                constraints,
                candidates,
            });
        }
        _ => {}
    }
}

pub(crate) fn scan_holes(file: &str) -> Result<Vec<HoleEntry>, String> {
    let raw =
        std::fs::read_to_string(file).map_err(|err| format!("could not read `{file}`: {err}\n"))?;
    let source = Source::new(file, raw);
    let (parsed, _) = arc_syntax::parse(&source);
    let solved_design = LoadedProject::load(Path::new(file), &[], &FsStore)
        .ok()
        .and_then(|proj| proj.library(file).ok())
        .and_then(|lib| {
            let ask = arc_design::Ask {
                light: true,
                ..crate::engine::ask()
            };
            attempt(&lib, None, &ask).ok().map(|(d, _)| d)
        });
    let mut out = Vec::new();
    for part in &parsed.parts {
        for member in &part.members {
            match member {
                Member::Set(field) | Member::Let(field) | Member::Seal(field) => {
                    inspect_expr(
                        &parsed,
                        &source,
                        &part.name.text,
                        &field.name.text,
                        &field.value,
                        solved_design.as_ref(),
                        &mut out,
                    );
                }
                Member::In(input) => {
                    if let Some(default) = &input.value {
                        inspect_expr(
                            &parsed,
                            &source,
                            &part.name.text,
                            &input.name.text,
                            default,
                            solved_design.as_ref(),
                            &mut out,
                        );
                    }
                }
                Member::Join(_) | Member::Check { .. } | Member::When { .. } => {}
            }
        }
    }
    Ok(out)
}

fn render_text(file: &str, holes: &[HoleEntry]) -> String {
    if holes.is_empty() {
        return format!("holes in {file}: none\n");
    }
    let mut out = String::new();
    out.line(format_args!("holes in {file} ({}):", holes.len()));
    for hole in holes {
        let solved = hole.solved_value.as_deref().unwrap_or("unsolved");
        out.line(format_args!(
            "  {file}:{}  {}.{}  [{}] -> {solved}",
            hole.line, hole.part, hole.field, hole.kind
        ));
        for constraint in &hole.constraints {
            out.line(format_args!("    constraint: {constraint}"));
        }
        for (idx, cand) in hole.candidates.iter().enumerate() {
            let status = if cand.passing { "pass" } else { "fail" };
            let margin = cand
                .headroom
                .map_or_else(String::new, |h| format!(" (headroom {h:+.3})"));
            out.line(format_args!(
                "    #{} {} [{status}]{margin}",
                idx + 1,
                cand.value
            ));
        }
    }
    out
}

pub(crate) fn run(args: Args) -> Outcome {
    let holes = scan_holes(&args.file)?;
    let text = if args.json {
        let body = serde_json::to_string_pretty(&holes).map_err(|err| format!("{err}\n"))?;
        format!("{body}\n")
    } else {
        render_text(&args.file, &holes)
    };
    Ok((text, true))
}
