use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use super::index::{FastenerSet, NameEntry, NameTable, PartTotals, push_fmt, push_part};
use super::money::Money;

const PARETO_TOP: usize = 5;
const EPS: f64 = 1e-9;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartCategory {
    Made,
    Bought,
    Fastener,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartMetric {
    pub name: String,
    pub category: PartCategory,
    pub mass_kg: f64,
    pub cost_usd: f64,
    pub qty: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fastener_spec: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParetoDriver {
    pub name: String,
    pub value: f64,
    pub share_pct: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DesignScorecard {
    pub total_mass_kg: f64,
    pub total_cost_usd: f64,
    pub total_part_instances: usize,
    pub unique_part_types: usize,
    pub unique_fastener_sizes: usize,
    pub bought_cost_usd: f64,
    pub made_cost_usd: f64,
    pub fastener_cost_usd: f64,
    pub bought_cost_share_pct: f64,
    pub made_cost_share_pct: f64,
    pub fastener_cost_share_pct: f64,
    pub top_20_pct_cost_share: f64,
    pub pareto_cost_drivers: Vec<ParetoDriver>,
    pub pareto_mass_drivers: Vec<ParetoDriver>,
    pub checks_passed: usize,
    pub checks_total: usize,
    pub min_safety_factor: Option<f64>,
    pub m6_collisions: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegressionPolicy {
    pub max_mass_increase_pct: f64,
    pub max_cost_increase_pct: f64,
    pub allow_sf_drop: bool,
    pub allow_new_m6: bool,
    pub max_new_fastener_sizes: usize,
}

impl Default for RegressionPolicy {
    fn default() -> Self {
        Self {
            max_mass_increase_pct: 5.0,
            max_cost_increase_pct: 5.0,
            allow_sf_drop: false,
            allow_new_m6: false,
            max_new_fastener_sizes: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegressionViolationKind {
    MassCreep,
    CostCreep,
    SafetyFactorDrop,
    NewM6Collisions,
    FastenerProliferation,
    CheckCountDropped,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegressionViolation {
    pub kind: RegressionViolationKind,
    pub was: String,
    pub now: String,
    pub limit: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegressionReport {
    pub passed: bool,
    pub mass_delta_kg: f64,
    pub mass_delta_pct: Option<f64>,
    pub cost_delta_usd: f64,
    pub cost_delta_pct: Option<f64>,
    pub sf_delta: Option<f64>,
    pub m6_delta: i64,
    pub fastener_delta: i64,
    pub checks_passed_delta: i64,
    pub violations: Vec<RegressionViolation>,
}

fn clean_non_neg(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

fn clean_finite(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

fn usize_to_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

fn signed_delta(was: usize, now: usize) -> i64 {
    let w = i64::try_from(was).unwrap_or(i64::MAX);
    let n = i64::try_from(now).unwrap_or(i64::MAX);
    n.saturating_sub(w)
}

fn share_pct(part: f64, total: f64) -> f64 {
    if total > EPS {
        (part / total) * 100.0
    } else {
        0.0
    }
}

fn pct_delta(was: f64, now: f64) -> Option<f64> {
    if was > EPS {
        Some(((now - was) / was) * 100.0)
    } else if now.abs() <= EPS {
        Some(0.0)
    } else {
        None
    }
}

fn better_driver(name_a: &str, val_a: f64, name_b: &str, val_b: f64) -> bool {
    match val_a.total_cmp(&val_b) {
        Ordering::Greater => true,
        Ordering::Less => false,
        Ordering::Equal => name_a < name_b,
    }
}

fn sift_top(top: &mut [(usize, f64)], entries: &[NameEntry<'_>], name: &str, val: f64) {
    let mut pos = top.len().saturating_sub(1);
    while pos > 0 {
        let Some(&(prev_idx, prev_val)) = top.get(pos.saturating_sub(1)) else {
            break;
        };
        let Some(prev_entry) = entries.get(prev_idx) else {
            break;
        };
        if better_driver(name, val, prev_entry.name, prev_val) {
            top.swap(pos, pos.saturating_sub(1));
            pos = pos.saturating_sub(1);
        } else {
            break;
        }
    }
}

fn take_top_pareto(
    entries: &[NameEntry<'_>],
    total: f64,
    pick: fn(&PartTotals) -> f64,
) -> Vec<ParetoDriver> {
    let mut top: Vec<(usize, f64)> = Vec::with_capacity(PARETO_TOP);
    for (idx, entry) in entries.iter().enumerate() {
        let val = pick(&entry.totals);
        if val <= EPS {
            continue;
        }
        if top.len() == PARETO_TOP
            && let Some(&(last_idx, last_val)) = top.last()
            && let Some(last_entry) = entries.get(last_idx)
            && !better_driver(entry.name, val, last_entry.name, last_val)
        {
            continue;
        }
        if top.len() < PARETO_TOP {
            top.push((idx, val));
        } else if let Some(last) = top.last_mut() {
            *last = (idx, val);
        }
        sift_top(&mut top, entries, entry.name, val);
    }
    top.into_iter()
        .filter_map(|(idx, val)| {
            entries.get(idx).map(|entry| ParetoDriver {
                name: entry.name.to_owned(),
                value: val,
                share_pct: share_pct(val, total),
            })
        })
        .collect()
}

fn top_20_share(entries: &[NameEntry<'_>], total_cost: f64) -> f64 {
    if entries.is_empty() || total_cost <= EPS {
        return 0.0;
    }
    let mut vals: Vec<f64> = entries.iter().map(|entry| entry.totals.cost_usd).collect();
    let top_count = vals.len().div_ceil(5).max(1);
    if top_count < vals.len() {
        let nth = top_count.saturating_sub(1);
        vals.select_nth_unstable_by(nth, |a, b| b.total_cmp(a));
    }
    let top_slice = vals.get(..top_count).unwrap_or(&vals);
    let top_sum: f64 = top_slice.iter().copied().sum();
    share_pct(top_sum, total_cost)
}

pub fn build_scorecard(
    parts: &[PartMetric],
    checks_passed: usize,
    checks_total: usize,
    min_safety_factor: Option<f64>,
    m6_collisions: usize,
) -> DesignScorecard {
    let mut total_mass_kg = 0.0;
    let mut total_cost_usd = 0.0;
    let mut bought_cost_usd = 0.0;
    let mut made_cost_usd = 0.0;
    let mut fastener_cost_usd = 0.0;
    let mut total_part_instances = 0usize;
    let mut by_name = NameTable::with_capacity(parts.len().min(64).max(parts.len() / 2));
    let mut fasteners = FastenerSet::new();

    for part in parts {
        if part.qty == 0 {
            continue;
        }
        let qty_f64 = usize_to_f64(part.qty);
        let line_mass = clean_non_neg(part.mass_kg) * qty_f64;
        let line_cost = clean_non_neg(part.cost_usd) * qty_f64;

        total_part_instances = total_part_instances.saturating_add(part.qty);
        total_mass_kg += line_mass;
        total_cost_usd += line_cost;

        match part.category {
            PartCategory::Made => made_cost_usd += line_cost,
            PartCategory::Bought => bought_cost_usd += line_cost,
            PartCategory::Fastener => fastener_cost_usd += line_cost,
        }

        by_name.add(part.name.as_str(), line_cost, line_mass);

        let inserted = part
            .fastener_spec
            .as_deref()
            .is_some_and(|raw| fasteners.insert_raw(raw));
        if !inserted && part.category == PartCategory::Fastener {
            fasteners.insert_raw(part.name.as_str());
        }
    }

    DesignScorecard {
        total_mass_kg,
        total_cost_usd,
        total_part_instances,
        unique_part_types: by_name.entries.len(),
        unique_fastener_sizes: fasteners.len(),
        bought_cost_usd,
        made_cost_usd,
        fastener_cost_usd,
        bought_cost_share_pct: share_pct(bought_cost_usd, total_cost_usd),
        made_cost_share_pct: share_pct(made_cost_usd, total_cost_usd),
        fastener_cost_share_pct: share_pct(fastener_cost_usd, total_cost_usd),
        top_20_pct_cost_share: top_20_share(&by_name.entries, total_cost_usd),
        pareto_cost_drivers: take_top_pareto(&by_name.entries, total_cost_usd, |t| t.cost_usd),
        pareto_mass_drivers: take_top_pareto(&by_name.entries, total_mass_kg, |t| t.mass_kg),
        checks_passed,
        checks_total,
        min_safety_factor: min_safety_factor.and_then(clean_finite),
        m6_collisions,
    }
}

pub fn render_scorecard(scorecard: &DesignScorecard) -> String {
    let mut out = String::with_capacity(768);
    let total_cost = Money::of(scorecard.total_cost_usd);
    push_fmt(
        &mut out,
        format_args!(
            "scorecard: mass {:.3} kg, cost ${total_cost}, parts {} ({} unique), fasteners {} unique",
            scorecard.total_mass_kg,
            scorecard.total_part_instances,
            scorecard.unique_part_types,
            scorecard.unique_fastener_sizes,
        ),
    );
    push_part(
        &mut out,
        format_args!(
            "checks: {}/{}, min SF ",
            scorecard.checks_passed, scorecard.checks_total
        ),
    );
    match scorecard.min_safety_factor {
        Some(val) => push_part(&mut out, format_args!("{val:.2}")),
        None => out.push_str("none"),
    }
    push_fmt(
        &mut out,
        format_args!(", M6 collisions {}", scorecard.m6_collisions),
    );
    push_fmt(
        &mut out,
        format_args!(
            "cost mix: made {:.1}% (${}), bought {:.1}% (${}), fastener {:.1}% (${}); top-20% concentration {:.1}%",
            scorecard.made_cost_share_pct,
            Money::of(scorecard.made_cost_usd),
            scorecard.bought_cost_share_pct,
            Money::of(scorecard.bought_cost_usd),
            scorecard.fastener_cost_share_pct,
            Money::of(scorecard.fastener_cost_usd),
            scorecard.top_20_pct_cost_share,
        ),
    );
    if !scorecard.pareto_cost_drivers.is_empty() {
        out.push_str("top cost drivers:\n");
        for (idx, driver) in scorecard.pareto_cost_drivers.iter().enumerate() {
            push_fmt(
                &mut out,
                format_args!(
                    "  {}. {} — ${} ({:.1}%)",
                    idx + 1,
                    driver.name,
                    Money::of(driver.value),
                    driver.share_pct,
                ),
            );
        }
    }
    if !scorecard.pareto_mass_drivers.is_empty() {
        out.push_str("top mass drivers:\n");
        for (idx, driver) in scorecard.pareto_mass_drivers.iter().enumerate() {
            push_fmt(
                &mut out,
                format_args!(
                    "  {}. {} — {:.3} kg ({:.1}%)",
                    idx + 1,
                    driver.name,
                    driver.value,
                    driver.share_pct,
                ),
            );
        }
    }
    out
}

struct IncreaseCheck<'a> {
    kind: RegressionViolationKind,
    label: &'a str,
    was: f64,
    now: f64,
    delta_pct: Option<f64>,
    max_pct: f64,
    fmt: fn(f64) -> String,
}

fn check_increase_limit(spec: &IncreaseCheck<'_>, violations: &mut Vec<RegressionViolation>) {
    let breached = match spec.delta_pct {
        Some(pct) => pct > spec.max_pct + EPS,
        None => spec.now > EPS,
    };
    if !breached {
        return;
    }
    let change = spec
        .delta_pct
        .map_or_else(|| "new from 0".to_owned(), |pct| format!("+{pct:.2}%"));
    let was_text = (spec.fmt)(spec.was);
    let now_text = (spec.fmt)(spec.now);
    violations.push(RegressionViolation {
        kind: spec.kind,
        message: format!(
            "{} increased from {was_text} to {now_text} ({change}, limit +{:.2}%)",
            spec.label, spec.max_pct
        ),
        was: was_text,
        now: now_text,
        limit: format!("+{:.2}%", spec.max_pct),
    });
}

fn check_safety_factor(
    was: Option<f64>,
    now: Option<f64>,
    violations: &mut Vec<RegressionViolation>,
) {
    let Some(w) = was else {
        return;
    };
    match now {
        Some(n) if n + EPS >= w => {}
        Some(n) => violations.push(RegressionViolation {
            kind: RegressionViolationKind::SafetyFactorDrop,
            was: format!("{w:.3}"),
            now: format!("{n:.3}"),
            limit: format!(">= {w:.3}"),
            message: format!("min safety factor dropped from {w:.3} to {n:.3}"),
        }),
        None => violations.push(RegressionViolation {
            kind: RegressionViolationKind::SafetyFactorDrop,
            was: format!("{w:.3}"),
            now: "none".to_owned(),
            limit: format!(">= {w:.3}"),
            message: format!("min safety factor was {w:.3} and is now missing"),
        }),
    }
}

fn fmt_kg(kg: f64) -> String {
    format!("{kg:.3} kg")
}

fn fmt_usd(usd: f64) -> String {
    format!("${}", Money::of(usd))
}

pub fn compare_scorecards(
    was: &DesignScorecard,
    now: &DesignScorecard,
    policy: &RegressionPolicy,
) -> RegressionReport {
    let mass_delta_kg = now.total_mass_kg - was.total_mass_kg;
    let mass_delta_pct = pct_delta(was.total_mass_kg, now.total_mass_kg);
    let cost_delta_usd = now.total_cost_usd - was.total_cost_usd;
    let cost_delta_pct = pct_delta(was.total_cost_usd, now.total_cost_usd);
    let sf_delta = match (was.min_safety_factor, now.min_safety_factor) {
        (Some(w), Some(n)) => Some(n - w),
        _ => None,
    };
    let m6_delta = signed_delta(was.m6_collisions, now.m6_collisions);
    let fastener_delta = signed_delta(was.unique_fastener_sizes, now.unique_fastener_sizes);
    let checks_passed_delta = signed_delta(was.checks_passed, now.checks_passed);

    let mut violations = Vec::new();
    check_increase_limit(
        &IncreaseCheck {
            kind: RegressionViolationKind::MassCreep,
            label: "mass",
            was: was.total_mass_kg,
            now: now.total_mass_kg,
            delta_pct: mass_delta_pct,
            max_pct: policy.max_mass_increase_pct,
            fmt: fmt_kg,
        },
        &mut violations,
    );
    check_increase_limit(
        &IncreaseCheck {
            kind: RegressionViolationKind::CostCreep,
            label: "cost",
            was: was.total_cost_usd,
            now: now.total_cost_usd,
            delta_pct: cost_delta_pct,
            max_pct: policy.max_cost_increase_pct,
            fmt: fmt_usd,
        },
        &mut violations,
    );
    if !policy.allow_sf_drop {
        check_safety_factor(
            was.min_safety_factor,
            now.min_safety_factor,
            &mut violations,
        );
    }
    if !policy.allow_new_m6 && now.m6_collisions > was.m6_collisions {
        violations.push(RegressionViolation {
            kind: RegressionViolationKind::NewM6Collisions,
            was: was.m6_collisions.to_string(),
            now: now.m6_collisions.to_string(),
            limit: format!("<= {}", was.m6_collisions),
            message: format!(
                "M6 collisions increased from {} to {}",
                was.m6_collisions, now.m6_collisions
            ),
        });
    }
    let added_fasteners = now
        .unique_fastener_sizes
        .saturating_sub(was.unique_fastener_sizes);
    if added_fasteners > policy.max_new_fastener_sizes {
        violations.push(RegressionViolation {
            kind: RegressionViolationKind::FastenerProliferation,
            was: was.unique_fastener_sizes.to_string(),
            now: now.unique_fastener_sizes.to_string(),
            limit: format!("+{}/max", policy.max_new_fastener_sizes),
            message: format!(
                "unique fastener sizes increased from {} to {} (+{added_fasteners}, limit +{})",
                was.unique_fastener_sizes, now.unique_fastener_sizes, policy.max_new_fastener_sizes,
            ),
        });
    }
    if now.checks_passed < was.checks_passed {
        violations.push(RegressionViolation {
            kind: RegressionViolationKind::CheckCountDropped,
            was: format!("{}/{}", was.checks_passed, was.checks_total),
            now: format!("{}/{}", now.checks_passed, now.checks_total),
            limit: format!(">= {}", was.checks_passed),
            message: format!(
                "passing checks dropped from {}/{} to {}/{}",
                was.checks_passed, was.checks_total, now.checks_passed, now.checks_total,
            ),
        });
    }

    RegressionReport {
        passed: violations.is_empty(),
        mass_delta_kg,
        mass_delta_pct,
        cost_delta_usd,
        cost_delta_pct,
        sf_delta,
        m6_delta,
        fastener_delta,
        checks_passed_delta,
        violations,
    }
}

pub fn render_regression_report(report: &RegressionReport) -> String {
    let cap = report
        .violations
        .len()
        .saturating_mul(128)
        .saturating_add(160);
    let mut out = String::with_capacity(cap);
    let verdict = if report.passed { "PASS" } else { "FAIL" };
    push_part(
        &mut out,
        format_args!(
            "regression: {verdict} (mass {:+.3} kg / ",
            report.mass_delta_kg
        ),
    );
    match report.mass_delta_pct {
        Some(pct) => push_part(&mut out, format_args!("{pct:+.2}%")),
        None => out.push_str("new"),
    }
    push_part(
        &mut out,
        format_args!(", cost {:+.2} USD / ", report.cost_delta_usd),
    );
    match report.cost_delta_pct {
        Some(pct) => push_part(&mut out, format_args!("{pct:+.2}%")),
        None => out.push_str("new"),
    }
    push_fmt(
        &mut out,
        format_args!(
            ", M6 {:+}, fasteners {:+}, checks {:+})",
            report.m6_delta, report.fastener_delta, report.checks_passed_delta,
        ),
    );
    for violation in &report.violations {
        push_fmt(
            &mut out,
            format_args!(
                "  - {:?}: {} (was {}, now {}, limit {})",
                violation.kind, violation.message, violation.was, violation.now, violation.limit,
            ),
        );
    }
    out
}

#[cfg(test)]
#[path = "scorecard.test.rs"]
mod tests;
