use arc_syntax::{Expr, ExprKind, Field, File, Member, RecordItem, Source};

use super::{LintCode, LintFinding, Severity, line_at};
use crate::kind::kind;

const VIEWS: [&str; 6] = ["front", "back", "left", "right", "top", "bottom"];
const FACING: [&str; 2] = ["in", "out"];
const KNURL_KINDS: [&str; 2] = ["diamond", "straight"];
const CAD_KINDS: [&str; 15] = [
    "cast",
    "machined",
    "welded",
    "sheet",
    "forged",
    "printed",
    "standard",
    "part",
    "turned",
    "worm wheel",
    "bevel",
    "toothed",
    "worm",
    "group",
    "assembly",
];
const CORNER_SHORTHANDS: [&str; 4] = ["all", "upright", "top", "bottom"];
const CORNER_COMBOS: [&str; 24] = [
    "front left",
    "left front",
    "front right",
    "right front",
    "back left",
    "left back",
    "back right",
    "right back",
    "top front",
    "front top",
    "top back",
    "back top",
    "top left",
    "left top",
    "top right",
    "right top",
    "bottom front",
    "front bottom",
    "bottom back",
    "back bottom",
    "bottom left",
    "left bottom",
    "bottom right",
    "right bottom",
];

fn validate_one(
    source: &Source,
    at: &str,
    field_name: &str,
    value: &str,
    offset: usize,
    allowed: &[&str],
    out: &mut Vec<LintFinding>,
) {
    if allowed.contains(&value) {
        return;
    }
    let fix = arc_syntax::nearest(value, allowed.iter().copied()).map_or_else(
        || format!("use one of {}", allowed.join(", ")),
        |near| format!("did you mean \"{near}\"?"),
    );
    out.push(LintFinding {
        code: LintCode::InvalidEnum,
        severity: Severity::Warning,
        file: source.name.clone(),
        line: line_at(&source.text, offset),
        at: at.to_owned(),
        message: format!("invalid `{field_name}` value \"{value}\" in `{at}`"),
        fix,
    });
}

fn validate_corner(
    source: &Source,
    at: &str,
    value: &str,
    offset: usize,
    out: &mut Vec<LintFinding>,
) {
    let normalized = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if CORNER_SHORTHANDS.contains(&normalized.as_str())
        || CORNER_COMBOS.contains(&normalized.as_str())
    {
        return;
    }
    let candidates = CORNER_SHORTHANDS.into_iter().chain(CORNER_COMBOS);
    let fix = arc_syntax::nearest(&normalized, candidates).map_or_else(
        || "use \"upright\", \"all\", \"top\", \"bottom\", or two perpendicular faces like \"front left\"".to_owned(),
        |near| format!("did you mean \"{near}\"?"),
    );
    out.push(LintFinding {
        code: LintCode::InvalidEnum,
        severity: Severity::Warning,
        file: source.name.clone(),
        line: line_at(&source.text, offset),
        at: at.to_owned(),
        message: format!("invalid `corners` value \"{value}\" in `{at}`"),
        fix,
    });
}

fn check_corners_expr(source: &Source, at: &str, expr: &Expr, out: &mut Vec<LintFinding>) {
    match &expr.kind {
        ExprKind::List(items) => {
            for item in items {
                if let ExprKind::Text(text) = &item.kind {
                    validate_corner(source, at, text, item.span.start, out);
                }
            }
        }
        ExprKind::Text(text) => validate_corner(source, at, text, expr.span.start, out),
        _ => {}
    }
}

