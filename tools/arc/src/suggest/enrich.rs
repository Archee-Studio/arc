use std::collections::BTreeSet;
use std::path::Path;

use arc_design::{KINDS, bundled, share};
use arc_syntax::{ExprKind, Member, Part, Report, Source, parse};

use super::format_fix;
use crate::show::read::is_prose_fact;

fn load_source(name: &str) -> Option<String> {
    if let Some(raw) = bundled(name) {
        return Some(raw.to_owned());
    }
    if name.starts_with("std/") && !name.ends_with(".arcl") {
        let with_ext = format!("{name}.arcl");
        if let Some(raw) = bundled(&with_ext) {
            return Some(raw.to_owned());
        }
    }
    std::fs::read_to_string(name).ok()
}

fn resolve_use(current_file: &str, used: &str) -> Option<String> {
    if used.starts_with("std/") {
        return Some(if used.ends_with(".arcl") {
            used.to_owned()
        } else {
            format!("{used}.arcl")
        });
    }
    let parent = Path::new(current_file).parent()?;
    let joined = parent.join(if used.ends_with(".arcl") {
        used.to_owned()
    } else {
        format!("{used}.arcl")
    });
    Some(joined.to_string_lossy().into_owned())
}

fn collect_part_members(part: &Part, out: &mut BTreeSet<String>) {
    for member in &part.members {
        match member {
            Member::In(input) => {
                out.insert(input.name.text.clone());
            }
            Member::Set(field) | Member::Seal(field) => {
                if !is_prose_fact(&field.name.text) {
                    out.insert(field.name.text.clone());
                }
            }
            Member::Let(_) | Member::Join(_) | Member::Check { .. } | Member::When { .. } => {}
        }
    }
}

fn collect_part_inputs(part: &Part, out: &mut BTreeSet<String>) {
    for member in &part.members {
        if let Member::In(input) = member {
            out.insert(input.name.text.clone());
        }
    }
}

fn collect_record_keys(expr: &arc_syntax::Expr, out: &mut BTreeSet<String>) {
    if let ExprKind::Record { fields, .. } = &expr.kind {
        for field in fields {
            out.insert(field.name.text.clone());
        }
    }
}

fn load_related_files(file: &str, load: &impl Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    let mut visited = BTreeSet::new();
    let mut out = Vec::new();
    let Some(root_text) = load(file) else {
        return out;
    };
    visited.insert(file.to_owned());
    let root_src = Source::new(file, root_text.clone());
    let (parsed, _) = parse(&root_src);
    let uses: Vec<String> = parsed.uses.iter().map(|u| u.text.clone()).collect();
    out.push((file.to_owned(), root_text));
    for used in uses {
        if let Some(target) = resolve_use(file, &used)
            && visited.insert(target.clone())
            && let Some(text) = load(&target)
        {
            out.push((target, text));
        }
    }
    out
}

fn find_part_members_or_callee(
    scope_tail: &str,
    files: &[(String, String)],
    out: &mut BTreeSet<String>,
) {
    let mut callee_names = Vec::new();
    for (name, text) in files {
        let src = Source::new(name.as_str(), text.as_str());
        let (parsed, _) = parse(&src);
        for part in &parsed.parts {
            if part.name.text == scope_tail {
                collect_part_members(part, out);
            }
            for member in &part.members {
                let (Member::Set(field) | Member::Seal(field) | Member::Let(field)) = member else {
                    continue;
                };
                if field.name.text != scope_tail {
                    continue;
                }
                match &field.value.kind {
                    ExprKind::Record { of: Some(of), .. } => {
                        callee_names.push(of.text.clone());
                    }
                    ExprKind::Record { of: None, .. } => {
                        collect_record_keys(&field.value, out);
                    }
                    _ => {}
                }
            }
        }
    }
    for callee in callee_names {
        for (name, text) in files {
            let src = Source::new(name.as_str(), text.as_str());
            let (parsed, _) = parse(&src);
            for part in &parsed.parts {
                if part.name.text == callee {
                    collect_part_members(part, out);
                }
            }
        }
        for &(std_file, std_text) in &share().parts {
            let src = Source::new(format!("std/{std_file}"), std_text);
            let (parsed, _) = parse(&src);
            for part in &parsed.parts {
                if part.name.text == callee {
                    collect_part_members(part, out);
                }
            }
        }
    }
}

fn find_record_receiver(line_text: &str, bad: &str) -> Option<String> {
    let needle = format!(".{bad}");
    let dot = line_text.rfind(&needle)?;
    let prefix = line_text.get(..dot)?.trim_end();
    let ident: String = prefix
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if ident.is_empty() { None } else { Some(ident) }
}

