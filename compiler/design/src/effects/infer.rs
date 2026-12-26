use std::collections::BTreeSet;

use arc_syntax::{Expr, ExprKind, Field, File, Member, Part, RecordItem, Source, Span};

use super::{Effect, EffectTag, Provenance, vocab};
use crate::library::Library;
use crate::lint::line_at;
use crate::model::{Design, Node};
use crate::value::Value;

const CAST_TOKENS: &[&str] = &["gx", "gang", "en-gjl", "en-gjs", "ggg", "cast", "đúc"];
const STEEL_TOKENS: &[&str] = &[
    "c45", "40cr", "ct3", "s45c", "thép", "steel", "6061", "7075",
];
const MACHINED_PROCESSES: &[&str] = &["machined", "turn", "mill", "drill", "bore", "grind", "cnc"];
const LUBE_TOKENS: &[&str] = &["oil", "grease", "dầu", "mỡ", "lube", "lubric"];
const LUBE_PARTS: &[&str] = &[
    "lubric",
    "oil_bath",
    "breather",
    "dipstick",
    "sight_glass",
    "drain_plug",
];
const SEAL_PARTS: &[&str] = &[
    "seal",
    "oring",
    "o_ring",
    "gasket",
    "packing",
    "simmering",
    "lip_seal",
];
const THERMAL_TOKENS: &[&str] = &[
    "temp",
    "thermal",
    "heat",
    "cool",
    "expan",
    "power_loss",
    "delta_t",
];

fn matches_any<S: AsRef<str>>(lower: &str, tokens: &[S]) -> bool {
    tokens.iter().any(|needle| lower.contains(needle.as_ref()))
}

fn push_unique(
    seen: &mut BTreeSet<(String, Effect)>,
    out: &mut Vec<EffectTag>,
    part: &str,
    effect: Effect,
    provenance: Provenance,
) {
    if !seen.insert((part.to_owned(), effect)) {
        return;
    }
    out.push(EffectTag {
        part: part.to_owned(),
        effect,
        capabilities: effect.required_capabilities().to_vec(),
        provenance,
    });
}

fn prov(source: &Source, span: Span, reason: impl Into<String>) -> Provenance {
    Provenance {
        file: source.name.clone(),
        line: line_at(&source.text, span.start),
        span_start: span.start,
        span_end: span.end,
        reason: reason.into(),
    }
}

fn classify_part_name(lower: &str) -> Option<(Effect, &'static str)> {
    if matches_any(lower, SEAL_PARTS) {
        return Some((Effect::Sealed, "seal component"));
    }
    if matches_any(lower, &vocab().rotating_parts) {
        return Some((Effect::Rotating, "rotating component"));
    }
    if matches_any(lower, &vocab().fastener_parts) {
        return Some((Effect::Fastened, "fastener component"));
    }
    if matches_any(lower, LUBE_PARTS) {
        return Some((Effect::Lubricated, "lubrication component"));
    }
    None
}

fn classify_material(lower: &str) -> Option<(Effect, &'static str)> {
    if matches_any(lower, CAST_TOKENS) {
        return Some((Effect::Cast, "cast material"));
    }
    if matches_any(lower, STEEL_TOKENS) {
        return Some((Effect::Machined, "machined alloy"));
    }
    None
}

