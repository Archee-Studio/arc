use std::path::Path;

use arc_syntax::{
    Expr, Field, File, Input, Join, Lines as _, Member, Part, Source, Span, keep, parse,
};
use clap::Args as Group;
use serde::Serialize;

use crate::Outcome;

#[derive(Group)]
pub(super) struct Args {
    #[arg(help = "A .arcl file to patch surgically using AST spans")]
    pub(super) file: String,
    #[arg(long, value_name = "PART", help = "Target part name in the file")]
    part: String,
    #[arg(
        long = "set",
        value_name = "FIELD=EXPR",
        help = "Set or insert a field expression inside the target part"
    )]
    sets: Vec<String>,
    #[arg(
        long = "add-check",
        value_name = "NAME: EXPR",
        help = "Add or update a check statement inside the target part"
    )]
    checks: Vec<String>,
    #[arg(
        long = "join-at",
        value_name = "TARGET=LEN",
        help = "Set or update `at = LEN` on a join referencing TARGET"
    )]
    joins: Vec<String>,
    #[arg(long, help = "Show unified diff without writing changes")]
    dry_run: bool,
    #[arg(
        long,
        conflicts_with = "json_summary",
        help = "Print patch result as JSON"
    )]
    json: bool,
    #[arg(long, help = "Print a compact 1-line JSON summary")]
    pub(super) json_summary: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PatchEdit {
    pub(crate) kind: String,
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) replacement: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct PatchReport {
    pub(crate) file: String,
    pub(crate) part: String,
    pub(crate) dry_run: bool,
    pub(crate) changed: bool,
    pub(crate) edits: Vec<PatchEdit>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) diff: String,
}

#[derive(Serialize)]
struct PatchSummary<'a> {
    cmd: &'static str,
    file: &'a str,
    part: &'a str,
    changed: bool,
    edits: usize,
    dry_run: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct PatchSpec<'a> {
    pub(crate) part: &'a str,
    pub(crate) sets: &'a [String],
    pub(crate) checks: &'a [String],
    pub(crate) joins: &'a [String],
}