fn check_cad_field(source: &Source, at: &str, field: &Field, out: &mut Vec<LintFinding>) {
    match field.name.text.as_str() {
        "kind" => {
            if let ExprKind::Text(text) = &field.value.kind {
                validate_one(
                    source,
                    at,
                    "cad.kind",
                    text,
                    field.value.span.start,
                    &CAD_KINDS,
                    out,
                );
            }
        }
        "knurl" => match &field.value.kind {
            ExprKind::Text(text) => {
                validate_one(
                    source,
                    at,
                    "cad.knurl",
                    text,
                    field.value.span.start,
                    &KNURL_KINDS,
                    out,
                );
            }
            ExprKind::Record { fields, .. } => {
                for sub in fields {
                    if sub.name.text == "kind"
                        && let ExprKind::Text(text) = &sub.value.kind
                    {
                        validate_one(
                            source,
                            at,
                            "cad.knurl.kind",
                            text,
                            sub.value.span.start,
                            &KNURL_KINDS,
                            out,
                        );
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }
}

fn check_cad_expr(source: &Source, at: &str, expr: &Expr, out: &mut Vec<LintFinding>) {
    match &expr.kind {
        ExprKind::Record { fields, .. } => {
            for field in fields {
                check_cad_field(source, at, field, out);
            }
        }
        ExprKind::Spread { items, .. } => {
            for item in items {
                if let RecordItem::Field(field) = item {
                    check_cad_field(source, at, field, out);
                }
            }
        }
        _ => {}
    }
}

fn check_solid_field(source: &Source, at: &str, field: &Field, out: &mut Vec<LintFinding>) {
    match field.name.text.as_str() {
        "view" => {
            if let ExprKind::Text(text) = &field.value.kind {
                validate_one(
                    source,
                    at,
                    "view",
                    text,
                    field.value.span.start,
                    &VIEWS,
                    out,
                );
            }
        }
        "corners" => check_corners_expr(source, at, &field.value, out),
        "facing" => {
            if let ExprKind::Text(text) = &field.value.kind {
                validate_one(
                    source,
                    at,
                    "facing",
                    text,
                    field.value.span.start,
                    &FACING,
                    out,
                );
            }
        }
        _ => {}
    }
}

fn check_expr(source: &Source, at: &str, expr: &Expr, out: &mut Vec<LintFinding>) {
    match &expr.kind {
        ExprKind::Record { of, fields } => {
            let is_solid = of.as_ref().is_some_and(|n| kind(&n.text).is_some());
            for field in fields {
                if is_solid {
                    check_solid_field(source, at, field, out);
                }
                if field.name.text == "cad" {
                    check_cad_expr(source, at, &field.value, out);
                }
                check_expr(source, at, &field.value, out);
            }
        }
        ExprKind::Spread { of, items } => {
            let is_solid = of.as_ref().is_some_and(|n| kind(&n.text).is_some());
            for item in items {
                match item {
                    RecordItem::Spread(e) => check_expr(source, at, e, out),
                    RecordItem::Field(field) => {
                        if is_solid {
                            check_solid_field(source, at, field, out);
                        }
                        if field.name.text == "cad" {
                            check_cad_expr(source, at, &field.value, out);
                        }
                        check_expr(source, at, &field.value, out);
                    }
                }
            }
        }
        ExprKind::List(items) | ExprKind::Call { args: items, .. } => {
            for item in items {
                check_expr(source, at, item, out);
            }
        }
        ExprKind::Negate(e)
        | ExprKind::Not(e)
        | ExprKind::Convert { value: e, .. }
        | ExprKind::HolePick { domain: e } => check_expr(source, at, e, out),
        ExprKind::Binary(_, a, b)
        | ExprKind::Coalesce(a, b)
        | ExprKind::In {
            value: a,
            target: b,
        }
        | ExprKind::With { scope: a, body: b } => {
            check_expr(source, at, a, out);
            check_expr(source, at, b, out);
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => {
            check_expr(source, at, nominal, out);
            check_expr(source, at, upper, out);
            if !symmetric {
                check_expr(source, at, lower, out);
            }
        }
        ExprKind::Comp { body, clauses } => {
            check_expr(source, at, body, out);
            for clause in clauses {
                check_expr(source, at, &clause.iter, out);
                for g in &clause.guards {
                    check_expr(source, at, g, out);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                check_expr(source, at, s, out);
            }
            if let Some(e) = end {
                check_expr(source, at, e, out);
            }
        }
        ExprKind::Match { value, arms } => {
            check_expr(source, at, value, out);
            for arm in arms {
                check_expr(source, at, &arm.body, out);
            }
        }
        ExprKind::Approx {
            left, right, tol, ..
        } => {
            check_expr(source, at, left, out);
            check_expr(source, at, right, out);
            check_expr(source, at, tol, out);
        }
        ExprKind::Where { body, bindings } => {
            check_expr(source, at, body, out);
            for b in bindings {
                check_expr(source, at, &b.value, out);
            }
        }
        ExprKind::Number { .. }
        | ExprKind::Text(_)
        | ExprKind::Flag(_)
        | ExprKind::None
        | ExprKind::Path(_)
        | ExprKind::Anchor(_)
        | ExprKind::Hole => {}
    }
}

fn check_member(source: &Source, at: &str, member: &Member, out: &mut Vec<LintFinding>) {
    match member {
        Member::In(input) => {
            if let Some(value) = &input.value {
                if input.name.text == "facing"
                    && let ExprKind::Text(text) = &value.kind
                {
                    validate_one(source, at, "facing", text, value.span.start, &FACING, out);
                }
                check_expr(source, at, value, out);
            }
        }
        Member::Let(field) | Member::Seal(field) | Member::Set(field) => {
            if field.name.text == "cad" {
                check_cad_expr(source, at, &field.value, out);
            }
            if field.name.text == "facing"
                && let ExprKind::Text(text) = &field.value.kind
            {
                validate_one(
                    source,
                    at,
                    "facing",
                    text,
                    field.value.span.start,
                    &FACING,
                    out,
                );
            }
            check_expr(source, at, &field.value, out);
        }
        Member::Join(join) => {
            for field in &join.fields {
                if field.name.text == "facing"
                    && let ExprKind::Text(text) = &field.value.kind
                {
                    validate_one(
                        source,
                        at,
                        "facing",
                        text,
                        field.value.span.start,
                        &FACING,
                        out,
                    );
                }
                check_expr(source, at, &field.value, out);
            }
        }
        Member::Check { test, .. } => check_expr(source, at, test, out),
        Member::When { cond, members, .. } => {
            check_expr(source, at, cond, out);
            for inner in members {
                check_member(source, at, inner, out);
            }
        }
    }
}

pub(super) fn check_file(source: &Source, file: &File, out: &mut Vec<LintFinding>) {
    for part in &file.parts {
        for member in &part.members {
            check_member(source, &part.name.text, member, out);
        }
    }
}
