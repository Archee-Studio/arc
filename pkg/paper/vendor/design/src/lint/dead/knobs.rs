use std::collections::{BTreeMap, BTreeSet};

use arc_syntax::{Expr, ExprKind, File, Member, RecordItem, Source};

use super::super::{LintCode, LintFinding, Severity, collect_members_flat, line_at};

fn collect_call_overrides(
    expr: &Expr,
    known_parts: &BTreeSet<String>,
    called: &mut BTreeSet<String>,
    overrides: &mut BTreeMap<String, BTreeSet<String>>,
) {
    match &expr.kind {
        ExprKind::Record {
            of: Some(of),
            fields,
        } => {
            called.insert(of.text.clone());
            let entry = overrides.entry(of.text.clone()).or_default();
            for field in fields {
                entry.insert(field.name.text.clone());
            }
        }
        ExprKind::Spread {
            of: Some(of),
            items,
        } => {
            called.insert(of.text.clone());
            let entry = overrides.entry(of.text.clone()).or_default();
            for item in items {
                if let RecordItem::Field(field) = item {
                    entry.insert(field.name.text.clone());
                }
            }
        }
        ExprKind::Path(path) if path.names.len() == 1 => {
            if let Some(first) = path.names.first()
                && known_parts.contains(&first.text)
            {
                called.insert(first.text.clone());
            }
        }
        _ => {}
    }
}

pub(super) fn check_unused_knobs(
    files: &[(&Source, &File)],
    target_files: &[(&Source, &File)],
    out: &mut Vec<LintFinding>,
) {
    let known_parts: BTreeSet<String> = target_files
        .iter()
        .flat_map(|(_, f)| f.parts.iter().map(|p| p.name.text.clone()))
        .collect();
    if known_parts.len() < 2 {
        return;
    }
    let mut called = BTreeSet::new();
    let mut overrides: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (_, file) in files {
        for part in &file.parts {
            let mut flat = Vec::new();
            collect_members_flat(&part.members, &mut flat);
            for member in flat {
                if let Member::Set(field) | Member::Let(field) | Member::Seal(field) = member {
                    collect_call_overrides(&field.value, &known_parts, &mut called, &mut overrides);
                }
            }
        }
    }
    for (source, file) in target_files {
        for part in &file.parts {
            if !called.contains(&part.name.text) {
                continue;
            }
            let passed = overrides.get(&part.name.text);
            let mut flat = Vec::new();
            collect_members_flat(&part.members, &mut flat);
            for member in flat {
                let Member::In(input) = member else {
                    continue;
                };
                if input.value.is_none() || input.name.text.starts_with('_') {
                    continue;
                }
                if passed.is_some_and(|set| set.contains(&input.name.text)) {
                    continue;
                }
                out.push(LintFinding {
                    code: LintCode::UnusedKnob,
                    severity: Severity::Warning,
                    file: source.name.clone(),
                    line: line_at(&source.text, input.name.span.start),
                    at: part.name.text.clone(),
                    message: format!(
                        "defaulted parameter `{}` on `{}` is never overridden by any caller",
                        input.name.text, part.name.text
                    ),
                    fix: format!(
                        "turn `{}` into `let`/`seal` if fixed, or pass it from a caller",
                        input.name.text
                    ),
                });
            }
        }
    }
}