fn inspect_field_ast(
    source: &Source,
    part_name: &str,
    parent_key: Option<&str>,
    field: &Field,
    seen: &mut BTreeSet<(String, Effect)>,
    out: &mut Vec<EffectTag>,
) {
    let key = field.name.text.to_ascii_lowercase();
    let span = field.name.span;

    if key == "draft" {
        push_unique(
            seen,
            out,
            part_name,
            Effect::Cast,
            prov(source, span, "draft angle field"),
        );
    }
    if key == "thread" || key == "pitch" {
        push_unique(
            seen,
            out,
            part_name,
            Effect::Fastened,
            prov(
                source,
                span,
                format!("fastener field `{}`", field.name.text),
            ),
        );
    }
    if key == "roughness" || key == "ra" {
        push_unique(
            seen,
            out,
            part_name,
            Effect::Machined,
            prov(source, span, format!("finish field `{}`", field.name.text)),
        );
    }
    if key == "squeeze" || key == "seal_fit" || (parent_key == Some("cad") && key == "seal") {
        push_unique(
            seen,
            out,
            part_name,
            Effect::Sealed,
            prov(source, span, format!("seal field `{}`", field.name.text)),
        );
    }
    if key == "torque" {
        push_unique(
            seen,
            out,
            part_name,
            Effect::Rotating,
            prov(source, span, "torque load field"),
        );
    }
    if matches_any(&key, THERMAL_TOKENS) {
        push_unique(
            seen,
            out,
            part_name,
            Effect::Thermal,
            prov(source, span, format!("thermal field `{}`", field.name.text)),
        );
    }

    if let ExprKind::Text(val) = &field.value.kind {
        let lower = val.to_ascii_lowercase();
        if key == "material"
            && let Some((eff, why)) = classify_material(&lower)
        {
            push_unique(
                seen,
                out,
                part_name,
                eff,
                prov(source, field.value.span, format!("{why} `{val}`")),
            );
        }
        if matches!(key.as_str(), "medium" | "fluid" | "lubricant")
            && matches_any(&lower, LUBE_TOKENS)
        {
            let origin = parent_key.map_or(key.clone(), |p| format!("{p}.{key}"));
            push_unique(
                seen,
                out,
                part_name,
                Effect::Lubricated,
                prov(source, field.value.span, format!("{origin} = `{val}`")),
            );
        }
        if (key == "kind" && parent_key == Some("cad"))
            || (key == "process" && parent_key == Some("dfm"))
        {
            if lower.contains("cast") {
                push_unique(
                    seen,
                    out,
                    part_name,
                    Effect::Cast,
                    prov(source, field.value.span, format!("process `{val}`")),
                );
            } else if matches_any(&lower, MACHINED_PROCESSES) {
                push_unique(
                    seen,
                    out,
                    part_name,
                    Effect::Machined,
                    prov(source, field.value.span, format!("process `{val}`")),
                );
            }
        }
    }

    inspect_expr_ast(source, part_name, Some(&key), &field.value, seen, out);
}

