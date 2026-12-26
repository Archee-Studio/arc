use std::cmp::Ordering;

use crate::error::AnalyzeError;
use crate::finding::{Finding, RuleId};
use crate::part::Part;
use crate::profile::{Process, Profile};
use crate::rules::{
    DraftAngle, HoleDepthRatio, InternalFillet, Rule, SheetBendRadius, Undercut, WallThickness,
};

const fn applies(process: Process, rule: RuleId) -> bool {
    match rule {
        RuleId::WallThickness => true,
        RuleId::InternalFillet | RuleId::HoleDepthRatio => !matches!(process, Process::Printing),
        RuleId::DraftAngle | RuleId::Undercut => {
            matches!(process, Process::InjectionMoulding | Process::DieCasting)
        }
        RuleId::SheetBendRadius => matches!(process, Process::SheetMetal),
    }
}

pub fn analyze(part: &Part, profile: &Profile) -> Result<Vec<Finding>, AnalyzeError> {
    for rule in RuleId::ALL {
        let value = profile.thresholds.for_rule(rule);
        if !value.is_finite() || value < 0.0 {
            return Err(AnalyzeError::Threshold { rule, value });
        }
    }
    part.validate()?;
    let thresholds = profile.thresholds;
    let mut findings = Vec::with_capacity(RuleId::ALL.len());
    if applies(profile.process, RuleId::WallThickness) {
        collect(
            &WallThickness::new(thresholds.min_wall_mm),
            part,
            &mut findings,
        )?;
    }
    if applies(profile.process, RuleId::InternalFillet) {
        collect(
            &InternalFillet::new(thresholds.min_internal_fillet_mm),
            part,
            &mut findings,
        )?;
    }
    if applies(profile.process, RuleId::HoleDepthRatio) {
        collect(
            &HoleDepthRatio::new(thresholds.max_hole_depth_ratio),
            part,
            &mut findings,
        )?;
    }
    if applies(profile.process, RuleId::DraftAngle) {
        collect(
            &DraftAngle::new(thresholds.min_draft_deg),
            part,
            &mut findings,
        )?;
    }
    if applies(profile.process, RuleId::Undercut) {
        collect(
            &Undercut::new(thresholds.max_undercut_area_mm2),
            part,
            &mut findings,
        )?;
    }
    if applies(profile.process, RuleId::SheetBendRadius) {
        collect(
            &SheetBendRadius::new(thresholds.min_bend_radius_ratio),
            part,
            &mut findings,
        )?;
    }
    findings.sort_by(compare);
    Ok(findings)
}

fn collect<R: Rule>(
    rule: &R,
    part: &Part,
    findings: &mut Vec<Finding>,
) -> Result<(), AnalyzeError> {
    if let Some(finding) = rule.evaluate(part)? {
        findings.push(finding);
    }
    Ok(())
}

fn compare(left: &Finding, right: &Finding) -> Ordering {
    left.rule
        .cmp(&right.rule)
        .then_with(|| left.location.cmp(&right.location))
        .then_with(|| left.measured.total_cmp(&right.measured))
        .then_with(|| left.detail.cmp(&right.detail))
}

#[cfg(test)]
#[path = "analyze.test.rs"]
mod tests;
