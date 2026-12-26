use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use arc_design::{Library, LintFinding, Severity, UnhandledEffect, discharge_file, lint_library};
use arc_syntax::{
    CompClause, DIM_STEP, Expr, ExprKind, Field, Lines as _, MatchArm, Member, Pattern, RecordItem,
    Source, TokenKind, lex, parse,
};
use serde::Serialize;

use crate::Outcome;

const LENGTH_DIMS: [i16; 5] = [DIM_STEP, 0, 0, 0, 0];

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct AuditReport {
    pub(crate) path: String,
    pub(crate) files: usize,
    pub(crate) code_loc: usize,
    pub(crate) comment_lines: usize,
    pub(crate) max_line_len: usize,
    pub(crate) lines_gt_120: usize,
    pub(crate) inputs_total: usize,
    pub(crate) provenance_tagged: usize,
    pub(crate) provenance_pct: f64,
    pub(crate) parts_total: usize,
    pub(crate) checks_total: usize,
    pub(crate) check_density: f64,
    pub(crate) magic_length_literals: usize,
    pub(crate) join_count: usize,
    pub(crate) mm_token_count: usize,
    pub(crate) lint_warnings: usize,
    pub(crate) lint_errors: usize,
    pub(crate) lint_findings: Vec<LintFinding>,
    pub(crate) effects_inferred: usize,
    pub(crate) effects_discharged: usize,
    pub(crate) effects_unhandled: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) unhandled_effects: Vec<UnhandledEffect>,
}

fn is_length(unit: &arc_syntax::Unit) -> bool {
    unit.dims == LENGTH_DIMS
}

fn count_expr_magic_lengths(expr: &Expr) -> usize {
    match &expr.kind {
        ExprKind::Number {
            unit: Some(unit), ..
        } => usize::from(is_length(unit)),
        ExprKind::Number { unit: None, .. }
        | ExprKind::Text(_)
        | ExprKind::Flag(_)
        | ExprKind::None
        | ExprKind::Path(_)
        | ExprKind::Hole => 0,
        ExprKind::List(items) | ExprKind::Call { args: items, .. } => {
            items.iter().map(count_expr_magic_lengths).sum()
        }
        ExprKind::Record { fields, .. } => fields.iter().map(count_field_magic_lengths).sum(),
        ExprKind::Spread { items, .. } => items
            .iter()
            .map(|item| match item {
                RecordItem::Spread(inner) => count_expr_magic_lengths(inner),
                RecordItem::Field(field) => count_field_magic_lengths(field),
            })
            .sum(),
        ExprKind::Negate(inner)
        | ExprKind::Not(inner)
        | ExprKind::Convert { value: inner, .. }
        | ExprKind::HolePick { domain: inner } => count_expr_magic_lengths(inner),
        ExprKind::Binary(_, left, right)
        | ExprKind::Coalesce(left, right)
        | ExprKind::In {
            value: left,
            target: right,
        }
        | ExprKind::With {
            scope: left,
            body: right,
        } => count_expr_magic_lengths(left) + count_expr_magic_lengths(right),
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            ..
        } => {
            count_expr_magic_lengths(nominal)
                + count_expr_magic_lengths(upper)
                + count_expr_magic_lengths(lower)
        }
        ExprKind::Comp { body, clauses } => {
            let clause_sum: usize = clauses.iter().map(count_clause_magic_lengths).sum();
            count_expr_magic_lengths(body) + clause_sum
        }
        ExprKind::Range { start, end, .. } => {
            start.as_deref().map_or(0, count_expr_magic_lengths)
                + end.as_deref().map_or(0, count_expr_magic_lengths)
        }
        ExprKind::Match { value, arms } => {
            let arm_sum: usize = arms.iter().map(count_arm_magic_lengths).sum();
            count_expr_magic_lengths(value) + arm_sum
        }
        ExprKind::Approx {
            left, right, tol, ..
        } => {
            count_expr_magic_lengths(left)
                + count_expr_magic_lengths(right)
                + count_expr_magic_lengths(tol)
        }
        ExprKind::Anchor(_) => 0,
        ExprKind::Where { body, bindings } => {
            count_expr_magic_lengths(body)
                + bindings
                    .iter()
                    .map(|field| count_expr_magic_lengths(&field.value))
                    .sum::<usize>()
        }
    }
}

