use std::collections::HashMap;

use arc_design::share;
use arc_syntax::{Expr, ExprKind, Member, Part, Source, parse};

const ANY_THING: [&str; 9] = [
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

fn paths<'a>(expr: &'a Expr, out: &mut Vec<Vec<&'a str>>) {
    match &expr.kind {
        ExprKind::Path(path) => {
            out.push(path.names.iter().map(|name| name.text.as_str()).collect());
        }
        ExprKind::List(items) | ExprKind::Call { args: items, .. } => {
            items.iter().for_each(|item| paths(item, out));
        }
        ExprKind::Record { fields, .. } => {
            fields.iter().for_each(|field| paths(&field.value, out));
        }
        ExprKind::Negate(inner) | ExprKind::Not(inner) => paths(inner, out),
        ExprKind::Binary(_, left, right) => {
            paths(left, out);
            paths(right, out);
        }
        _ => {}
    }
}

fn missing(parts: &HashMap<String, Part>, of: &str, path: &[&str]) -> Option<String> {
    let part = parts.get(of)?;
    let (first, rest) = path.split_first()?;
    if ANY_THING.contains(first) {
        return None;
    }
    let member = part
        .members
        .iter()
        .find(|member| member.name().is_some_and(|name| name.text == *first));
    match member {
        None => Some(format!("`{of}` has no `{first}`")),
        Some(Member::Set(field)) => match &field.value.kind {
            ExprKind::Record { of: Some(of), .. } => missing(parts, &of.text, rest),
            _ => None,
        },
        Some(Member::Let(_)) => Some(format!("`{first}` stays inside `{of}`")),
        Some(_) => None,
    }
}

#[test]
fn a_rule_on_a_library_part_reads_fields_the_part_has() {
    let shared = share();
    let mut parts = HashMap::new();
    for (name, text) in &shared.parts {
        let (file, reports) = parse(&Source::new(*name, *text));
        assert!(reports.is_empty(), "{name}: {reports:?}");
        for part in file.parts {
            parts.insert(part.name.text.clone(), part);
        }
    }
    let mut judged = 0;
    let mut wrong = Vec::new();
    for (name, text) in &shared.rules {
        let (file, reports) = parse(&Source::new(*name, *text));
        assert!(reports.is_empty(), "{name}: {reports:?}");
        for rule in &file.rules {
            for (bound, of) in &rule.binds {
                if !parts.contains_key(&of.text) {
                    continue;
                }
                judged += 1;
                let mut read = Vec::new();
                for test in rule.filters.iter().chain(&rule.checks) {
                    paths(test, &mut read);
                }
                for path in read {
                    if path[0] == bound.text
                        && let Some(gap) = missing(&parts, &of.text, &path[1..])
                    {
                        wrong.push(format!("std/{name} {}: {gap}", rule.name.text));
                    }
                }
            }
        }
    }
    assert!(judged > 5, "only {judged} rules read a library part");
    assert!(wrong.is_empty(), "{wrong:#?}");
}
