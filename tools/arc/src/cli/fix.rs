use std::path::Path;

use arc_syntax::{DEFAULT_MAX_WIDTH, Lines as _, MachineFix, Source, keep, parse};
use serde::Serialize;

use super::fmt::{FixMode, format_with_options};
use crate::Outcome;
use crate::body::clash::look_in;
use crate::folder::project::{FsStore, LoadedProject, SolveMode, solve_library};
use crate::show::steps::Yard;
use crate::verify::clash_fix;

#[derive(clap::Args)]
pub(super) struct Args {
    #[arg(help = "A .arcl file to fix")]
    file: String,
    #[arg(long, help = "Show unified diff without writing changes")]
    dry_run: bool,
    #[arg(long, help = "Print applied or proposed fixes as JSON")]
    json: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct FixSummary {
    pub(crate) file: String,
    pub(crate) dry_run: bool,
    pub(crate) changed: bool,
    pub(crate) formatted: bool,
    pub(crate) fixes: Vec<MachineFix>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) diff: String,
}

pub(crate) fn apply_machine_fixes(text: &str, fixes: &[MachineFix]) -> (String, Vec<MachineFix>) {
    let mut ordered: Vec<&MachineFix> = fixes.iter().collect();
    ordered.sort_by(|a, b| (b.start, b.end, &b.replacement).cmp(&(a.start, a.end, &a.replacement)));

    let mut out = text.to_owned();
    let mut min_start = text.len();
    let mut applied = Vec::new();
    for fix in ordered {
        if fix.start > fix.end
            || fix.end > min_start
            || fix.end > out.len()
            || !out.is_char_boundary(fix.start)
            || !out.is_char_boundary(fix.end)
        {
            continue;
        }
        out.replace_range(fix.start..fix.end, &fix.replacement);
        min_start = fix.start;
        applied.push(fix.clone());
    }
    applied.reverse();
    (out, applied)
}

pub(crate) fn unified_diff(file: &str, before: &str, after: &str) -> String {
    if before == after {
        return String::new();
    }
    let old_lines: Vec<&str> = before.lines().collect();
    let new_lines: Vec<&str> = after.lines().collect();
    let mut prefix = 0_usize;
    while prefix < old_lines.len()
        && prefix < new_lines.len()
        && old_lines.get(prefix) == new_lines.get(prefix)
    {
        prefix += 1;
    }
    let mut suffix = 0_usize;
    while suffix < old_lines.len().saturating_sub(prefix)
        && suffix < new_lines.len().saturating_sub(prefix)
        && old_lines.get(old_lines.len() - 1 - suffix)
            == new_lines.get(new_lines.len() - 1 - suffix)
    {
        suffix += 1;
    }
    let old_end = old_lines.len().saturating_sub(suffix);
    let new_end = new_lines.len().saturating_sub(suffix);
    let ctx_start = prefix.saturating_sub(2);
    let old_ctx_end = (old_end + 2).min(old_lines.len());
    let new_ctx_end = (new_end + 2).min(new_lines.len());
    let old_count = old_ctx_end.saturating_sub(ctx_start);
    let new_count = new_ctx_end.saturating_sub(ctx_start);

    let mut out = String::new();
    out.line(format_args!("--- a/{file}"));
    out.line(format_args!("+++ b/{file}"));
    out.line(format_args!(
        "@@ -{},{} +{},{} @@",
        ctx_start + 1,
        old_count,
        ctx_start + 1,
        new_count
    ));
    for line in old_lines.iter().take(prefix).skip(ctx_start) {
        out.line(format_args!(" {line}"));
    }
    for line in old_lines.iter().take(old_end).skip(prefix) {
        out.line(format_args!("-{line}"));
    }
    for line in new_lines.iter().take(new_end).skip(prefix) {
        out.line(format_args!("+{line}"));
    }
    for line in old_lines.iter().take(old_ctx_end).skip(old_end) {
        out.line(format_args!(" {line}"));
    }
    out
}