fn find_closing_brace(text: &str, from: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut pos = from;
    let mut depth = 0_usize;
    let mut in_string = false;
    let mut in_raw_string = false;
    let mut in_comment = false;
    while let Some(&byte) = bytes.get(pos) {
        if in_comment {
            if byte == b'\n' {
                in_comment = false;
            }
            pos += 1;
            continue;
        }
        if in_raw_string {
            if byte == b'"'
                && bytes.get(pos + 1) == Some(&b'"')
                && bytes.get(pos + 2) == Some(&b'"')
            {
                in_raw_string = false;
                pos += 3;
                continue;
            }
            pos += 1;
            continue;
        }
        if in_string {
            if byte == b'"' || byte == b'\n' {
                in_string = false;
            }
            pos += 1;
            continue;
        }
        if byte == b'/' && bytes.get(pos + 1) == Some(&b'/') {
            in_comment = true;
            pos += 2;
            continue;
        }
        if byte == b'"' && bytes.get(pos + 1) == Some(&b'"') && bytes.get(pos + 2) == Some(&b'"') {
            in_raw_string = true;
            pos += 3;
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                if depth == 1 {
                    return Some(pos);
                }
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
        pos += 1;
    }
    None
}

fn line_indent(text: &str, part: &Part) -> String {
    let brace = find_closing_brace(text, part.name.span.end).unwrap_or(part.name.span.end);
    let body = text.get(part.name.span.end..brace).unwrap_or("");
    for line in body.lines().skip(1) {
        let trimmed = line.trim_start();
        if !trimmed.is_empty() && !trimmed.starts_with('}') {
            let count = line.len().saturating_sub(trimmed.len());
            if count > 0 {
                return line.get(..count).unwrap_or("  ").to_owned();
            }
        }
    }
    "  ".to_owned()
}

fn insert_line_before_brace(text: &str, part: &Part, line: &str) -> Result<PatchEdit, String> {
    let brace = find_closing_brace(text, part.name.span.end)
        .ok_or_else(|| format!("part `{}` has no closing brace", part.name.text))?;
    let indent = line_indent(text, part);
    let prefix = text.get(..brace).unwrap_or("");
    let replacement = if !prefix.is_empty() && !prefix.ends_with('\n') {
        format!("\n{indent}{line}\n")
    } else {
        format!("{indent}{line}\n")
    };
    Ok(PatchEdit {
        kind: "insert".to_owned(),
        start: brace,
        end: brace,
        replacement,
    })
}

fn member_expr(member: &Member) -> Option<&Expr> {
    match member {
        Member::In(Input { value, .. }) => value.as_ref(),
        Member::Let(Field { value, .. })
        | Member::Seal(Field { value, .. })
        | Member::Set(Field { value, .. }) => Some(value),
        Member::Join(_) | Member::Check { .. } | Member::When { .. } => None,
    }
}

fn split_kv(raw: &str, flag: &str) -> Result<(String, String), String> {
    let (key, val) = raw
        .split_once('=')
        .ok_or_else(|| format!("`{flag} {raw}` must be `key=value`\n"))?;
    let key = key.trim();
    let val = val.trim();
    if key.is_empty() || val.is_empty() {
        return Err(format!(
            "`{flag} {raw}` must have non-empty key and value\n"
        ));
    }
    Ok((key.to_owned(), val.to_owned()))
}

fn plan_set(text: &str, part: &Part, raw: &str) -> Result<PatchEdit, String> {
    let (field_path, expr) = split_kv(raw, "--set")?;
    let segments: Vec<&str> = field_path.split('.').filter(|s| !s.is_empty()).collect();
    let Some((first, rest)) = segments.split_first() else {
        return Err(format!("invalid field path `{field_path}`\n"));
    };
    if let Some(member) = part.member(first) {
        if rest.is_empty() {
            if let Some(existing) = member_expr(member) {
                return Ok(PatchEdit {
                    kind: format!("set:{field_path}"),
                    start: existing.span.start,
                    end: existing.span.end,
                    replacement: expr,
                });
            }
            if let Member::In(Input { name, kind, .. }) = member {
                let insert_at = kind.as_ref().map_or(name.span.end, |k| k.span.end);
                return Ok(PatchEdit {
                    kind: format!("set:{field_path}"),
                    start: insert_at,
                    end: insert_at,
                    replacement: format!(" = {expr}"),
                });
            }
        } else if let Some(mut cur) = member_expr(member) {
            let mut found = true;
            for seg in rest {
                match &cur.kind {
                    arc_syntax::ExprKind::Record { fields, .. } => {
                        if let Some(field) = fields.iter().find(|f| f.name.text == *seg) {
                            cur = &field.value;
                        } else {
                            found = false;
                            break;
                        }
                    }
                    _ => {
                        found = false;
                        break;
                    }
                }
            }
            if found {
                return Ok(PatchEdit {
                    kind: format!("set:{field_path}"),
                    start: cur.span.start,
                    end: cur.span.end,
                    replacement: expr,
                });
            }
        }
    }
    if rest.is_empty() {
        let mut edit = insert_line_before_brace(text, part, &format!("let {first} = {expr}"))?;
        edit.kind = format!("insert:{field_path}");
        Ok(edit)
    } else {
        Err(format!(
            "nested field `{field_path}` not found in part `{}`\n",
            part.name.text
        ))
    }
}

fn plan_check(text: &str, part: &Part, raw: &str) -> Result<PatchEdit, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("`--add-check` requires an expression\n".to_owned());
    }
    let (label, expr) = match trimmed.split_once(':') {
        Some((name, body))
            if !name.trim().is_empty()
                && name
                    .trim()
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_') =>
        {
            (Some(name.trim()), body.trim())
        }
        _ => (None, trimmed),
    };
    if expr.is_empty() {
        return Err(format!(
            "`--add-check {raw}` has an empty check expression\n"
        ));
    }
    if let Some(name) = label {
        for member in &part.members {
            if let Member::Check {
                label: Some(existing_label),
                test,
                ..
            } = member
                && existing_label.text == name
            {
                return Ok(PatchEdit {
                    kind: format!("check:{name}"),
                    start: test.span.start,
                    end: test.span.end,
                    replacement: expr.to_owned(),
                });
            }
        }
        let mut edit = insert_line_before_brace(text, part, &format!("check {name}: {expr}"))?;
        edit.kind = format!("add_check:{name}");
        Ok(edit)
    } else {
        let mut edit = insert_line_before_brace(text, part, &format!("check {expr}"))?;
        "add_check".clone_into(&mut edit.kind);
        Ok(edit)
    }
}

