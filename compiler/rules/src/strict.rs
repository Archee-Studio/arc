use std::collections::BTreeSet;

use arc_design::{Design, KINDS, Node, evaluate};
use arc_syntax::{Expr, ExprKind, Op, Pattern, RecordItem, Report, Rule, Source, nearest};

use crate::{CompiledRules, DRAWN, Judgement};

pub const MUST_MATCH_PREFIX: &str = "must match:";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchMode {
    Declared,
    All,
}

const BUILTIN_FIELDS: [&str; 9] = [
    "name",
    "path",
    "of",
    "role",
    "has_role",
    "touches",
    "joined_to",
    "copies",
    "assumed",
];

#[must_use]
pub fn is_must_match(rule: &Rule) -> bool {
    rule.say
        .as_deref()
        .is_some_and(|say| say.trim_start().starts_with(MUST_MATCH_PREFIX))
}

fn known_kinds<'a>(design: &'a Design) -> BTreeSet<&'a str> {
    let mut set: BTreeSet<&'a str> = KINDS.iter().map(|known| known.name).collect();
    set.extend(["part", "solid"]);
    set.extend(DRAWN);
    for node in design.root.walk() {
        set.insert(node.of.as_str());
    }
    set
}

fn present_kinds(design: &Design) -> Vec<&str> {
    let mut set: BTreeSet<&str> = BTreeSet::new();
    for node in design.root.walk() {
        set.insert(node.of.as_str());
    }
    set.into_iter().collect()
}

fn node_matches_kind(node: &Node, kind: &str) -> bool {
    match kind {
        "part" => !node.solid,
        "solid" => node.solid,
        _ => node.of == kind,
    }
}

fn collect_item_refs<'a>(
    item: &'a RecordItem,
    out: &mut Vec<(&'a str, &'a str, arc_syntax::Span)>,
) {
    match item {
        RecordItem::Spread(expr) => collect_field_refs(expr, out),
        RecordItem::Field(field) => collect_field_refs(&field.value, out),
    }
}

fn collect_pattern_refs<'a>(
    pattern: &'a Pattern,
    out: &mut Vec<(&'a str, &'a str, arc_syntax::Span)>,
) {
    match pattern {
        Pattern::Wild => {}
        Pattern::Value(expr) => collect_field_refs(expr, out),
        Pattern::Range { start, end, .. } => {
            if let Some(start) = start {
                collect_field_refs(start, out);
            }
            if let Some(end) = end {
                collect_field_refs(end, out);
            }
        }
    }
}

fn collect_field_refs<'a>(expr: &'a Expr, out: &mut Vec<(&'a str, &'a str, arc_syntax::Span)>) {
    match &expr.kind {
        ExprKind::Path(path) if path.names.len() >= 2 => {
            if let (Some(head), Some(field)) = (path.names.first(), path.names.get(1)) {
                out.push((head.text.as_str(), field.text.as_str(), field.span));
            }
        }
        ExprKind::List(items) => {
            for item in items {
                collect_field_refs(item, out);
            }
        }
        ExprKind::Record { fields, .. } => {
            for field in fields {
                collect_field_refs(&field.value, out);
            }
        }
        ExprKind::Spread { items, .. } => {
            for item in items {
                collect_item_refs(item, out);
            }
        }
        ExprKind::Call { args, .. } => {
            for arg in args {
                collect_field_refs(arg, out);
            }
        }
        ExprKind::Negate(inner) | ExprKind::Not(inner) => collect_field_refs(inner, out),
        ExprKind::Binary(_, left, right) => {
            collect_field_refs(left, out);
            collect_field_refs(right, out);
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => {
            collect_field_refs(nominal, out);
            collect_field_refs(upper, out);
            if !symmetric {
                collect_field_refs(lower, out);
            }
        }
        ExprKind::Convert { value, .. } => collect_field_refs(value, out),
        ExprKind::Comp { body, clauses } => {
            collect_field_refs(body, out);
            for clause in clauses {
                collect_field_refs(&clause.iter, out);
                for guard in &clause.guards {
                    collect_field_refs(guard, out);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(start) = start {
                collect_field_refs(start, out);
            }
            if let Some(end) = end {
                collect_field_refs(end, out);
            }
        }
        ExprKind::In { value, target } => {
            collect_field_refs(value, out);
            collect_field_refs(target, out);
        }
        ExprKind::Match { value, arms } => {
            collect_field_refs(value, out);
            for arm in arms {
                for pattern in &arm.patterns {
                    collect_pattern_refs(pattern, out);
                }
                collect_field_refs(&arm.body, out);
            }
        }
        ExprKind::Coalesce(left, right) => {
            collect_field_refs(left, out);
            collect_field_refs(right, out);
        }
        ExprKind::HolePick { domain } => collect_field_refs(domain, out),
        ExprKind::Approx {
            left, right, tol, ..
        } => {
            collect_field_refs(left, out);
            collect_field_refs(right, out);
            collect_field_refs(tol, out);
        }
        ExprKind::With { scope, body } => {
            collect_field_refs(scope, out);
            collect_field_refs(body, out);
        }
        ExprKind::Anchor(path) => {
            if let (Some(head), Some(field)) = (path.names.first(), path.names.get(1)) {
                out.push((head.text.as_str(), field.text.as_str(), field.span));
            }
        }
        ExprKind::Where { body, bindings } => {
            collect_field_refs(body, out);
            for field in bindings {
                collect_field_refs(&field.value, out);
            }
        }
        ExprKind::Number { .. }
        | ExprKind::Text(_)
        | ExprKind::Flag(_)
        | ExprKind::None
        | ExprKind::Path(_)
        | ExprKind::Hole => {}
    }
}

fn available_fields<'a>(nodes: &[&'a Node], kind: &str) -> BTreeSet<&'a str> {
    let mut fields: BTreeSet<&'a str> = BUILTIN_FIELDS.into_iter().collect();
    if let Some(known) = KINDS.iter().find(|known| known.name == kind) {
        for slot in known.slots {
            fields.insert(slot.name);
        }
    }
    for node in nodes {
        for fact in &node.facts {
            fields.insert(fact.name.as_str());
        }
        for child in &node.nodes {
            fields.insert(child.name.as_str());
        }
    }
    fields
}