fn count_field_magic_lengths(field: &Field) -> usize {
    if field.origin.is_some() {
        return 0;
    }
    count_expr_magic_lengths(&field.value)
}

fn count_clause_magic_lengths(clause: &CompClause) -> usize {
    count_expr_magic_lengths(&clause.iter)
        + clause
            .guards
            .iter()
            .map(count_expr_magic_lengths)
            .sum::<usize>()
}

fn count_pattern_magic_lengths(pattern: &Pattern) -> usize {
    match pattern {
        Pattern::Wild => 0,
        Pattern::Value(expr) => count_expr_magic_lengths(expr),
        Pattern::Range { start, end, .. } => {
            start.as_ref().map_or(0, count_expr_magic_lengths)
                + end.as_ref().map_or(0, count_expr_magic_lengths)
        }
    }
}

fn count_arm_magic_lengths(arm: &MatchArm) -> usize {
    arm.patterns
        .iter()
        .map(count_pattern_magic_lengths)
        .sum::<usize>()
        + count_expr_magic_lengths(&arm.body)
}

fn line_number(line_starts: &[usize], offset: usize) -> usize {
    match line_starts.binary_search(&offset) {
        Ok(idx) => idx,
        Err(idx) => idx.saturating_sub(1),
    }
}

fn scan_tokens(source: &Source, report: &mut AuditReport) {
    let mut line_starts = vec![0_usize];
    for (idx, byte) in source.text.bytes().enumerate() {
        if byte == b'\n' {
            line_starts.push(idx + 1);
        }
    }
    for line in source.text.lines() {
        let len = line.chars().count();
        if len > report.max_line_len {
            report.max_line_len = len;
        }
        if len > 120 {
            report.lines_gt_120 += 1;
        }
    }
    let (tokens, _) = lex(source);
    let mut code_lines = BTreeSet::new();
    let mut comment_lines = BTreeSet::new();
    for token in tokens {
        match token.kind {
            TokenKind::Newline | TokenKind::End => {}
            TokenKind::Comment => {
                comment_lines.insert(line_number(&line_starts, token.span.start));
            }
            TokenKind::Number {
                unit: Some(ref unit),
                ..
            } => {
                code_lines.insert(line_number(&line_starts, token.span.start));
                if unit.name == "mm" {
                    report.mm_token_count += 1;
                }
            }
            TokenKind::Word(ref word) => {
                code_lines.insert(line_number(&line_starts, token.span.start));
                if word == "mm" {
                    report.mm_token_count += 1;
                }
            }
            _ => {
                code_lines.insert(line_number(&line_starts, token.span.start));
            }
        }
    }
    let pure_comments = comment_lines.difference(&code_lines).count();
    report.code_loc += code_lines.len();
    report.comment_lines += pure_comments;
}

fn scan_lint(file_path: &Path, source: &Source, report: &mut AuditReport) {
    let name = source.name.clone();
    let text = source.text.clone();
    let (lib, _) = Library::open(&name, &|req| {
        if let Some(parsed) = arc_design::bundled_parsed(req) {
            return Some(parsed);
        }
        if req == name {
            return Some(arc_design::Parsed::new(req, text.clone()));
        }
        let req_path = Path::new(req);
        if req_path.exists() {
            return std::fs::read_to_string(req_path)
                .ok()
                .map(|body| arc_design::Parsed::new(req, body));
        }
        file_path
            .parent()
            .map(|dir| dir.join(req))
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|body| arc_design::Parsed::new(req, body))
    });
    for finding in lint_library(&lib) {
        match finding.severity {
            Severity::Warning => report.lint_warnings += 1,
            Severity::Error => report.lint_errors += 1,
        }
        report.lint_findings.push(finding);
    }
}