fn join_matches(join: &Join, target: &str) -> bool {
    let matches_path = |path: &arc_syntax::Path| {
        let full = path.text();
        full == target || path.names.last().is_some_and(|n| n.text == target)
    };
    join.chain.iter().any(matches_path) || join.host.as_ref().is_some_and(|(_, p)| matches_path(p))
}

fn plan_join_at(text: &str, part: &Part, raw: &str) -> Result<PatchEdit, String> {
    let (target, len) = split_kv(raw, "--join-at")?;
    let found = part.members.iter().find_map(|member| match member {
        Member::Join(join) if join_matches(join, &target) => Some(join),
        _ => None,
    });
    let Some(join) = found else {
        let existing: Vec<String> = part
            .members
            .iter()
            .filter_map(|m| match m {
                Member::Join(j) => Some(
                    j.chain
                        .iter()
                        .map(arc_syntax::Path::text)
                        .collect::<Vec<_>>()
                        .join(" -> "),
                ),
                _ => None,
            })
            .collect();
        let hint = if existing.is_empty() {
            "none".to_owned()
        } else {
            existing.join(", ")
        };
        return Err(format!(
            "no join matching `{target}` in part `{}` (joins: {hint})\n",
            part.name.text
        ));
    };
    if let Some(at_field) = join.fields.iter().find(|f| f.name.text == "at") {
        return Ok(PatchEdit {
            kind: format!("join_at:{target}"),
            start: at_field.value.span.start,
            end: at_field.value.span.end,
            replacement: len,
        });
    }
    let slice = text.get(join.span.start..join.span.end).unwrap_or("");
    if let Some(rel_close) = slice.rfind('}') {
        let at = join.span.start + rel_close;
        let before = text.get(join.span.start..at).unwrap_or("");
        let sep = if before.trim_end().ends_with('{') || before.trim_end().ends_with(',') {
            " "
        } else {
            ", "
        };
        return Ok(PatchEdit {
            kind: format!("join_at:{target}"),
            start: at,
            end: at,
            replacement: format!("{sep}at = {len} "),
        });
    }
    let end = trim_span_end(text, join.span);
    Ok(PatchEdit {
        kind: format!("join_at:{target}"),
        start: end,
        end,
        replacement: format!(" {{ at = {len} }}"),
    })
}

fn trim_span_end(text: &str, span: Span) -> usize {
    let slice = text.get(span.start..span.end).unwrap_or("");
    let trimmed = slice.trim_end();
    span.start + trimmed.len()
}

fn apply_edits(text: &str, mut edits: Vec<PatchEdit>) -> Result<(String, Vec<PatchEdit>), String> {
    edits.retain(|edit| text.get(edit.start..edit.end).unwrap_or("") != edit.replacement);
    edits.sort_by_key(|edit| (edit.start, edit.end));
    let mut merged: Vec<PatchEdit> = Vec::new();
    for edit in edits {
        if let Some(prev) = merged.last_mut() {
            if prev.start == edit.start && prev.end == edit.end && edit.start == edit.end {
                prev.replacement.push_str(&edit.replacement);
                prev.kind = format!("{}+{}", prev.kind, edit.kind);
                continue;
            }
            if prev.end > edit.start {
                return Err(format!(
                    "overlapping AST patch edits at byte {}\n",
                    edit.start
                ));
            }
        }
        merged.push(edit);
    }
    if merged.is_empty() {
        return Ok((text.to_owned(), Vec::new()));
    }
    let mut out = String::with_capacity(text.len() + 64);
    let mut cursor = 0_usize;
    for edit in &merged {
        let head = text
            .get(cursor..edit.start)
            .ok_or_else(|| "invalid edit span boundary\n".to_owned())?;
        out.push_str(head);
        out.push_str(&edit.replacement);
        cursor = edit.end;
    }
    out.push_str(text.get(cursor..).unwrap_or(""));
    Ok((out, merged))
}