fn sample_list(items: &[&str], limit: usize) -> String {
    let mut shown: Vec<&str> = items.iter().copied().take(limit).collect();
    if items.len() > limit {
        shown.push("...");
    }
    shown.join(", ")
}

#[must_use]
pub fn diagnose_idle(rule: &Rule, design: &Design, source: &Source) -> Report {
    let known = known_kinds(design);
    let nodes: Vec<&Node> = design.root.walk().collect();
    for (_, kind) in &rule.binds {
        if !known.contains(kind.text.as_str()) {
            let fix = nearest(&kind.text, known.iter().copied()).map_or_else(
                || {
                    let present = present_kinds(design);
                    if present.is_empty() {
                        "check the bound kind name in `for ... in KIND`".to_owned()
                    } else {
                        format!(
                            "no `{}` exists; kinds in this design: {}",
                            kind.text,
                            sample_list(&present, 6)
                        )
                    }
                },
                |near| format!("did you mean `{near}`?"),
            );
            return Report::new(
                source,
                kind.span,
                format!(
                    "rule `{}` must match at least one item, but nothing is called `{}`",
                    rule.name.text, kind.text
                ),
                fix,
            );
        }
    }
    for (_, kind) in &rule.binds {
        let matched = nodes.iter().any(|node| node_matches_kind(node, &kind.text));
        if !matched {
            let present = present_kinds(design);
            let near = nearest(&kind.text, present.iter().copied());
            let fix = match near {
                Some(near) if near != kind.text => format!(
                    "did you mean `{near}`? (kinds present: {})",
                    sample_list(&present, 6)
                ),
                _ if !present.is_empty() => format!(
                    "no `{}` in this design; kinds present: {}",
                    kind.text,
                    sample_list(&present, 6)
                ),
                _ => "add a matching part or adjust the rule selector".to_owned(),
            };
            return Report::new(
                source,
                kind.span,
                format!(
                    "rule `{}` must match at least one `{}`, but matched 0",
                    rule.name.text, kind.text
                ),
                fix,
            );
        }
    }
    for filter in &rule.filters {
        let mut refs = Vec::new();
        collect_field_refs(filter, &mut refs);
        for (var, field, span) in refs {
            let Some((_, kind)) = rule.binds.iter().find(|(name, _)| name.text == var) else {
                continue;
            };
            let candidates: Vec<&Node> = nodes
                .iter()
                .copied()
                .filter(|node| node_matches_kind(node, &kind.text))
                .collect();
            let fields = available_fields(&candidates, &kind.text);
            if !fields.contains(field) {
                let fix = nearest(field, fields.iter().copied()).map_or_else(
                    || {
                        format!(
                            "`{}` has no field `{field}`; check the `where` clause",
                            kind.text
                        )
                    },
                    |near| format!("did you mean `{var}.{near}`?"),
                );
                return Report::new(
                    source,
                    span,
                    format!(
                        "rule `{}` matched 0 items; `{}` has no field `{field}`",
                        rule.name.text, kind.text
                    ),
                    fix,
                );
            }
        }
    }
    let kinds: Vec<String> = rule
        .binds
        .iter()
        .map(|(_, k)| format!("`{}`", k.text))
        .collect();
    let fix = if rule.filters.is_empty() {
        "check that matching parts exist in the design".to_owned()
    } else {
        "all matching items were filtered out by `where`; check the `where` condition".to_owned()
    };
    Report::new(
        source,
        rule.name.span,
        format!(
            "rule `{}` must match at least one {}, but matched 0",
            rule.name.text,
            kinds.join(" with ")
        ),
        fix,
    )
}

