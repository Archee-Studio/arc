#[path = "names/library.rs"]
mod library;

use std::collections::{BTreeSet, HashMap, HashSet};

use arc_syntax::{Expr, ExprKind, File, MatchArm, Member, Part, Pattern, RecordItem, Source};

use self::library::in_std;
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

pub(super) fn check_file_with_consts(
    source: &Source,
    file: &File,
    known_parts: &[String],
    known_consts: &[String],
    out: &mut Vec<LintFinding>,
) {
    let mut visible: HashSet<&str> = HashSet::new();
    for p in known_parts {
        visible.insert(p.as_str());
    }
    for p in &file.parts {
        visible.insert(p.name.text.as_str());
    }
    let mut parts_by_name: HashMap<&str, &Part> = HashMap::new();
    for p in &file.parts {
        parts_by_name.entry(p.name.text.as_str()).or_insert(p);
    }
    let mut base_scope: BTreeSet<&str> = BTreeSet::new();
    for name in BUILTIN_NAMES {
        base_scope.insert(name);
    }
    for c in known_consts {
        base_scope.insert(c.as_str());
    }
    for c in &file.consts {
        base_scope.insert(c.field.name.text.as_str());
    }
    for part in &file.parts {
        check_part(source, part, &mut base_scope, &visible, out);
    }
    for test in &file.tests {
        let mut added = Vec::new();
        if let Some(target) = &test.part
            && let Some(part) = parts_by_name.get(target.text.as_str()).copied()
        {
            let mut flat = Vec::new();
            collect_members_flat(&part.members, &mut flat);
            for member in flat {
                if let Some(name) = member.name() {
                    add_scoped(&mut base_scope, &mut added, name.text.as_str());
                }
            }
            for field in &part.defaults {
                add_scoped(&mut base_scope, &mut added, field.name.text.as_str());
            }
        }
        for (expr, _) in &test.checks {
            walk_expr(
                source,
                &test.name.text,
                expr,
                &mut base_scope,
                &visible,
                ResolveMode::Expr,
                out,
            );
        }
        pop_scoped(&mut base_scope, added);
    }
    for refinement in &file.types {
        if let Some(pred) = &refinement.pred {
            let mut added = Vec::new();
            add_scoped(&mut base_scope, &mut added, "self");
            walk_expr(
                source,
                &refinement.name.text,
                pred,
                &mut base_scope,
                &visible,
                ResolveMode::Expr,
                out,
            );
            pop_scoped(&mut base_scope, added);
        }
    }
}

fn add_scoped<'a>(scope: &mut BTreeSet<&'a str>, added: &mut Vec<&'a str>, name: &'a str) {
    if scope.insert(name) {
        added.push(name);
    }
}

fn pop_scoped<'a>(scope: &mut BTreeSet<&'a str>, added: Vec<&'a str>) {
    for name in added {
        scope.remove(name);
    }
}

fn check_part<'a>(
    source: &Source,
    part: &'a Part,
    scope: &mut BTreeSet<&'a str>,
    visible: &HashSet<&str>,
    out: &mut Vec<LintFinding>,
) {
    let mut flat = Vec::new();
    collect_members_flat(&part.members, &mut flat);
    let mut added = Vec::new();
    for member in &flat {
        if let Some(name) = member.name() {
            add_scoped(scope, &mut added, name.text.as_str());
        }
    }
    for field in &part.defaults {
        add_scoped(scope, &mut added, field.name.text.as_str());
    }
    let at = part.name.text.as_str();
    for member in &part.members {
        check_member(source, at, member, scope, visible, out);
    }
    for field in &part.defaults {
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
    for (_, path) in &part.exports {
        check_path(source, at, path, scope, visible, ResolveMode::Expr, out);
    }
    for test in &part.tests {
        for (expr, _) in &test.checks {
            walk_expr(source, at, expr, scope, visible, ResolveMode::Expr, out);
        }
    }
    pop_scoped(scope, added);
}

fn check_member<'a>(
    source: &Source,
    at: &str,
    member: &'a Member,
    scope: &mut BTreeSet<&'a str>,
    visible: &HashSet<&str>,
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

fn emit_undefined(
    source: &Source,
    at: &str,
    ident: &arc_syntax::Name,
    scope: &BTreeSet<&str>,
    out: &mut Vec<LintFinding>,
) {
    let name = ident.text.as_str();
    let fix = arc_syntax::nearest(name, scope.iter().copied()).map_or_else(
        || "define it in this part with `in` or `let`, or check spelling".to_owned(),
        |near| format!("did you mean `{near}`?"),
    );
    out.push(LintFinding {
        code: LintCode::UndefinedName,
        severity: Severity::Warning,
        file: source.name.clone(),
        line: line_at(&source.text, ident.span.start),
        at: at.to_owned(),
        message: format!("undefined identifier `{name}` in `{at}`"),
        fix,
    });
}

fn check_path(
    source: &Source,
    at: &str,
    path: &arc_syntax::Path,
    scope: &BTreeSet<&str>,
    visible: &HashSet<&str>,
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
    let qualified = path.names.get(1);
    let qualified = qualified.map(|second| format!("{name}.{}", second.text));
    if qualified.is_some_and(|own| scope.contains(own.as_str()) || visible.contains(own.as_str())) {
        return;
    }
    if path.names.len() == 1
        && mode == ResolveMode::PartRhs
        && (visible.contains(name) || kind(name).is_some() || in_std(name))
    {
        return;
    }
    if visible.contains(name) || in_std(name) {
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
    emit_undefined(source, at, first, scope, out);
}

fn walk_expr<'a>(
    source: &Source,
    at: &str,
    expr: &'a Expr,
    scope: &mut BTreeSet<&'a str>,
    visible: &HashSet<&str>,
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
        ExprKind::Record { of, fields } => {
            if let Some(ident) = of
                && !scope.contains(ident.text.as_str())
                && !visible.contains(ident.text.as_str())
                && kind(ident.text.as_str()).is_none()
                && !in_std(ident.text.as_str())
            {
                emit_undefined(source, at, ident, scope, out);
            }
            for field in fields {
                walk_expr(source, at, &field.value, scope, visible, nested, out);
            }
        }
        ExprKind::Spread { of, items } => {
            if let Some(ident) = of
                && !scope.contains(ident.text.as_str())
                && !visible.contains(ident.text.as_str())
                && kind(ident.text.as_str()).is_none()
                && !in_std(ident.text.as_str())
            {
                emit_undefined(source, at, ident, scope, out);
            }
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
            let mut added = Vec::new();
            for clause in clauses {
                walk_expr(source, at, &clause.iter, scope, visible, nested, out);
                add_scoped(scope, &mut added, clause.name.text.as_str());
                for guard in &clause.guards {
                    walk_expr(source, at, guard, scope, visible, nested, out);
                }
            }
            walk_expr(source, at, body, scope, visible, nested, out);
            pop_scoped(scope, added);
        }
        ExprKind::Where { body, bindings } => {
            let mut added = Vec::new();
            for binding in bindings {
                walk_expr(source, at, &binding.value, scope, visible, nested, out);
                add_scoped(scope, &mut added, binding.name.text.as_str());
            }
            walk_expr(source, at, body, scope, visible, nested, out);
            pop_scoped(scope, added);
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

fn walk_pattern<'a>(
    source: &Source,
    at: &str,
    pattern: &'a Pattern,
    scope: &mut BTreeSet<&'a str>,
    visible: &HashSet<&str>,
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
