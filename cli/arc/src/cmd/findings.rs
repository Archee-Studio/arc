use std::fmt::Write as _;

use arc_compiler::lint::{
    LintConfig, LintReport, LintRuleId, RatchetBudget, compare_ratchet, lint_named_file,
    pin_norm_edition, settle_assumption,
};
use arc_compiler::syntax::{format_file, parse};
use arc_sys::fs::Fs;
use arc_sys::io::Severity;

use crate::args::{FixArgs, GlobalOpts};
use crate::error::DriveError;
use crate::files::read_utf8;
use crate::render::{OutputFormat, json_escape, severity_label};

#[derive(Default)]
pub(crate) struct Findings {
    pub errors: usize,
    pub warnings: usize,
    pub json: Vec<String>,
    counts: [usize; 7],
    last: Option<LintReport>,
}

impl Findings {
    pub(crate) fn add(
        &mut self,
        file: &str,
        source: &str,
        cfg: &LintConfig,
        global: &GlobalOpts,
        out: &mut String,
        errs: &mut String,
    ) -> LintReport {
        let report = lint_named_file(file, source, cfg);
        self.errors = self
            .errors
            .saturating_add(report.error_count)
            .saturating_add(report.parse_error_count);
        self.warnings = self.warnings.saturating_add(report.warning_count);
        for (slot, src) in self.counts.iter_mut().zip(report.counts.iter()) {
            *slot = slot.saturating_add(*src);
        }
        for finding in &report.findings {
            let severity = finding.diagnostic.severity;
            let label = severity_label(severity);
            if global.format == OutputFormat::Json {
                let (line, col) = finding.diagnostic.span.as_ref().map_or((0, 0), |s| (s.line, s.col));
                self.json.push(format!(
                    "{{\"file\":{},\"line\":{line},\"col\":{col},\"rule\":{},\"severity\":{},\"message\":{}}}",
                    json_escape(file),
                    json_escape(finding.rule.code()),
                    json_escape(label),
                    json_escape(&finding.diagnostic.message)
                ));
            }
            let text = format!("{file}: {label}[{}]: {}", finding.rule.code(), finding.diagnostic.message);
            if severity == Severity::Error {
                let _w = writeln!(errs, "{text}");
            } else if global.format != OutputFormat::Json && !global.quiet {
                let _w = writeln!(out, "{text}");
            }
        }
        self.last = Some(report.clone());
        report
    }

    pub(crate) fn within(&self, fs: &dyn Fs, ratchet_path: &str) -> Result<bool, DriveError> {
        let budget = parse_ratchet_budget(&read_utf8(fs, ratchet_path)?)?;
        let mut combined = self.last.clone().unwrap_or_default();
        combined.counts = self.counts;
        combined.error_count = self.errors;
        combined.warning_count = self.warnings;
        Ok(compare_ratchet(&budget, &RatchetBudget::from_report(&combined)).is_pass())
    }
}

fn parse_ratchet_budget(raw: &str) -> Result<RatchetBudget, DriveError> {
    let mut budget = RatchetBudget::zero();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            return Err(DriveError::Usage(format!("invalid ratchet line `{trimmed}`")));
        };
        let count = v.trim().parse::<usize>().map_err(|err| {
            DriveError::Usage(format!("invalid ratchet value `{v}`: {err}"))
        })?;
        let key = k.trim();
        if key == "errors" {
            budget.total_errors = count;
        } else if key == "warnings" {
            budget.total_warnings = count;
        } else {
            budget = budget.with_rule_count(LintRuleId::from_code(key)?, count);
        }
    }
    Ok(budget)
}

fn missing(needs: &str) -> DriveError {
    DriveError::Usage(format!("`arc check --fix` needs {needs}"))
}

pub(crate) struct Fixed {
    pub text: String,
    pub json: Vec<String>,
}

pub(crate) fn apply_fixes(
    fs: &mut dyn Fs,
    files: &[String],
    fix: &FixArgs,
) -> Result<Fixed, DriveError> {
    let pin = [&fix.body, &fix.code, &fix.edition];
    let settle = [&fix.binding, &fix.origin];
    let pin_asked = pin.iter().any(|v| v.is_some());
    let settle_asked = settle.iter().any(|v| v.is_some());
    let mut done = Fixed { text: String::new(), json: Vec::new() };
    for file in files {
        let mut source = read_utf8(fs, file)?;
        let mut passes = Vec::new();
        if !pin_asked && !settle_asked {
            let parsed = parse(&source);
            if parsed.errors.is_empty() {
                let neat = format_file(&parsed.file);
                passes.push(("format", usize::from(neat != source)));
                source = neat;
            }
        }
        if pin_asked {
            let (Some(body), Some(code), Some(edition)) = (&fix.body, &fix.code, &fix.edition) else {
                return Err(missing("--body, --code and --edition together"));
            };
            let res = pin_norm_edition(&source, body, code, edition)?;
            passes.push(("pin-norm", res.edit_count));
            source = res.rewritten;
        }
        if settle_asked {
            let (Some(binding), Some(origin)) = (&fix.binding, &fix.origin) else {
                return Err(missing("--binding and --origin together"));
            };
            let res = settle_assumption(&source, binding, origin)?;
            passes.push(("settle-assumption", res.edit_count));
            source = res.rewritten;
        }
        let apply = !fix.dry_run && passes.iter().any(|(_, n)| *n > 0);
        if apply {
            fs.write_atomic(file, source.as_bytes())?;
        }
        for (pass, edits) in passes {
            let changed = edits > 0;
            let applied = apply && changed;
            let _w = writeln!(
                &mut done.text,
                "fix {pass} {file}: {edits} edit(s), changed={changed}, applied={applied}"
            );
            done.json.push(format!(
                "{{\"pass\":{},\"file\":{},\"edits\":{edits},\"changed\":{changed},\"applied\":{applied}}}",
                json_escape(pass),
                json_escape(file),
            ));
        }
    }
    Ok(done)
}