fn inspect_expr_ast(
    source: &Source,
    part_name: &str,
    parent_key: Option<&str>,
    expr: &Expr,
    seen: &mut BTreeSet<(String, Effect)>,
    out: &mut Vec<EffectTag>,
) {
    match &expr.kind {
        ExprKind::Record { of, fields } => {
            if let Some(kind_name) = of {
                let lower = kind_name.text.to_ascii_lowercase();
                if let Some((eff, why)) = classify_part_name(&lower) {
                    push_unique(
                        seen,
                        out,
                        part_name,
                        eff,
                        prov(
                            source,
                            kind_name.span,
                            format!("{why} `{}`", kind_name.text),
                        ),
                    );
                }
            }
            for field in fields {
                inspect_field_ast(source, part_name, parent_key, field, seen, out);
            }
        }
        ExprKind::Spread { of, items } => {
            if let Some(kind_name) = of {
                let lower = kind_name.text.to_ascii_lowercase();
                if let Some((eff, why)) = classify_part_name(&lower) {
                    push_unique(
                        seen,
                        out,
                        part_name,
                        eff,
                        prov(
                            source,
                            kind_name.span,
                            format!("{why} `{}`", kind_name.text),
                        ),
                    );
                }
            }
            for item in items {
                match item {
                    RecordItem::Spread(inner) => {
                        inspect_expr_ast(source, part_name, parent_key, inner, seen, out);
                    }
                    RecordItem::Field(field) => {
                        inspect_field_ast(source, part_name, parent_key, field, seen, out);
                    }
                }
            }
        }
        ExprKind::Tolerance { .. } => {
            push_unique(
                seen,
                out,
                part_name,
                Effect::Machined,
                prov(source, expr.span, "tolerance specification"),
            );
        }
        ExprKind::Number {
            unit: Some(unit), ..
        } => {
            let uname = unit.name.as_str();
            if matches!(uname, "rpm" | "rad/s") {
                push_unique(
                    seen,
                    out,
                    part_name,
                    Effect::Rotating,
                    prov(source, expr.span, format!("angular speed unit `{uname}`")),
                );
            } else if matches!(uname, "K" | "degC" | "°C") {
                push_unique(
                    seen,
                    out,
                    part_name,
                    Effect::Thermal,
                    prov(source, expr.span, format!("temperature unit `{uname}`")),
                );
            }
        }
        ExprKind::List(items) | ExprKind::Call { args: items, .. } => {
            for item in items {
                inspect_expr_ast(source, part_name, parent_key, item, seen, out);
            }
        }
        ExprKind::Negate(inner)
        | ExprKind::Not(inner)
        | ExprKind::Convert { value: inner, .. }
        | ExprKind::HolePick { domain: inner } => {
            inspect_expr_ast(source, part_name, parent_key, inner, seen, out);
        }
        ExprKind::Binary(_, left, right)
        | ExprKind::Coalesce(left, right)
        | ExprKind::In {
            value: left,
            target: right,
        }
        | ExprKind::With {
            scope: left,
            body: right,
        } => {
            inspect_expr_ast(source, part_name, parent_key, left, seen, out);
            inspect_expr_ast(source, part_name, parent_key, right, seen, out);
        }
        ExprKind::Comp { body, clauses } => {
            inspect_expr_ast(source, part_name, parent_key, body, seen, out);
            for clause in clauses {
                inspect_expr_ast(source, part_name, parent_key, &clause.iter, seen, out);
                for guard in &clause.guards {
                    inspect_expr_ast(source, part_name, parent_key, guard, seen, out);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                inspect_expr_ast(source, part_name, parent_key, s, seen, out);
            }
            if let Some(e) = end {
                inspect_expr_ast(source, part_name, parent_key, e, seen, out);
            }
        }
        ExprKind::Match { value, arms } => {
            inspect_expr_ast(source, part_name, parent_key, value, seen, out);
            for arm in arms {
                inspect_expr_ast(source, part_name, parent_key, &arm.body, seen, out);
            }
        }
        ExprKind::Approx {
            left, right, tol, ..
        } => {
            inspect_expr_ast(source, part_name, parent_key, left, seen, out);
            inspect_expr_ast(source, part_name, parent_key, right, seen, out);
            inspect_expr_ast(source, part_name, parent_key, tol, seen, out);
        }
        ExprKind::Where { body, bindings } => {
            inspect_expr_ast(source, part_name, parent_key, body, seen, out);
            for binding in bindings {
                inspect_field_ast(source, part_name, parent_key, binding, seen, out);
            }
        }
        ExprKind::Number { unit: None, .. }
        | ExprKind::Text(_)
        | ExprKind::Flag(_)
        | ExprKind::None
        | ExprKind::Path(_)
        | ExprKind::Anchor(_)
        | ExprKind::Hole => {}
    }
}

fn inspect_member_ast(
    source: &Source,
    part_name: &str,
    member: &Member,
    seen: &mut BTreeSet<(String, Effect)>,
    out: &mut Vec<EffectTag>,
) {
    match member {
        Member::In(input) => {
            let key = input.name.text.to_ascii_lowercase();
            if matches_any(&key, THERMAL_TOKENS) {
                push_unique(
                    seen,
                    out,
                    part_name,
                    Effect::Thermal,
                    prov(
                        source,
                        input.name.span,
                        format!("thermal input `{}`", input.name.text),
                    ),
                );
            }
            if let Some(value) = &input.value {
                inspect_expr_ast(source, part_name, Some(&key), value, seen, out);
            }
        }
        Member::Let(field) | Member::Seal(field) | Member::Set(field) => {
            inspect_field_ast(source, part_name, None, field, seen, out);
        }
        Member::When { cond, members, .. } => {
            inspect_expr_ast(source, part_name, None, cond, seen, out);
            for inner in members {
                inspect_member_ast(source, part_name, inner, seen, out);
            }
        }
        Member::Join(_) | Member::Check { .. } => {}
    }
}

fn inspect_part_ast(
    source: &Source,
    part: &Part,
    seen: &mut BTreeSet<(String, Effect)>,
    out: &mut Vec<EffectTag>,
) {
    let part_name = part.name.text.as_str();
    for member in &part.members {
        inspect_member_ast(source, part_name, member, seen, out);
    }
    for field in &part.defaults {
        inspect_field_ast(source, part_name, None, field, seen, out);
    }
}

#[must_use]
pub fn infer_effects_file(source: &Source, file: &File) -> Vec<EffectTag> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for part in &file.parts {
        inspect_part_ast(source, part, &mut seen, &mut out);
    }
    out
}