fn collect_report_fixes(display: &str, text: &str) -> Vec<MachineFix> {
    let source = Source::new(display, text);
    let (_, reports) = parse(&source);
    let mut fixes = Vec::new();
    for report in &reports {
        for fix in &report.fixes {
            if fix.file == display {
                fixes.push(fix.clone());
            }
        }
    }
    fixes
}

fn collect_clash_fixes(file_path: &Path, display: &str) -> Vec<MachineFix> {
    let Ok(project) = LoadedProject::load(file_path, &[], &FsStore) else {
        return Vec::new();
    };
    let Ok(library) = project.library(display) else {
        return Vec::new();
    };
    let Ok((design, bodies)) = solve_library(&library, None, &[], SolveMode::Full) else {
        return Vec::new();
    };
    let yard = Yard::new(&design, &bodies);
    let seen = look_in(&design, &bodies, &yard);
    clash_fix::fixes_for_clashes(&library, &seen.clashes)
        .into_iter()
        .filter(|fix| fix.file == display)
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunMode {
    Apply,
    DryRun,
}

pub(crate) fn compute_fix(
    file_path: &Path,
    display: &str,
    text: &str,
    mode: RunMode,
) -> Result<(String, FixSummary), String> {
    let dry_run = mode == RunMode::DryRun;
    let mut candidates = collect_report_fixes(display, text);
    candidates.extend(collect_clash_fixes(file_path, display));
    let (mut current, applied) = apply_machine_fixes(text, &candidates);
    let mut formatted = false;
    let (_, pre_reports) = parse(&Source::new(display, &current));
    if pre_reports.is_empty()
        && let Ok(rewritten) =
            format_with_options(display, &current, DEFAULT_MAX_WIDTH, FixMode::Apply)
        && rewritten != current
    {
        current = rewritten;
        formatted = true;
    }
    let (_, verify_reports) = parse(&Source::new(display, &current));
    if !verify_reports.is_empty() {
        return Err(crate::folder::find::shown(&verify_reports));
    }
    let changed = current != text;
    let diff = if dry_run && changed {
        unified_diff(display, text, &current)
    } else {
        String::new()
    };
    Ok((
        current,
        FixSummary {
            file: display.to_owned(),
            dry_run,
            changed,
            formatted,
            fixes: applied,
            diff,
        },
    ))
}

pub(super) fn run(args: Args) -> Outcome {
    let path = Path::new(&args.file);
    if !path.is_file() {
        return Err(format!("path not found: {}\n", args.file));
    }
    if path.extension().and_then(|ext| ext.to_str()) != Some("arcl") {
        return Err(format!("`{}` is not a .arcl file\n", args.file));
    }
    let display = path.to_string_lossy().replace('\\', "/");
    let raw =
        std::fs::read_to_string(path).map_err(|err| format!("read {}: {err}\n", path.display()))?;
    let mode = if args.dry_run {
        RunMode::DryRun
    } else {
        RunMode::Apply
    };
    let (final_text, summary) = compute_fix(path, &display, &raw, mode)?;
    if !args.dry_run && summary.changed {
        keep(path, final_text.as_bytes())
            .map_err(|err| format!("write {}: {err}\n", path.display()))?;
    }
    if args.json {
        let mut out = serde_json::to_string_pretty(&summary).map_err(|err| format!("{err}\n"))?;
        out.push('\n');
        return Ok((out, true));
    }
    if args.dry_run {
        if summary.diff.is_empty() {
            return Ok((format!("no fixes for {display}\n"), true));
        }
        return Ok((summary.diff, true));
    }
    if !summary.changed {
        return Ok((format!("no fixes applied to {display}\n"), true));
    }
    let mut out = String::new();
    for fix in &summary.fixes {
        out.line(format_args!("applied: {}", fix.title));
    }
    if summary.formatted {
        out.line(format_args!("formatted {display}"));
    }
    out.line(format_args!("updated {display}"));
    Ok((out, true))
}

#[cfg(test)]
#[path = "fix.test.rs"]
mod tests;
