use std::cmp::Ordering;

use arc_design::Design;
use arc_rules::CompiledRules;
use arc_solid::Body;
use arc_syntax::{Lines as _, Unit};
use serde::Serialize;

use crate::body::clash::{broadphase, declared, excused, met};
use crate::body::mate::Threads;
use crate::folder::find::Broken;
use crate::show::weigh::mass;
use crate::tune::params::format_quantity;
use crate::verify::judged;

const ALLOWED: f64 = 0.05;
const TOP_SHOWN: usize = 5;

#[derive(Clone, Serialize)]
struct FeasibleRange {
    min: f64,
    max: f64,
    min_display: String,
    max_display: String,
}

#[derive(Clone, Serialize)]
struct CandidateSummary {
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<f64>,
    display: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    mass_kg: Option<f64>,
    checks_passed: usize,
    clashes: usize,
}

#[derive(Clone, Serialize)]
struct NearMiss {
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<f64>,
    display: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    mass_kg: Option<f64>,
    failed_checks: Vec<String>,
    failed_rules: Vec<String>,
    clashes: usize,
}

#[derive(Serialize)]
pub(super) struct SolveReport {
    pub(super) pass: bool,
    param: String,
    passing_count: usize,
    total_checked: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    feasible_range: Option<FeasibleRange>,
    #[serde(skip_serializing_if = "Option::is_none")]
    best: Option<CandidateSummary>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    top: Vec<CandidateSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    near_miss: Option<NearMiss>,
}

pub(super) struct EvalRow {
    pub(super) index: usize,
    value: Option<f64>,
    display: String,
    mass_kg: Option<f64>,
    checks_passed: usize,
    failed_checks: Vec<String>,
    failed_rules: Vec<String>,
    clashes: usize,
}

impl EvalRow {
    fn passed(&self) -> bool {
        self.failed_checks.is_empty() && self.failed_rules.is_empty() && self.clashes == 0
    }

    fn fault_count(&self) -> usize {
        self.failed_checks.len() + self.failed_rules.len() + self.clashes
    }

    fn summary(&self) -> CandidateSummary {
        CandidateSummary {
            value: self.value,
            display: self.display.clone(),
            mass_kg: self.mass_kg,
            checks_passed: self.checks_passed,
            clashes: self.clashes,
        }
    }

    fn near_miss(&self) -> NearMiss {
        NearMiss {
            value: self.value,
            display: self.display.clone(),
            mass_kg: self.mass_kg,
            failed_checks: self.failed_checks.clone(),
            failed_rules: self.failed_rules.clone(),
            clashes: self.clashes,
        }
    }
}

fn count_clashes(design: &Design, bodies: &[Body]) -> usize {
    let threads = Threads::of(design);
    let pairs = broadphase(bodies, ALLOWED);
    pairs
        .into_iter()
        .filter(|&(ai, bi)| {
            let (Some(a), Some(b)) = (bodies.get(ai), bodies.get(bi)) else {
                return false;
            };
            if declared(design, &a.path, &b.path) {
                return false;
            }
            met(a, b, &threads).is_some() && !excused(a, b, &design.meets, &threads)
        })
        .count()
}

pub(super) fn evaluate(
    index: usize,
    value: Option<f64>,
    display: String,
    design: &Design,
    bodies: &[Body],
    rules: &[CompiledRules],
) -> Result<EvalRow, Broken> {
    let clashes = count_clashes(design, bodies);
    let checks_passed = design.checks.iter().filter(|c| c.pass).count();
    let failed_checks: Vec<String> = design
        .checks
        .iter()
        .filter(|c| !c.pass)
        .map(|c| format!("{}: {}", c.path, c.test))
        .collect();
    let judgement = judged(design, bodies, rules).map_err(Broken::Text)?;
    let failed_rules: Vec<String> = judgement
        .verdicts
        .iter()
        .filter(|v| !v.pass)
        .map(|v| format!("{}: {}", v.rule, v.detail))
        .collect();
    let mass_kg = mass(design, bodies);
    Ok(EvalRow {
        index,
        value,
        display,
        mass_kg,
        checks_passed,
        failed_checks,
        failed_rules,
        clashes,
    })
}