fn extract_backticked_pair(text: &str, sep: &str) -> Option<(String, String)> {
    let (left, right) = text.split_once(sep)?;
    let first = left.rsplit('`').nth(1)?.trim();
    let (second, _) = right.split_once('`')?;
    let second = second.trim();
    if first.is_empty() || second.is_empty() {
        None
    } else {
        Some((first.to_owned(), second.to_owned()))
    }
}

fn extract_single_backticked(text: &str, marker: &str) -> Option<String> {
    let (_, after) = text.split_once(marker)?;
    let (_, inner) = after.split_once('`')?;
    let (name, _) = inner.split_once('`')?;
    let trimmed = name.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

const GENERIC_FIXES: &[&str] = &[
    "check the field name",
    "check the name",
    "check the path name",
    "check the path",
    "check the module",
];

fn is_identifier_list(raw: &str) -> bool {
    let trimmed = raw.trim().trim_end_matches('.');
    let body = trimmed.split_once(" (").map_or(trimmed, |(head, _)| head);
    let items: Vec<&str> = body
        .split(',')
        .map(|item| item.trim().trim_matches('`'))
        .collect();
    !items.is_empty()
        && items.iter().all(|cleaned| {
            !cleaned.is_empty()
                && !cleaned.contains(' ')
                && !cleaned.chars().all(|c| c == '.')
                && cleaned
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '/')
        })
}

fn raw_list_body(fix: &str) -> Option<&str> {
    let trimmed = fix.trim();
    if let Some(rest) = trimmed.strip_prefix('`')
        && let Some((_, tail)) = rest.split_once("` has ")
        && is_identifier_list(tail)
    {
        return Some(tail);
    }
    let lowered = trimmed.to_ascii_lowercase();
    for prefix in ["available inputs: ", "available: "] {
        if lowered.starts_with(prefix) {
            let tail = trimmed.get(prefix.len()..)?;
            if is_identifier_list(tail) {
                return Some(tail);
            }
        }
    }
    None
}

fn parse_listed_candidates(fix: &str, out: &mut BTreeSet<String>) {
    let Some(raw) = raw_list_body(fix) else {
        return;
    };
    let trimmed = raw.trim().trim_end_matches('.');
    let body = trimmed.split_once(" (").map_or(trimmed, |(head, _)| head);
    for item in body.split(',') {
        let cleaned = item.trim().trim_matches('`');
        if !cleaned.is_empty()
            && !cleaned.contains(' ')
            && !cleaned.chars().all(|c| c == '.')
            && cleaned
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '/')
        {
            out.insert(cleaned.to_owned());
        }
    }
}

fn sibling_modules(file: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Some(parent) = Path::new(file).parent() else {
        return out;
    };
    let dir = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("arcl")
            && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
        {
            out.push(format!("./{stem}"));
        }
    }
    out
}

