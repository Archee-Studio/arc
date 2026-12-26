use arc_syntax::Lines as _;
use serde::Serialize;

use super::cascade;
use super::headroom::RankedMargin;
use arc_prove::{M6Summary, ProofSummary};

const MAX_LINES: usize = 18;
const TOP_HEADROOM: usize = 3;

#[derive(Clone, Debug, Serialize)]
pub(crate) struct BriefReport {
    pub(crate) pass: bool,
    pub(crate) status: &'static str,
    pub(crate) file: String,
    pub(crate) bodies: usize,
    pub(crate) checks_passed: usize,
    pub(crate) checks_total: usize,
    pub(crate) rules_passed: usize,
    pub(crate) rules_total: usize,
    pub(crate) clashes: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) top_escape: Option<String>,
    pub(crate) headroom: Vec<RankedMargin>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) m6: Option<M6Summary>,
    pub(crate) proofs_proved: usize,
    pub(crate) proofs_total: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) next_fix: Option<String>,
    #[serde(skip_serializing_if = "cascade::is_zero")]
    pub(crate) suppressed_cascades: usize,
}

impl BriefReport {
    #[must_use]
    pub(crate) fn with_proofs(mut self, proofs: &[ProofSummary], m6: Option<&M6Summary>) -> Self {
        self.proofs_total = proofs.len();
        self.proofs_proved = proofs.iter().filter(|p| p.status == "proved").count();
        self.m6 = m6.cloned();
        self.headroom.truncate(TOP_HEADROOM);
        self
    }

    pub(crate) fn format_text(&self) -> String {
        let mut lines: Vec<String> = Vec::with_capacity(MAX_LINES);
        let clash_part = match (&self.top_escape, self.clashes) {
            (Some(hint), n) if n > 0 => format!("clashes {n} ({hint})"),
            (_, n) => format!("clashes {n}"),
        };
        let m6_part = self.m6.as_ref().map_or_else(
            || "m6 -".to_owned(),
            |m| {
                format!(
                    "m6 {}/{}/{}/{}",
                    m.balloon_overlaps, m.text_overlaps, m.frame_touches, m.duplicate_overprints
                )
            },
        );
        lines.push(format!(
            "{} | checks {}/{} | {clash_part} | rules {}/{} | {m6_part} | proofs {}/{}",
            self.status,
            self.checks_passed,
            self.checks_total,
            self.rules_passed,
            self.rules_total,
            self.proofs_proved,
            self.proofs_total
        ));
        lines.push(format!("file: {} ({} bodies)", self.file, self.bodies));
        if !self.headroom.is_empty() {
            lines.push("headroom:".to_owned());
            for row in self.headroom.iter().take(TOP_HEADROOM) {
                lines.push(format!(
                    "  {}. {:>6} {}: {} {} {} ({})",
                    row.rank,
                    format!("+{:.1}%", row.margin_pct),
                    row.path,
                    row.lhs,
                    row.op,
                    row.rhs,
                    row.delta_text
                ));
            }
        }
        if self.suppressed_cascades > 0 {
            lines.push(format!(
                "cascades: +{} downstream echoes suppressed (pass --all-errors to expand)",
                self.suppressed_cascades
            ));
        }
        if let Some(fix) = &self.next_fix {
            let single = fix.lines().next().unwrap_or(fix.as_str()).trim();
            lines.push(format!("next: {single}"));
        }
        lines.truncate(MAX_LINES);
        let mut out = String::new();
        for line in lines {
            out.line(format_args!("{line}"));
        }
        out
    }

    pub(crate) fn format_json(&self) -> Result<String, String> {
        let mut out = serde_json::to_string_pretty(self).map_err(|err| format!("{err}\n"))?;
        out.push('\n');
        Ok(out)
    }
}