#[must_use]
pub fn enforce_must_match(
    compiled: &CompiledRules,
    design: &Design,
    judgement: &Judgement,
    mode: MatchMode,
) -> Vec<Report> {
    let mut reports = Vec::new();
    for idle in &judgement.idle {
        let Some(rule) = compiled
            .file()
            .rules
            .iter()
            .find(|rule| rule.name.text == idle.rule)
        else {
            continue;
        };
        if mode == MatchMode::All || is_must_match(rule) {
            reports.push(diagnose_idle(rule, design, compiled.source()));
        }
    }
    reports
}

fn item_has_path(item: &RecordItem) -> bool {
    match item {
        RecordItem::Spread(expr) => has_path(expr),
        RecordItem::Field(field) => has_path(&field.value),
    }
}

fn pattern_has_path(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Wild => false,
        Pattern::Value(expr) => has_path(expr),
        Pattern::Range { start, end, .. } => {
            start.as_ref().is_some_and(has_path) || end.as_ref().is_some_and(has_path)
        }
    }
}

fn has_path(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Path(_) | ExprKind::Anchor(_) | ExprKind::Hole => true,
        ExprKind::List(items) => items.iter().any(has_path),
        ExprKind::Record { fields, .. } => fields.iter().any(|field| has_path(&field.value)),
        ExprKind::Spread { items, .. } => items.iter().any(item_has_path),
        ExprKind::Call { args, .. } => args.iter().any(has_path),
        ExprKind::Negate(inner) | ExprKind::Not(inner) => has_path(inner),
        ExprKind::Binary(_, left, right) => has_path(left) || has_path(right),
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            symmetric,
        } => has_path(nominal) || has_path(upper) || (!symmetric && has_path(lower)),
        ExprKind::Convert { value, .. } => has_path(value),
        ExprKind::Comp { body, clauses } => {
            has_path(body)
                || clauses
                    .iter()
                    .any(|clause| has_path(&clause.iter) || clause.guards.iter().any(has_path))
        }
        ExprKind::Range { start, end, .. } => {
            start.as_deref().is_some_and(has_path) || end.as_deref().is_some_and(has_path)
        }
        ExprKind::In { value, target } => has_path(value) || has_path(target),
        ExprKind::Match { value, arms } => {
            has_path(value)
                || arms
                    .iter()
                    .any(|arm| arm.patterns.iter().any(pattern_has_path) || has_path(&arm.body))
        }
        ExprKind::Coalesce(left, right) => has_path(left) || has_path(right),
        ExprKind::HolePick { domain } => has_path(domain),
        ExprKind::Approx {
            left, right, tol, ..
        } => has_path(left) || has_path(right) || has_path(tol),
        ExprKind::With { scope, body } => has_path(scope) || has_path(body),
        ExprKind::Where { body, bindings } => {
            has_path(body) || bindings.iter().any(|field| has_path(&field.value))
        }
        ExprKind::Number { .. } | ExprKind::Text(_) | ExprKind::Flag(_) | ExprKind::None => false,
    }
}

fn same_path(left: &Expr, right: &Expr) -> Option<String> {
    match (&left.kind, &right.kind) {
        (ExprKind::Path(a), ExprKind::Path(b)) => {
            let ta = a.text();
            (ta == b.text()).then_some(ta)
        }
        _ => None,
    }
}

#[must_use]
pub fn dead_rule_checks(compiled: &CompiledRules) -> Vec<Report> {
    let source = compiled.source();
    let mut out = Vec::new();
    let none = |_: &str| None;
    for rule in &compiled.file().rules {
        for check in &rule.checks {
            if matches!(check.kind, ExprKind::Flag(true)) {
                out.push(Report::new(
                    source,
                    check.span,
                    format!("dead check in rule `{}` is always true", rule.name.text),
                    "compare a bound part field against a limit instead of `true`",
                ));
                continue;
            }
            if let ExprKind::Binary(op, left, right) = &check.kind {
                if matches!(op, Op::Equal | Op::AtLeast | Op::AtMost)
                    && let Some(path) = same_path(left, right)
                {
                    out.push(Report::new(
                        source,
                        check.span,
                        format!(
                            "tautological check in rule `{}` compares `{path}` with itself",
                            rule.name.text
                        ),
                        "compare two distinct fields or a field against a limit",
                    ));
                    continue;
                }
                if !has_path(left)
                    && !has_path(right)
                    && evaluate(check, source, &none).ok().and_then(|v| v.flag()) == Some(true)
                {
                    out.push(Report::new(
                        source,
                        check.span,
                        format!(
                            "tautological check in rule `{}` compares constant expressions",
                            rule.name.text
                        ),
                        "reference a bound variable field so the rule verifies the design",
                    ));
                }
            }
        }
    }
    out
}