fn candidates_for(
    report: &Report,
    load: &impl Fn(&str) -> Option<String>,
) -> Option<(String, BTreeSet<String>)> {
    let msg = report.message.as_str();
    let mut cands = BTreeSet::new();
    parse_listed_candidates(&report.fix, &mut cands);

    if let Some((scope, bad)) = extract_backticked_pair(msg, " has no `") {
        let files = load_related_files(&report.file, load);
        let tail = scope.rsplit('.').next().unwrap_or(&scope);
        find_part_members_or_callee(tail, &files, &mut cands);
        return (!cands.is_empty()).then_some((bad, cands));
    }
    if let Some(bad) = extract_single_backticked(msg, "this record has no") {
        let files = load_related_files(&report.file, load);
        let line_text = report.text.as_str();
        let fallback_line = files
            .first()
            .and_then(|(_, root_text)| root_text.lines().nth(report.line.saturating_sub(1)))
            .unwrap_or("");
        let source_line = if line_text.contains(&format!(".{bad}")) {
            line_text
        } else {
            fallback_line
        };
        if let Some(receiver) = find_record_receiver(source_line, &bad) {
            let tail = receiver.rsplit('.').next().unwrap_or(&receiver);
            find_part_members_or_callee(tail, &files, &mut cands);
        }
        return (!cands.is_empty()).then_some((bad, cands));
    }
    if let Some((part_name, bad)) = extract_backticked_pair(msg, " has no value for its input `") {
        let files = load_related_files(&report.file, load);
        for (name, text) in &files {
            let src = Source::new(name.as_str(), text.as_str());
            let (parsed, _) = parse(&src);
            for part in &parsed.parts {
                if part.name.text == part_name {
                    collect_part_inputs(part, &mut cands);
                }
            }
        }
        return (!cands.is_empty()).then_some((bad, cands));
    }
    if msg.contains("there is no part")
        && let Some(bad) = extract_single_backticked(msg, "there is no part")
    {
        let files = load_related_files(&report.file, load);
        for (name, text) in &files {
            let src = Source::new(name.as_str(), text.as_str());
            let (parsed, _) = parse(&src);
            for part in &parsed.parts {
                cands.insert(part.name.text.clone());
            }
        }
        for &(std_file, std_text) in &share().parts {
            let src = Source::new(format!("std/{std_file}"), std_text);
            let (parsed, _) = parse(&src);
            for part in &parsed.parts {
                cands.insert(part.name.text.clone());
            }
        }
        if msg.contains("solid") {
            for kind in KINDS {
                cands.insert(kind.name.to_owned());
            }
        }
        return (!cands.is_empty()).then_some((bad, cands));
    }
    if (msg.contains("unknown module") || msg.contains("cannot find file"))
        && let Some(bad) = extract_single_backticked(msg, "module")
            .or_else(|| extract_single_backticked(msg, "file"))
    {
        for &(std_file, _) in &share().parts {
            let stem = std_file.strip_suffix(".arcl").unwrap_or(std_file);
            cands.insert(format!("std/{stem}"));
        }
        for sib in sibling_modules(&report.file) {
            cands.insert(sib);
        }
        return (!cands.is_empty()).then_some((bad, cands));
    }
    if msg.contains("unknown name")
        && let Some(bad) = extract_single_backticked(msg, "unknown name")
    {
        let files = load_related_files(&report.file, load);
        for (name, text) in &files {
            let src = Source::new(name.as_str(), text.as_str());
            let (parsed, _) = parse(&src);
            for part in &parsed.parts {
                cands.insert(part.name.text.clone());
                collect_part_members(part, &mut cands);
                for member in &part.members {
                    if let Member::Let(field) = member {
                        cands.insert(field.name.text.clone());
                    }
                }
            }
        }
        return (!cands.is_empty()).then_some((bad, cands));
    }
    None
}

fn is_unknown_symbol_message(msg: &str) -> bool {
    msg.contains(" has no `")
        || msg.contains("this record has no")
        || msg.contains(" has no value for its input `")
        || msg.contains("there is no part")
        || msg.contains("unknown module")
        || msg.contains("cannot find file")
        || msg.contains("unknown name")
}

fn is_pure_generic_fix(fix: &str) -> bool {
    let trimmed = fix.trim().trim_end_matches('.').to_ascii_lowercase();
    GENERIC_FIXES.contains(&trimmed.as_str())
}

fn has_generic_fix_prefix(fix: &str) -> bool {
    let lowered = fix.trim().to_ascii_lowercase();
    GENERIC_FIXES.iter().any(|phrase| {
        lowered.strip_prefix(phrase).is_some_and(|rest| {
            rest.is_empty()
                || rest.starts_with('.')
                || rest.starts_with(';')
                || rest.starts_with(':')
                || rest.starts_with(',')
        })
    })
}

fn should_enrich(report: &Report) -> bool {
    let fix = report.fix.as_str();
    if fix.contains("did you mean") || !is_unknown_symbol_message(&report.message) {
        return false;
    }
    has_generic_fix_prefix(fix) || raw_list_body(fix).is_some()
}

fn merge_fix(existing: &str, new_fix: &str) -> String {
    if is_pure_generic_fix(existing) || raw_list_body(existing).is_some() {
        return new_fix.to_owned();
    }
    let trimmed = existing.trim().trim_end_matches('.');
    if trimmed.is_empty() || trimmed == new_fix {
        return new_fix.to_owned();
    }
    if trimmed.contains(new_fix) {
        return existing.to_owned();
    }
    format!("{trimmed}; {new_fix}")
}

pub(crate) fn enrich_report(report: &Report, load: &impl Fn(&str) -> Option<String>) -> Report {
    if !should_enrich(report) {
        return report.clone();
    }
    let Some((bad, cands)) = candidates_for(report, load) else {
        return report.clone();
    };
    let refs: Vec<&str> = cands.iter().map(String::as_str).collect();
    let new_fix = format_fix(&bad, refs, &report.fix);
    if new_fix.is_empty() || new_fix == report.fix {
        return report.clone();
    }
    let mut out = report.clone();
    out.fix = merge_fix(&report.fix, &new_fix);
    out
}

pub(crate) fn enrich_reports(reports: &[Report]) -> Vec<Report> {
    reports
        .iter()
        .map(|report| enrich_report(report, &load_source))
        .collect()
}

#[cfg(test)]
#[path = "enrich.test.rs"]
mod tests;
