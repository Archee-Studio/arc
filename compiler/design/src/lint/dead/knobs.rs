use std::collections::{HashMap, HashSet};

use arc_syntax::{Expr, ExprKind, File, Member, RecordItem, Source};

use super::super::{LintCode, LintFinding, Severity, collect_members_flat, line_at};

fn collect_call_overrides<'a>(
    expr: &'a Expr,
    known_parts: &HashSet<&str>,
    called: &mut HashSet<&'a str>,
    overrides: &mut HashMap<&'a str, HashSet<&'a str>>,
) {
    match &expr.kind {
        ExprKind::Record {
            of: Some(of),
            fields,
        } => {
            called.insert(of.text.as_str());
            let entry = overrides.entry(of.text.as_str()).or_default();
            for field in fields {
                entry.insert(field.name.text.as_str());
            }
        }
        ExprKind::Spread {
            of: Some(of),
            items,
        } => {
            called.insert(of.text.as_str());
            let entry = overrides.entry(of.text.as_str()).or_default();
            for item in items {
                if let RecordItem::Field(field) = item {
                    entry.insert(field.name.text.as_str());
                }
            }
        }
        ExprKind::Path(path) if path.names.len() == 1 => {
            if let Some(first) = path.names.first()
                && known_parts.contains(first.text.as_str())
            {
                called.insert(first.text.as_str());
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
    let known_parts: HashSet<&str> = target_files
        .iter()
        .flat_map(|(_, f)| f.parts.iter().map(|p| p.name.text.as_str()))
        .collect();
    if known_parts.len() < 2 {
        return;
    }
    let mut called: HashSet<&str> = HashSet::new();
    let mut overrides: HashMap<&str, HashSet<&str>> = HashMap::new();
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
            if !called.contains(part.name.text.as_str()) {
                continue;
            }
            let passed = overrides.get(part.name.text.as_str());
            let mut flat = Vec::new();
            collect_members_flat(&part.members, &mut flat);
            for member in flat {
                let Member::In(input) = member else {
                    continue;
                };
                if input.value.is_none() || input.name.text.starts_with('_') {
                    continue;
                }
                if passed.is_some_and(|set| set.contains(input.name.text.as_str())) {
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