fn locate_part<'a>(file: &'a File, name: &str) -> Result<&'a Part, String> {
    if let Some(part) = file.parts.iter().find(|p| p.name.text == name) {
        return Ok(part);
    }
    let available: Vec<&str> = file.parts.iter().map(|p| p.name.text.as_str()).collect();
    let list = if available.is_empty() {
        "none".to_owned()
    } else {
        available.join(", ")
    };
    Err(format!("part `{name}` not found (parts: {list})\n"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PatchMode {
    Apply,
    DryRun,
}

pub(crate) fn compute_patch(
    display: &str,
    raw: &str,
    spec: PatchSpec<'_>,
    mode: PatchMode,
) -> Result<(String, PatchReport), String> {
    let dry_run = mode == PatchMode::DryRun;
    let source = Source::new(display, raw);
    let (file, reports) = parse(&source);
    if !reports.is_empty() {
        return Err(crate::folder::find::shown(&reports));
    }
    let part = locate_part(&file, spec.part)?;
    let mut planned = Vec::new();
    for item in spec.sets {
        planned.push(plan_set(raw, part, item)?);
    }
    for item in spec.checks {
        planned.push(plan_check(raw, part, item)?);
    }
    for item in spec.joins {
        planned.push(plan_join_at(raw, part, item)?);
    }
    let (updated, applied) = apply_edits(raw, planned)?;
    if !applied.is_empty() {
        let reparsed = Source::new(display, updated.as_str());
        let (_, after_reports) = parse(&reparsed);
        if !after_reports.is_empty() {
            return Err(format!(
                "patched source failed to parse:\n{}",
                crate::folder::find::shown(&after_reports)
            ));
        }
    }
    let changed = updated != raw;
    let diff = if dry_run && changed {
        super::fix::unified_diff(display, raw, &updated)
    } else {
        String::new()
    };
    Ok((
        updated,
        PatchReport {
            file: display.to_owned(),
            part: spec.part.to_owned(),
            dry_run,
            changed,
            edits: applied,
            diff,
        },
    ))
}

pub(super) fn run(args: Args) -> Outcome {
    if args.sets.is_empty() && args.checks.is_empty() && args.joins.is_empty() {
        return Err(
            "give at least one --set, --add-check, or --join-at edit\n    fix: `arc patch design/part.arcl --part main --set d=20mm`\n"
                .to_owned(),
        );
    }
    let path = Path::new(&args.file);
    if !path.is_file() {
        return Err(format!("path not found: {}\n", args.file));
    }
    let display = path.to_string_lossy().replace('\\', "/");
    let raw =
        std::fs::read_to_string(path).map_err(|err| format!("read {}: {err}\n", path.display()))?;
    let spec = PatchSpec {
        part: &args.part,
        sets: &args.sets,
        checks: &args.checks,
        joins: &args.joins,
    };
    let mode = if args.dry_run {
        PatchMode::DryRun
    } else {
        PatchMode::Apply
    };
    let (updated, report) = compute_patch(&display, &raw, spec, mode)?;
    if !args.dry_run && report.changed {
        keep(path, updated.as_bytes())
            .map_err(|err| format!("write {}: {err}\n", path.display()))?;
    }
    if args.json_summary {
        let line = super::render::json_line(&PatchSummary {
            cmd: "patch",
            file: &report.file,
            part: &report.part,
            changed: report.changed,
            edits: report.edits.len(),
            dry_run: report.dry_run,
        })?;
        return Ok((line, true));
    }
    if args.json {
        let body = serde_json::to_string_pretty(&report).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{body}\n"), true));
    }
    if args.dry_run {
        if report.diff.is_empty() {
            return Ok((format!("no changes for {display}\n"), true));
        }
        return Ok((report.diff, true));
    }
    if !report.changed {
        return Ok((format!("no changes applied to {display}\n"), true));
    }
    let mut out = String::new();
    for edit in &report.edits {
        out.line(format_args!("patched {}: {}", report.part, edit.kind));
    }
    out.line(format_args!("updated {display}"));
    Ok((out, true))
}

#[cfg(test)]
#[path = "patch.test.rs"]
mod tests;
