use std::collections::BTreeSet;

use arc_syntax::{Expr, ExprKind, File, MatchArm, Member, Part, Pattern, RecordItem, Source};

use super::{LintCode, LintFinding, Severity, collect_members_flat, line_at};
use crate::kind::kind;

const SIDES: [&str; 6] = ["front", "back", "left", "right", "top", "bottom"];
const FACING: [&str; 2] = ["in", "out"];
const KNURL: [&str; 2] = ["diamond", "straight"];
const ALONG: [&str; 3] = ["x", "y", "z"];
const BUILTIN_NAMES: [&str; 1] = ["pi"];

fn closed_sets() -> [(&'static str, &'static [&'static str]); 4] {
    [
        ("side", &SIDES),
        ("facing", &FACING),
        ("knurl", &KNURL),
        ("along", &ALONG),
    ]
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResolveMode {
    Expr,
    PartRhs,
    InWith,
}

impl ResolveMode {
    const fn in_with(self) -> Self {
        Self::InWith
    }

    const fn nested(self) -> Self {
        match self {
            Self::InWith => Self::InWith,
            Self::Expr | Self::PartRhs => Self::Expr,
        }
    }
}

pub fn check_file(
    source: &Source,
    file: &File,
    known_parts: &[String],
    out: &mut Vec<LintFinding>,
) {
    let mut visible: BTreeSet<&str> = BTreeSet::new();
    for p in known_parts {
        visible.insert(p.as_str());
    }
    for p in &file.parts {
        visible.insert(p.name.text.as_str());
    }
    for c in &file.consts {
        visible.insert(c.field.name.text.as_str());
    }
    for part in &file.parts {
        check_part(source, part, &visible, out);
    }
    for test in &file.tests {
        let mut scope = BTreeSet::new();
        for name in BUILTIN_NAMES {
            scope.insert(name);
        }
        if let Some(target) = &test.part
            && let Some(part) = file.parts.iter().find(|p| p.name.text == target.text)
        {
            let mut flat = Vec::new();
            collect_members_flat(&part.members, &mut flat);
            for member in flat {
                if let Some(name) = member.name() {
                    scope.insert(name.text.as_str());
                }
            }
            for field in &part.defaults {
                scope.insert(field.name.text.as_str());
            }
        }
        for (expr, _) in &test.checks {
            walk_expr(
                source,
                &test.name.text,
                expr,
                &scope,
                &visible,
                ResolveMode::Expr,
                out,
            );
        }
    }
    for refinement in &file.types {
        if let Some(pred) = &refinement.pred {
            let mut scope = BTreeSet::new();
            scope.insert("self");
            for name in BUILTIN_NAMES {
                scope.insert(name);
            }
            walk_expr(
                source,
                &refinement.name.text,
                pred,
                &scope,
                &visible,
                ResolveMode::Expr,
                out,
            );
        }
    }
}

fn check_part(source: &Source, part: &Part, visible: &BTreeSet<&str>, out: &mut Vec<LintFinding>) {
    let mut flat = Vec::new();
    collect_members_flat(&part.members, &mut flat);
    let mut scope: BTreeSet<&str> = BTreeSet::new();
    for name in BUILTIN_NAMES {
        scope.insert(name);
    }
    for member in &flat {
        if let Some(name) = member.name() {
            scope.insert(name.text.as_str());
        }
    }
    for field in &part.defaults {
        scope.insert(field.name.text.as_str());
    }
    let at = part.name.text.as_str();
    for member in &part.members {
        check_member(source, at, member, &scope, visible, out);
    }
    for field in &part.defaults {
        walk_expr(
            source,
            at,
            &field.value,
            &scope,
            visible,
            ResolveMode::PartRhs,
            out,
        );
    }
    for (_, path) in &part.exports {
        check_path(source, at, path, &scope, visible, ResolveMode::Expr, out);
    }
    for test in &part.tests {
        for (expr, _) in &test.checks {
            walk_expr(source, at, expr, &scope, visible, ResolveMode::Expr, out);
        }
    }
}

fn check_member(
    source: &Source,
    at: &str,
    member: &Member,
    scope: &BTreeSet<&str>,
    visible: &BTreeSet<&str>,
    out: &mut Vec<LintFinding>,
) {
    match member {
        Member::In(input) => {
            if let Some(value) = &input.value {
                walk_expr(source, at, value, scope, visible, ResolveMode::PartRhs, out);
            }
        }
        Member::Let(field) | Member::Seal(field) | Member::Set(field) => {
            walk_expr(
                source,
                at,
                &field.value,
                scope,
                visible,
                ResolveMode::PartRhs,
                out,
            );
        }
        Member::Join(join) => {
            for path in &join.chain {
                check_path(source, at, path, scope, visible, ResolveMode::Expr, out);
            }
            if let Some((_, host)) = &join.host {
                check_path(source, at, host, scope, visible, ResolveMode::Expr, out);
            }
            for path in &join.also {
                check_path(source, at, path, scope, visible, ResolveMode::Expr, out);
            }
            for field in &join.fields {
                walk_expr(
                    source,
                    at,
                    &field.value,
                    scope,
                    visible,
                    ResolveMode::Expr,
                    out,
                );
            }
            if let Some(cond) = &join.when {
                walk_expr(source, at, cond, scope, visible, ResolveMode::Expr, out);
            }
        }
        Member::Check { test, .. } => {
            walk_expr(source, at, test, scope, visible, ResolveMode::Expr, out);
        }
        Member::When { cond, members, .. } => {
            walk_expr(source, at, cond, scope, visible, ResolveMode::Expr, out);
            for inner in members {
                check_member(source, at, inner, scope, visible, out);
            }
        }
    }
}

fn check_path(
    source: &Source,
    at: &str,
    path: &arc_syntax::Path,
    scope: &BTreeSet<&str>,
    visible: &BTreeSet<&str>,
    mode: ResolveMode,
    out: &mut Vec<LintFinding>,
) {
    let Some(first) = path.names.first() else {
        return;
    };
    let name = first.text.as_str();
    if scope.contains(name) || mode == ResolveMode::InWith {
        return;
    }
    if path.names.len() == 1
        && mode == ResolveMode::PartRhs
        && (visible.contains(name) || kind(name).is_some())
    {
        return;
    }
    if visible.contains(name) {
        out.push(LintFinding {
            code: LintCode::UndefinedName,
            severity: Severity::Warning,
            file: source.name.clone(),
            line: line_at(&source.text, first.span.start),
            at: at.to_owned(),
            message: format!("undefined identifier `{name}` in `{at}` (it is a part name)"),
            fix: format!(
                "instantiate it first as `my_{name} = {name} {{ }}`, then reference `my_{name}`"
            ),
        });
        return;
    }
    let fix = arc_syntax::nearest(name, scope.iter().copied()).map_or_else(
        || "define it in this part with `in` or `let`, or check spelling".to_owned(),
        |near| format!("did you mean `{near}`?"),
    );
    out.push(LintFinding {
        code: LintCode::UndefinedName,
        severity: Severity::Warning,
        file: source.name.clone(),
        line: line_at(&source.text, first.span.start),
        at: at.to_owned(),
        message: format!("undefined identifier `{name}` in `{at}`"),
        fix,
    });
}

fn walk_expr(
    source: &Source,
    at: &str,
    expr: &Expr,
    scope: &BTreeSet<&str>,
    visible: &BTreeSet<&str>,
    mode: ResolveMode,
    out: &mut Vec<LintFinding>,
) {
    let nested = mode.nested();
    match &expr.kind {
        ExprKind::Path(path) => {
            check_path(source, at, path, scope, visible, mode, out);
        }
        ExprKind::Anchor(path) => {
            check_path(source, at, path, scope, visible, nested, out);
        }
        ExprKind::List(items) | ExprKind::Call { args: items, .. } => {
            for item in items {
                walk_expr(source, at, item, scope, visible, nested, out);
            }
        }
        ExprKind::Record { fields, .. } => {
            for field in fields {
                walk_expr(source, at, &field.value, scope, visible, nested, out);
            }
        }
        ExprKind::Spread { items, .. } => {
            for item in items {
                match item {
                    RecordItem::Spread(inner) => {
                        walk_expr(source, at, inner, scope, visible, nested, out);
                    }
                    RecordItem::Field(field) => {
                        walk_expr(source, at, &field.value, scope, visible, nested, out);
                    }
                }
            }
        }
        ExprKind::Negate(inner)
        | ExprKind::Not(inner)
        | ExprKind::Convert { value: inner, .. }
        | ExprKind::HolePick { domain: inner } => {
            walk_expr(source, at, inner, scope, visible, nested, out);
        }
        ExprKind::Binary(_, left, right)
        | ExprKind::Coalesce(left, right)
        | ExprKind::In {
            value: left,
            target: right,
        } => {
            walk_expr(source, at, left, scope, visible, nested, out);
            walk_expr(source, at, right, scope, visible, nested, out);
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => {
            walk_expr(source, at, nominal, scope, visible, nested, out);
            walk_expr(source, at, upper, scope, visible, nested, out);
            if !symmetric {
                walk_expr(source, at, lower, scope, visible, nested, out);
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                walk_expr(source, at, s, scope, visible, nested, out);
            }
            if let Some(e) = end {
                walk_expr(source, at, e, scope, visible, nested, out);
            }
        }
        ExprKind::Approx {
            left, right, tol, ..
        } => {
            walk_expr(source, at, left, scope, visible, nested, out);
            walk_expr(source, at, right, scope, visible, nested, out);
            walk_expr(source, at, tol, scope, visible, nested, out);
        }
        ExprKind::Comp { body, clauses } => {
            let mut local = scope.clone();
            for clause in clauses {
                walk_expr(source, at, &clause.iter, &local, visible, nested, out);
                local.insert(clause.name.text.as_str());
                for guard in &clause.guards {
                    walk_expr(source, at, guard, &local, visible, nested, out);
                }
            }
            walk_expr(source, at, body, &local, visible, nested, out);
        }
        ExprKind::Where { body, bindings } => {
            let mut local = scope.clone();
            for binding in bindings {
                walk_expr(source, at, &binding.value, &local, visible, nested, out);
                local.insert(binding.name.text.as_str());
            }
            walk_expr(source, at, body, &local, visible, nested, out);
        }
        ExprKind::With {
            scope: holder,
            body,
        } => {
            walk_expr(source, at, holder, scope, visible, nested, out);
            walk_expr(source, at, body, scope, visible, mode.in_with(), out);
        }
        ExprKind::Match { value, arms } => {
            walk_expr(source, at, value, scope, visible, nested, out);
            check_match_exhaustiveness(source, at, expr.span.start, arms, out);
            for arm in arms {
                for pattern in &arm.patterns {
                    walk_pattern(source, at, pattern, scope, visible, nested, out);
                }
                walk_expr(source, at, &arm.body, scope, visible, nested, out);
            }
        }
        ExprKind::Number { .. }
        | ExprKind::Text(_)
        | ExprKind::Flag(_)
        | ExprKind::None
        | ExprKind::Hole => {}
    }
}

fn walk_pattern(
    source: &Source,
    at: &str,
    pattern: &Pattern,
    scope: &BTreeSet<&str>,
    visible: &BTreeSet<&str>,
    mode: ResolveMode,
    out: &mut Vec<LintFinding>,
) {
    match pattern {
        Pattern::Wild => {}
        Pattern::Value(expr) => walk_expr(source, at, expr, scope, visible, mode, out),
        Pattern::Range { start, end, .. } => {
            if let Some(s) = start {
                walk_expr(source, at, s, scope, visible, mode, out);
            }
            if let Some(e) = end {
                walk_expr(source, at, e, scope, visible, mode, out);
            }
        }
    }
}

fn check_match_exhaustiveness(
    source: &Source,
    at: &str,
    offset: usize,
    arms: &[MatchArm],
    out: &mut Vec<LintFinding>,
) {
    let has_wild = arms
        .iter()
        .any(|arm| arm.patterns.iter().any(|p| matches!(p, Pattern::Wild)));
    if has_wild {
        return;
    }
    let mut saw_true = false;
    let mut saw_false = false;
    let mut texts: BTreeSet<&str> = BTreeSet::new();
    let mut all_bool = !arms.is_empty();
    let mut all_text = !arms.is_empty();
    for arm in arms {
        for pat in &arm.patterns {
            match pat {
                Pattern::Value(Expr {
                    kind: ExprKind::Flag(true),
                    ..
                }) => {
                    saw_true = true;
                    all_text = false;
                }
                Pattern::Value(Expr {
                    kind: ExprKind::Flag(false),
                    ..
                }) => {
                    saw_false = true;
                    all_text = false;
                }
                Pattern::Value(Expr {
                    kind: ExprKind::Text(t),
                    ..
                }) => {
                    texts.insert(t.as_str());
                    all_bool = false;
                }
                _ => {
                    all_bool = false;
                    all_text = false;
                }
            }
        }
    }
    if all_bool && saw_true && saw_false {
        return;
    }
    if all_text {
        for (_, variants) in closed_sets() {
            if variants.iter().all(|v| texts.contains(v)) {
                return;
            }
        }
        for (label, variants) in closed_sets() {
            if !texts.is_empty() && texts.iter().all(|t| variants.contains(t)) {
                let missing: Vec<&str> = variants
                    .iter()
                    .copied()
                    .filter(|v| !texts.contains(v))
                    .collect();
                out.push(LintFinding {
                    code: LintCode::NonExhaustiveMatch,
                    severity: Severity::Warning,
                    file: source.name.clone(),
                    line: line_at(&source.text, offset),
                    at: at.to_owned(),
                    message: format!(
                        "non-exhaustive `match` on {label}: missing {}",
                        missing
                            .iter()
                            .map(|m| format!("\"{m}\""))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    fix: "cover every variant or add a `_ => ...` wildcard arm".to_owned(),
                });
                return;
            }
        }
    }
    out.push(LintFinding {
        code: LintCode::NonExhaustiveMatch,
        severity: Severity::Warning,
        file: source.name.clone(),
        line: line_at(&source.text, offset),
        at: at.to_owned(),
        message: format!("non-exhaustive `match` in `{at}` has no `_` wildcard fallback"),
        fix: "add a `_ => ...` wildcard arm to handle unmatched values".to_owned(),
    });
}
