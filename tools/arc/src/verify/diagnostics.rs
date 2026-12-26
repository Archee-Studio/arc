use std::collections::BTreeSet;

use arc_design::Library;
use arc_syntax::{MachineFix, Report, classify_code, classify_note, extract_chain, lookup_code};
use serde::Serialize;

use crate::ask::note::Note;
use crate::body::clash::Clash;
use crate::folder::find::Broken;
use crate::folder::record::{Cause, Problem};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct DiagnosticEntry {
    pub(crate) code: &'static str,
    pub(crate) severity: &'static str,
    pub(crate) category: &'static str,
    pub(crate) file: String,
    pub(crate) line: usize,
    pub(crate) column: usize,
    pub(crate) at: String,
    pub(crate) message: String,
    pub(crate) fix: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) chain: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) fixes: Vec<MachineFix>,
}

#[derive(Serialize)]
pub(crate) struct DiagnosticsOutput {
    pub(crate) version: u8,
    pub(crate) pass: bool,
    pub(crate) error_count: usize,
    pub(crate) warning_count: usize,
    pub(crate) diagnostics: Vec<DiagnosticEntry>,
}

fn category_of(code: &'static str) -> &'static str {
    lookup_code(code).map_or("general", |entry| entry.category)
}

fn problem_code(problem: &Problem) -> &'static str {
    if let Some(code) = classify_code(&problem.message) {
        return code;
    }
    match problem.cause {
        Cause::Text => "E0101",
        Cause::Check => "E0501",
        Cause::Rule => "E0503",
        Cause::Clash => "E0403",
        Cause::Miss => "E0404",
        Cause::Engine => "E0303",
        Cause::Assembly => "E0405",
        Cause::Strength => "E0504",
    }
}

fn from_problem(problem: &Problem, clash_fixes: &[MachineFix]) -> DiagnosticEntry {
    let code = problem_code(problem);
    let mut fixes = Vec::new();
    if code == "E0403" {
        let needle = format!("`{}`", problem.at);
        fixes.extend(
            clash_fixes
                .iter()
                .filter(|f| f.title.contains(&needle))
                .cloned(),
        );
    }
    DiagnosticEntry {
        code,
        severity: "error",
        category: category_of(code),
        file: problem.file.clone(),
        line: problem.line,
        column: 1,
        at: problem.at.clone(),
        message: problem.message.clone(),
        fix: problem.fix.clone(),
        chain: extract_chain(&problem.message),
        fixes,
    }
}

fn from_note(note: &Note) -> DiagnosticEntry {
    let code = classify_note(&note.message);
    DiagnosticEntry {
        code,
        severity: "warning",
        category: category_of(code),
        file: note.file.clone(),
        line: note.line,
        column: 1,
        at: note.at.clone(),
        message: note.message.clone(),
        fix: note.fix.to_owned(),
        chain: Vec::new(),
        fixes: Vec::new(),
    }
}

fn from_report(report: &Report) -> DiagnosticEntry {
    let code = report
        .code
        .or_else(|| classify_code(&report.message))
        .unwrap_or("E0101");
    let chain = if report.chain.is_empty() {
        extract_chain(&report.message)
    } else {
        report.chain.clone()
    };
    DiagnosticEntry {
        code,
        severity: "error",
        category: category_of(code),
        file: report.file.clone(),
        line: report.line,
        column: report.column,
        at: report.text.trim().to_owned(),
        message: report.message.clone(),
        fix: report.fix.clone(),
        chain,
        fixes: report.fixes.clone(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Pass,
    Fail,
}

fn finish(outcome: Outcome, raw: Vec<DiagnosticEntry>) -> Result<String, String> {
    let mut seen: BTreeSet<(&str, String, usize, usize, String)> = BTreeSet::new();
    let mut deduped = Vec::with_capacity(raw.len());
    for entry in raw {
        let key = (
            entry.code,
            entry.file.clone(),
            entry.line,
            entry.column,
            entry.message.clone(),
        );
        if seen.insert(key) {
            deduped.push(entry);
        }
    }
    deduped.sort_by(|a, b| {
        let ra = u8::from(a.severity != "error");
        let rb = u8::from(b.severity != "error");
        (ra, &a.file, a.line, a.column, a.code, &a.at, &a.message)
            .cmp(&(rb, &b.file, b.line, b.column, b.code, &b.at, &b.message))
    });
    let error_count = deduped.iter().filter(|d| d.severity == "error").count();
    let warning_count = deduped.len().saturating_sub(error_count);
    let output = DiagnosticsOutput {
        version: 1,
        pass: outcome == Outcome::Pass,
        error_count,
        warning_count,
        diagnostics: deduped,
    };
    let text = serde_json::to_string_pretty(&output).map_err(|err| format!("{err}\n"))?;
    Ok(format!("{text}\n"))
}

pub(crate) fn render(
    outcome: Outcome,
    problems: &[Problem],
    notes: &[Note],
) -> Result<String, String> {
    render_with_context(outcome, problems, notes, None, &[])
}

pub(crate) fn render_with_context(
    outcome: Outcome,
    problems: &[Problem],
    notes: &[Note],
    library: Option<&Library>,
    clashes: &[Clash],
) -> Result<String, String> {
    let clash_fixes = library
        .map(|lib| super::clash_fix::fixes_for_clashes(lib, clashes))
        .unwrap_or_default();
    let mut entries = Vec::with_capacity(problems.len() + notes.len());
    entries.extend(problems.iter().map(|p| from_problem(p, &clash_fixes)));
    entries.extend(notes.iter().map(from_note));
    finish(outcome, entries)
}

pub(crate) fn strip_i18n(policy: crate::verify::Policy, notes: &mut Vec<Note>) {
    if policy.no_i18n_warn {
        notes.retain(|note| !crate::ask::note::is_i18n(note));
    }
}

pub(crate) fn render_if(
    policy: crate::verify::Policy,
    outcome: Outcome,
    problems: &[Problem],
    notes: &[Note],
) -> Result<Option<String>, String> {
    if policy.diagnostics {
        render(outcome, problems, notes).map(Some)
    } else {
        Ok(None)
    }
}

pub(crate) fn render_broken(broken: Broken, file: &str) -> Result<String, String> {
    let entries = match broken {
        Broken::Text(reports) => reports.iter().map(from_report).collect(),
        Broken::Plain(message) => {
            let trimmed = message.trim().to_owned();
            let code = classify_code(&trimmed).unwrap_or("E0101");
            vec![DiagnosticEntry {
                code,
                severity: "error",
                category: category_of(code),
                file: file.to_owned(),
                line: 1,
                column: 1,
                at: String::new(),
                message: trimmed.clone(),
                fix: "check the path and the command".to_owned(),
                chain: extract_chain(&trimmed),
                fixes: Vec::new(),
            }]
        }
    };
    finish(Outcome::Fail, entries)
}

#[cfg(test)]
#[path = "diagnostics.test.rs"]
mod tests;