fn cmp_passing(a: &&EvalRow, b: &&EvalRow) -> Ordering {
    match (a.mass_kg, b.mass_kg) {
        (Some(ma), Some(mb)) => ma
            .total_cmp(&mb)
            .then_with(|| cmp_opt_f64(a.value, b.value))
            .then_with(|| a.index.cmp(&b.index)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => cmp_opt_f64(a.value, b.value).then_with(|| a.index.cmp(&b.index)),
    }
}

fn cmp_opt_f64(a: Option<f64>, b: Option<f64>) -> Ordering {
    match (a, b) {
        (Some(va), Some(vb)) => va.total_cmp(&vb),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

pub(super) fn build_report(param: String, rows: Vec<EvalRow>, unit: Option<&Unit>) -> SolveReport {
    let total_checked = rows.len();
    let mut passing: Vec<&EvalRow> = rows.iter().filter(|row| row.passed()).collect();
    passing.sort_unstable_by(cmp_passing);
    let passing_count = passing.len();
    let pass = passing_count > 0;
    let feasible_range = passing
        .iter()
        .filter_map(|row| row.value)
        .fold(None::<(f64, f64)>, |acc, val| match acc {
            None => Some((val, val)),
            Some((lo, hi)) => Some((lo.min(val), hi.max(val))),
        })
        .map(|(min, max)| FeasibleRange {
            min,
            max,
            min_display: format_quantity(min, unit),
            max_display: format_quantity(max, unit),
        });
    let best = passing.first().map(|row| row.summary());
    let top: Vec<CandidateSummary> = passing
        .iter()
        .take(TOP_SHOWN)
        .map(|r| r.summary())
        .collect();
    let near_miss = if pass {
        None
    } else {
        rows.iter()
            .min_by(|a, b| {
                a.fault_count()
                    .cmp(&b.fault_count())
                    .then_with(|| cmp_passing(a, b))
            })
            .map(EvalRow::near_miss)
    };
    SolveReport {
        pass,
        param,
        passing_count,
        total_checked,
        feasible_range,
        best,
        top,
        near_miss,
    }
}

pub(super) fn format_text(report: &SolveReport) -> String {
    let mut out = String::new();
    if report.pass {
        out.line(format_args!(
            "pass: {} solved ({}/{} feasible)",
            report.param, report.passing_count, report.total_checked
        ));
        if let Some(range) = &report.feasible_range {
            out.line(format_args!(
                "feasible range: {} .. {}",
                range.min_display, range.max_display
            ));
        }
        if let Some(best) = &report.best {
            let mass_part = best
                .mass_kg
                .map_or_else(String::new, |m| format!(", mass {m:.4} kg"));
            out.line(format_args!(
                "best: {} = {}{mass_part}, {} checks, clashes={}",
                report.param, best.display, best.checks_passed, best.clashes
            ));
        }
        if !report.top.is_empty() {
            out.line(format_args!("top:"));
            for (i, item) in report.top.iter().enumerate() {
                let mass_part = item
                    .mass_kg
                    .map_or_else(String::new, |m| format!(" mass={m:.4} kg"));
                out.line(format_args!(
                    "  {}. {}{mass_part} checks={} clashes={}",
                    i + 1,
                    item.display,
                    item.checks_passed,
                    item.clashes
                ));
            }
        }
        return out;
    }
    out.line(format_args!(
        "fail: {} infeasible (0/{} feasible)",
        report.param, report.total_checked
    ));
    if let Some(near) = &report.near_miss {
        let mut reasons: Vec<String> = Vec::new();
        if near.clashes > 0 {
            reasons.push(format!("clashes={}", near.clashes));
        }
        for check in &near.failed_checks {
            reasons.push(format!("check {check}"));
        }
        for rule in &near.failed_rules {
            reasons.push(format!("rule {rule}"));
        }
        out.line(format_args!(
            "near miss: {} = {} ({})",
            report.param,
            near.display,
            reasons.join("; ")
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cmp_opt_f64_is_a_total_order_across_mixed_some_and_none() {
        let values = [
            Some(2.0),
            None,
            Some(1.0),
            None,
            Some(3.0),
            Some(-1.0),
            None,
            Some(0.0),
        ];
        for &a in &values {
            assert_eq!(cmp_opt_f64(a, a), Ordering::Equal);
            for &b in &values {
                assert_eq!(cmp_opt_f64(a, b), cmp_opt_f64(b, a).reverse());
                for &c in &values {
                    if cmp_opt_f64(a, b) == Ordering::Less && cmp_opt_f64(b, c) == Ordering::Less {
                        assert_eq!(cmp_opt_f64(a, c), Ordering::Less);
                    }
                }
            }
        }
        let mut sorted = values;
        sorted.sort_unstable_by(|&a, &b| cmp_opt_f64(a, b));
        assert_eq!(
            sorted,
            [
                Some(-1.0),
                Some(0.0),
                Some(1.0),
                Some(2.0),
                Some(3.0),
                None,
                None,
                None,
            ]
        );
    }
}