#[must_use]
pub fn infer_effects_library(library: &Library) -> Vec<EffectTag> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for loaded in &library.files {
        for part in &loaded.file.parts {
            inspect_part_ast(&loaded.source, part, &mut seen, &mut out);
        }
    }
    out
}

fn inspect_value(
    file: &str,
    part_path: &str,
    key: &str,
    value: &Value,
    line: usize,
    seen: &mut BTreeSet<(String, Effect)>,
    out: &mut Vec<EffectTag>,
) {
    let make_prov = |reason: String| Provenance {
        file: file.to_owned(),
        line,
        span_start: 0,
        span_end: 0,
        reason,
    };
    let lower_key = key.to_ascii_lowercase();
    match value {
        Value::Text(text) => {
            let lower = text.to_ascii_lowercase();
            if lower_key == "material"
                && let Some((eff, why)) = classify_material(&lower)
            {
                push_unique(
                    seen,
                    out,
                    part_path,
                    eff,
                    make_prov(format!("{why} `{text}`")),
                );
            }
            if matches!(lower_key.as_str(), "medium" | "fluid" | "lubricant")
                && matches_any(&lower, LUBE_TOKENS)
            {
                push_unique(
                    seen,
                    out,
                    part_path,
                    Effect::Lubricated,
                    make_prov(format!("{key} = `{text}`")),
                );
            }
        }
        Value::Record(fields) => {
            for (k, v) in fields {
                inspect_value(file, part_path, k, v, line, seen, out);
            }
        }
        Value::Number(qty) => {
            if let Some(unit) = qty.unit.as_deref() {
                if matches!(unit, "rpm" | "rad/s") {
                    push_unique(
                        seen,
                        out,
                        part_path,
                        Effect::Rotating,
                        make_prov(format!("angular speed `{key}` ({unit})")),
                    );
                } else if matches!(unit, "K" | "degC" | "°C") {
                    push_unique(
                        seen,
                        out,
                        part_path,
                        Effect::Thermal,
                        make_prov(format!("temperature `{key}` ({unit})")),
                    );
                }
            }
        }
        Value::List(items) => {
            for item in items {
                inspect_value(file, part_path, key, item, line, seen, out);
            }
        }
        Value::Flag(_) | Value::Thing { .. } => {}
    }
}

fn inspect_node(
    default_file: &str,
    node: &Node,
    seen: &mut BTreeSet<(String, Effect)>,
    out: &mut Vec<EffectTag>,
) {
    let lower_of = node.of.to_ascii_lowercase();
    if let Some((eff, why)) = classify_part_name(&lower_of) {
        let line = node.facts.first().map_or(1, |f| f.line);
        let file = node.facts.first().map_or(default_file, |f| f.file.as_str());
        push_unique(
            seen,
            out,
            &node.path,
            eff,
            Provenance {
                file: file.to_owned(),
                line,
                span_start: 0,
                span_end: 0,
                reason: format!("{why} `{}`", node.of),
            },
        );
    }
    for fact in &node.facts {
        let key = fact.name.to_ascii_lowercase();
        if key == "draft" {
            push_unique(
                seen,
                out,
                &node.path,
                Effect::Cast,
                Provenance {
                    file: fact.file.clone(),
                    line: fact.line,
                    span_start: 0,
                    span_end: 0,
                    reason: "draft angle field".to_owned(),
                },
            );
        }
        if matches_any(&key, THERMAL_TOKENS) {
            push_unique(
                seen,
                out,
                &node.path,
                Effect::Thermal,
                Provenance {
                    file: fact.file.clone(),
                    line: fact.line,
                    span_start: 0,
                    span_end: 0,
                    reason: format!("thermal field `{}`", fact.name),
                },
            );
        }
        inspect_value(
            &fact.file,
            &node.path,
            &fact.name,
            &fact.value,
            fact.line,
            seen,
            out,
        );
    }
    for child in &node.nodes {
        inspect_node(default_file, child, seen, out);
    }
}

#[must_use]
pub fn infer_effects(design: &Design) -> Vec<EffectTag> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    inspect_node(&design.file, &design.root, &mut seen, &mut out);
    out
}