fn scan_ast(file_path: &Path, source: &Source, report: &mut AuditReport) {
    let (parsed, _) = parse(source);
    for part in &parsed.parts {
        report.parts_total += 1;
        for member in &part.members {
            match member {
                Member::In(input) => {
                    report.inputs_total += 1;
                    if input.origin.is_some() {
                        report.provenance_tagged += 1;
                    }
                }
                Member::Let(_) => {}
                Member::Set(field) | Member::Seal(field) => {
                    report.magic_length_literals += count_field_magic_lengths(field);
                }
                Member::Join(join) => {
                    report.join_count += 1;
                    for field in &join.fields {
                        report.magic_length_literals += count_field_magic_lengths(field);
                    }
                }
                Member::Check { test, .. } => {
                    report.checks_total += 1;
                    report.magic_length_literals += count_expr_magic_lengths(test);
                }
                Member::When { cond, .. } => {
                    report.magic_length_literals += count_expr_magic_lengths(cond);
                }
            }
        }
    }
    scan_lint(file_path, source, report);
    let effect_report = discharge_file(source, &parsed);
    report.effects_inferred += effect_report.inferred.len();
    report.effects_discharged += effect_report.discharged.len();
    report.effects_unhandled += effect_report.unhandled.len();
    report.unhandled_effects.extend(effect_report.unhandled);
}

fn skip_dir(path: &Path) -> bool {
    matches!(
        path.file_name().and_then(|name| name.to_str()),
        Some(".git" | "target" | "node_modules")
    )
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|err| format!("read dir {}: {err}\n", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| format!("read entry {}: {err}\n", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            if !skip_dir(&path) {
                collect_files(&path, out)?;
            }
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) == Some("arcl") {
            out.push(path);
        }
    }
    Ok(())
}

pub(crate) fn compute(target: &str) -> Result<AuditReport, String> {
    let path = Path::new(target);
    if !path.exists() {
        return Err(format!("path not found: {target}\n"));
    }
    let mut files = Vec::new();
    if path.is_file() {
        if path.extension().and_then(|ext| ext.to_str()) != Some("arcl") {
            return Err(format!("`{target}` is not a .arcl file or folder\n"));
        }
        files.push(path.to_path_buf());
    } else if path.is_dir() {
        collect_files(path, &mut files)?;
    } else {
        return Err(format!("`{target}` is not a .arcl file or folder\n"));
    }
    files.sort();
    let mut report = AuditReport {
        path: target.to_owned(),
        files: files.len(),
        code_loc: 0,
        comment_lines: 0,
        max_line_len: 0,
        lines_gt_120: 0,
        inputs_total: 0,
        provenance_tagged: 0,
        provenance_pct: 100.0,
        parts_total: 0,
        checks_total: 0,
        check_density: 0.0,
        magic_length_literals: 0,
        join_count: 0,
        mm_token_count: 0,
        lint_warnings: 0,
        lint_errors: 0,
        lint_findings: Vec::new(),
        effects_inferred: 0,
        effects_discharged: 0,
        effects_unhandled: 0,
        unhandled_effects: Vec::new(),
    };
    for file in files {
        let text = std::fs::read_to_string(&file)
            .map_err(|err| format!("read {}: {err}\n", file.display()))?;
        let name = file.to_string_lossy().replace('\\', "/");
        let source = Source::new(name, text);
        scan_tokens(&source, &mut report);
        scan_ast(&file, &source, &mut report);
    }
    if report.inputs_total > 0 {
        let tagged = u32::try_from(report.provenance_tagged).unwrap_or(u32::MAX);
        let total = u32::try_from(report.inputs_total).unwrap_or(u32::MAX);
        report.provenance_pct = (f64::from(tagged) / f64::from(total)) * 100.0;
    }
    if report.parts_total > 0 {
        let checks = u32::try_from(report.checks_total).unwrap_or(u32::MAX);
        let parts = u32::try_from(report.parts_total).unwrap_or(u32::MAX);
        report.check_density = f64::from(checks) / f64::from(parts);
    }
    Ok(report)
}