pub(crate) struct SingleBrief<'a> {
    pub(crate) file: &'a str,
    pub(crate) pass: bool,
    pub(crate) bodies: usize,
    pub(crate) design: &'a arc_design::Design,
    pub(crate) verdicts: &'a [arc_rules::Verdict],
    pub(crate) clashes: &'a [crate::body::clash::Clash],
    pub(crate) proofs: &'a [ProofSummary],
    pub(crate) m6: Option<&'a M6Summary>,
    pub(crate) next_fix: Option<String>,
    pub(crate) suppressed: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Format {
    Text,
    Json,
}

pub(crate) fn render_single(input: SingleBrief<'_>, format: Format) -> Result<String, String> {
    let top_escape = input
        .clashes
        .first()
        .map(|c| c.escape_hint().unwrap_or_else(|| c.fix()).to_owned());
    let report = BriefReport {
        pass: input.pass,
        status: if input.pass { "PASS" } else { "FAIL" },
        file: input.file.to_owned(),
        bodies: input.bodies,
        checks_passed: input.design.checks.iter().filter(|c| c.pass).count(),
        checks_total: input.design.checks.len(),
        rules_passed: input.verdicts.iter().filter(|v| v.pass).count(),
        rules_total: input.verdicts.len(),
        clashes: input.clashes.len(),
        top_escape,
        headroom: super::headroom::rank(input.design, input.verdicts, TOP_HEADROOM),
        m6: None,
        proofs_proved: 0,
        proofs_total: 0,
        next_fix: input.next_fix,
        suppressed_cascades: input.suppressed,
    }
    .with_proofs(input.proofs, input.m6);
    match format {
        Format::Json => report.format_json(),
        Format::Text => Ok(report.format_text()),
    }
}

pub(crate) struct FolderBrief<'a> {
    pub(crate) path: &'a str,
    pub(crate) pass: bool,
    pub(crate) found: &'a crate::Checked,
    pub(crate) suppressed: usize,
}

pub(crate) fn render_folder(input: FolderBrief<'_>, format: Format) -> Result<String, String> {
    let FolderBrief {
        path,
        pass,
        found,
        suppressed,
    } = input;
    let mut checks_total = 0_usize;
    let mut checks_passed = 0_usize;
    let mut bodies = 0_usize;
    let mut margins: Vec<RankedMargin> = Vec::new();
    for design in found.designs.values() {
        checks_total += design.checks.len();
        checks_passed += design.checks.iter().filter(|c| c.pass).count();
        bodies += design.root.walk().filter(|n| n.solid && !n.cut).count();
        margins.extend(super::headroom::rank(design, &[], TOP_HEADROOM));
    }
    margins.sort_by(|a, b| {
        a.margin_pct
            .total_cmp(&b.margin_pct)
            .then_with(|| a.delta.total_cmp(&b.delta))
            .then_with(|| a.path.cmp(&b.path))
    });
    margins.truncate(TOP_HEADROOM);
    for (idx, row) in margins.iter_mut().enumerate() {
        row.rank = idx + 1;
    }
    let rules_total = found.rules.values().flatten().count();
    let rules_passed = found.rules.values().flatten().filter(|v| v.pass).count();
    let clashes = found
        .problems
        .iter()
        .filter(|p| p.cause == crate::folder::record::Cause::Clash)
        .count();
    let top_escape = found
        .problems
        .iter()
        .find(|p| p.cause == crate::folder::record::Cause::Clash)
        .map(|p| p.fix.clone());
    let next_fix = (!pass)
        .then(|| found.problems.first().map(|p| p.fix.clone()))
        .flatten();
    let report = BriefReport {
        pass,
        status: if pass { "PASS" } else { "FAIL" },
        file: path.to_owned(),
        bodies,
        checks_passed,
        checks_total,
        rules_passed,
        rules_total,
        clashes,
        top_escape,
        headroom: margins,
        m6: None,
        proofs_proved: 0,
        proofs_total: 0,
        next_fix,
        suppressed_cascades: suppressed,
    };
    match format {
        Format::Json => report.format_json(),
        Format::Text => Ok(report.format_text()),
    }
}

#[cfg(test)]
#[path = "brief.test.rs"]
mod tests;
