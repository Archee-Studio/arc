use std::fmt::Write as _;

use arc_compiler::syntax::parse;
use arc_sys::fs::Fs;

use crate::args::{EditArgs, GlobalOpts};
use crate::error::DriveError;
use crate::files::{read_bytes, read_utf8, validate_out_path};
use crate::render::{
    CliOutput, OutputFormat, envelope_json, json_escape, revision_of, toon_kv, toon_table,
};

#[derive(Clone, Debug)]
struct Assignment {
    name: String,
    value: String,
}

#[derive(Clone, Debug)]
struct EditChange {
    line: usize,
    name: String,
    before: String,
    after: String,
}

fn parse_assignment(raw: &str) -> Result<Assignment, DriveError> {
    let trimmed = raw.trim();
    let sep = trimmed.find('=').or_else(|| trimmed.find(':'));
    let Some(idx) = sep else {
        return Err(DriveError::Usage(format!(
            "invalid edit expression `{raw}` (expected `name=value` or `name: value`)"
        )));
    };
    let name = trimmed.get(..idx).unwrap_or("").trim();
    let value = trimmed
        .get(idx.saturating_add(1)..)
        .unwrap_or("")
        .trim()
        .trim_end_matches(',');
    if name.is_empty() || value.is_empty() {
        return Err(DriveError::Usage(format!(
            "invalid edit expression `{raw}` (empty name or value)"
        )));
    }
    Ok(Assignment {
        name: name.to_owned(),
        value: value.to_owned(),
    })
}

fn collect_assignments(fs: &dyn Fs, args: &EditArgs) -> Result<Vec<Assignment>, DriveError> {
    let mut out = Vec::new();
    for expr in &args.exprs {
        out.push(parse_assignment(expr)?);
    }
    if let Some(script_path) = args.script.as_deref() {
        let text = read_utf8(fs, script_path)?;
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            out.push(parse_assignment(trimmed)?);
        }
    }
    Ok(out)
}

fn replace_line_value(line: &str, name: &str, new_val: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let indent_len = line.len().saturating_sub(trimmed.len());
    let indent = line.get(..indent_len).unwrap_or("");
    let let_rest = trimmed.strip_prefix("let ").unwrap_or(trimmed);
    let candidate = let_rest.strip_prefix(name)?;
    let next = candidate.chars().next()?;
    if !(next == ':' || next == '=' || next.is_whitespace()) {
        return None;
    }
    if let Some(eq_idx) = candidate.find('=') {
        let prefix = candidate.get(..eq_idx.saturating_add(1)).unwrap_or("");
        let rhs = candidate.get(eq_idx.saturating_add(1)..).unwrap_or("");
        let trailing_comma = rhs.trim_end().ends_with(',');
        let per_part = rhs.find(" per ").map_or("", |i| rhs.get(i..).unwrap_or(""));
        let leading = if let_rest.len() != trimmed.len() { "let " } else { "" };
        let suffix = if trailing_comma && !per_part.trim_end().ends_with(',') {
            ","
        } else {
            ""
        };
        return Some(format!("{indent}{leading}{name}{prefix} {new_val}{per_part}{suffix}"));
    }
    if let Some(colon_idx) = candidate.find(':') {
        let after_colon = candidate.get(colon_idx.saturating_add(1)..).unwrap_or("");
        if after_colon.contains("per ") {
            let per_idx = after_colon.find(" per ").unwrap_or(after_colon.len());
            let per_part = after_colon.get(per_idx..).unwrap_or("");
            return Some(format!("{indent}{name}: {new_val}{per_part}"));
        }
        let trailing_comma = after_colon.trim_end().ends_with(',');
        let suffix = if trailing_comma { "," } else { "" };
        return Some(format!("{indent}{name}: {new_val}{suffix}"));
    }
    None
}

fn apply_assignments(
    source: &str,
    assignments: &[Assignment],
    filter: Option<&str>,
) -> (String, Vec<EditChange>) {
    let ends_nl = source.ends_with('\n');
    let mut lines: Vec<String> = source.lines().map(str::to_owned).collect();
    let mut changes = Vec::new();
    for a in assignments {
        let key_name = a.name.rsplit('.').next().unwrap_or(&a.name);
        let scope = a.name.contains('.').then(|| {
            a.name.rsplit_once('.').map_or("", |(s, _)| s)
        });
        let mut active_part = String::new();
        for (idx, line) in lines.iter_mut().enumerate() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("pub part ").or_else(|| t.strip_prefix("part ")) {
                active_part = rest
                    .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .next()
                    .unwrap_or("")
                    .to_owned();
            }
            if let Some(req_scope) = scope
                && !active_part.eq_ignore_ascii_case(req_scope)
            {
                continue;
            }
            if let Some(flt) = filter
                && !line.contains(flt)
                && !active_part.contains(flt)
            {
                continue;
            }
            if let Some(updated) = replace_line_value(line, key_name, &a.value)
                && updated != *line
            {
                let before = line.clone();
                *line = updated.clone();
                changes.push(EditChange {
                    line: idx.saturating_add(1),
                    name: a.name.clone(),
                    before,
                    after: updated,
                });
            }
        }
    }
    let mut next_src = lines.join("\n");
    if ends_nl && !next_src.ends_with('\n') {
        next_src.push('\n');
    }
    (next_src, changes)
}