pub(crate) fn format_text(report: &AuditReport) -> String {
    let mut out = String::new();
    out.line(format_args!("audit: {}", report.path));
    out.line(format_args!("{:<24} {}", "metric", "value"));
    out.line(format_args!("{:<24} {}", "files", report.files));
    out.line(format_args!("{:<24} {}", "code_loc", report.code_loc));
    out.line(format_args!(
        "{:<24} {}",
        "comment_lines", report.comment_lines
    ));
    out.line(format_args!(
        "{:<24} {}",
        "max_line_len", report.max_line_len
    ));
    out.line(format_args!(
        "{:<24} {}",
        "lines_gt_120", report.lines_gt_120
    ));
    out.line(format_args!(
        "{:<24} {}",
        "inputs_total", report.inputs_total
    ));
    out.line(format_args!(
        "{:<24} {}",
        "provenance_tagged", report.provenance_tagged
    ));
    out.line(format_args!(
        "{:<24} {:.1}%",
        "provenance_pct", report.provenance_pct
    ));
    out.line(format_args!("{:<24} {}", "parts_total", report.parts_total));
    out.line(format_args!(
        "{:<24} {}",
        "checks_total", report.checks_total
    ));
    out.line(format_args!(
        "{:<24} {:.2}",
        "check_density", report.check_density
    ));
    out.line(format_args!(
        "{:<24} {}",
        "magic_length_literals", report.magic_length_literals
    ));
    out.line(format_args!("{:<24} {}", "join_count", report.join_count));
    out.line(format_args!(
        "{:<24} {}",
        "mm_token_count", report.mm_token_count
    ));
    out.line(format_args!(
        "{:<24} {}",
        "lint_warnings", report.lint_warnings
    ));
    out.line(format_args!("{:<24} {}", "lint_errors", report.lint_errors));
    out.line(format_args!(
        "{:<24} {}",
        "effects_inferred", report.effects_inferred
    ));
    out.line(format_args!(
        "{:<24} {}",
        "effects_discharged", report.effects_discharged
    ));
    out.line(format_args!(
        "{:<24} {}",
        "effects_unhandled", report.effects_unhandled
    ));
    for finding in &report.lint_findings {
        let level = match finding.severity {
            Severity::Warning => "warn",
            Severity::Error => "error",
        };
        out.line(format_args!(
            "{level} [{}] {}:{} {}: {} ({})",
            finding.code.as_str(),
            finding.file,
            finding.line,
            finding.at,
            finding.message,
            finding.fix
        ));
    }
    for effect in &report.unhandled_effects {
        out.line(format_args!(
            "effect [{}] {}:{} {}: {} ({})",
            effect.effect.as_str(),
            effect.provenance.file,
            effect.provenance.line,
            effect.part,
            effect.message,
            effect.fix
        ));
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Text,
    Json,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gate {
    Normal,
    Strict,
}

pub(crate) fn run_with_policy(path: &str, format: Format, gate: Gate) -> Outcome {
    let report = compute(path)?;
    let pass = gate != Gate::Strict || (report.lint_warnings == 0 && report.lint_errors == 0);
    match format {
        Format::Json => {
            let mut out =
                serde_json::to_string_pretty(&report).map_err(|err| format!("{err}\n"))?;
            out.push('\n');
            Ok((out, pass))
        }
        Format::Text => Ok((format_text(&report), pass)),
    }
}

#[cfg(test)]
#[path = "audit.test.rs"]
mod tests;