pub fn cmd_edit(
    fs: &mut dyn Fs,
    args: &EditArgs,
    global: &GlobalOpts,
) -> Result<CliOutput, DriveError> {
    if let Some(dest) = args.out.as_deref() {
        validate_out_path(fs, dest)?;
    }
    let raw_bytes = read_bytes(fs, &args.target)?;
    let current_rev = revision_of(&raw_bytes);
    let source = String::from_utf8(raw_bytes)
        .map_err(|err| DriveError::Io(format!("invalid UTF-8 in `{}`: {err}", args.target)))?;
    let assignments = collect_assignments(fs, args)?;
    if assignments.is_empty() {
        return Err(DriveError::Usage(
            "`arc edit` requires at least one `-e name=value` or `--script PATH`".to_owned(),
        ));
    }
    let (updated, changes) = apply_assignments(&source, &assignments, args.filter.as_deref());
    let new_rev = revision_of(updated.as_bytes());
    let mut warnings = Vec::new();
    let parsed = parse(&updated);
    for err in &parsed.errors {
        warnings.push(format!("parse warning: {}", err.message));
    }

    let mut applied = false;
    if args.apply {
        let Some(expected) = args.revision.as_deref() else {
            return Err(DriveError::Usage(format!(
                "`arc edit --apply` requires `--revision <hash>` (current: {current_rev})"
            )));
        };
        if expected != current_rev {
            return Err(DriveError::Conflict(format!(
                "target revision changed before write (expected {expected}, actual {current_rev})"
            )));
        }
        let dest = args.out.as_deref().unwrap_or(&args.target);
        fs.write_atomic(dest, updated.as_bytes())?;
        applied = true;
    }

    let dest = args.out.as_deref().unwrap_or(&args.target);
    match global.format {
        OutputFormat::Json => {
            let items_j: Vec<String> = changes
                .iter()
                .map(|c| {
                    format!(
                        "{{\"line\":{},\"name\":{},\"before\":{},\"after\":{}}}",
                        c.line,
                        json_escape(&c.name),
                        json_escape(&c.before),
                        json_escape(&c.after),
                    )
                })
                .collect();
            let data = format!(
                "{{\"target\":{},\"out\":{},\"dry_run\":{},\"applied\":{applied},\"revision\":{},\"new_revision\":{},\"changes\":[{}]}}",
                json_escape(&args.target),
                json_escape(dest),
                !applied,
                json_escape(&current_rev),
                json_escape(&new_rev),
                items_j.join(","),
            );
            let extra = format!(
                "\"target\":{},\"dry_run\":{},\"applied\":{applied},\"new_revision\":{},\"changes\":[{}]",
                json_escape(&args.target),
                !applied,
                json_escape(&new_rev),
                items_j.join(","),
            );
            Ok(CliOutput::ok(envelope_json(
                true,
                "edit",
                Some(&current_rev),
                &data,
                &warnings,
                &[],
                &extra,
            )))
        }
        OutputFormat::Toon => {
            let mut out = toon_kv(&[
                ("verb", "edit".to_owned()),
                ("target", args.target.clone()),
                ("applied", applied.to_string()),
                ("revision", current_rev),
                ("new_revision", new_rev),
                ("changes", changes.len().to_string()),
            ]);
            if !changes.is_empty() {
                let rows: Vec<Vec<String>> = changes
                    .iter()
                    .map(|c| vec![c.line.to_string(), c.name.clone(), c.before.clone(), c.after.clone()])
                    .collect();
                out.push_str(&toon_table(&["line", "name", "before", "after"], &rows));
            }
            Ok(CliOutput::ok(out))
        }
        OutputFormat::Text | OutputFormat::Compact => {
            let mode = if applied { "applied" } else { "dry-run" };
            let mut out = format!(
                "edit {mode} {} ({} change(s), rev {current_rev} -> {new_rev})\n",
                dest,
                changes.len()
            );
            for c in &changes {
                let _w = writeln!(&mut out, "  line {} ({}):", c.line, c.name);
                let _w = writeln!(&mut out, "    - {}", c.before.trim());
                let _w = writeln!(&mut out, "    + {}", c.after.trim());
            }
            Ok(CliOutput::ok(out))
        }
    }
}
