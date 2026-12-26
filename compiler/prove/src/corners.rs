use std::collections::BTreeMap;

use arc_design::TypedFit;
use arc_syntax::{Expr, ExprKind, Op};
use serde::{Deserialize, Serialize};

use super::bnb::{ProofVerdict, ProveConfig, eval_margin, prove_expr, rel_of};
use super::interval::{Interval, IntervalError};

pub const MAX_CORNER_VARS: usize = 12;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CornerReport {
    pub method: &'static str,
    pub variables: usize,
    pub corners_checked: usize,
    pub passed: bool,
    pub verdict: ProofVerdict,
    pub min_margin: Option<f64>,
    pub max_margin: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StackTerm {
    pub name: String,
    pub sign: f64,
    pub nominal: f64,
    pub lower_tol: f64,
    pub upper_tol: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StackBounds {
    pub nominal: f64,
    pub worst_lo: f64,
    pub worst_hi: f64,
    pub rss_lo: f64,
    pub rss_hi: f64,
    pub terms: usize,
}

pub fn fit_interval(nominal_mm: f64, fit_spec: &str) -> Result<Interval, String> {
    if let Some((lo, hi)) = arc_design::parse_tol_fit(fit_spec) {
        return Interval::from_tol(nominal_mm, lo, hi).map_err(|err| err.to_string());
    }
    let typed = TypedFit::parse(fit_spec).map_err(|err| err.to_string())?;
    let resolved = typed.resolve(nominal_mm).map_err(|err| err.to_string())?;
    if let (Some(min_c), Some(max_c)) = (resolved.min_clearance_um, resolved.max_clearance_um) {
        return Interval::from_tol(0.0, min_c * 1e-3, max_c * 1e-3).map_err(|err| err.to_string());
    }
    let zone = resolved
        .hole
        .or(resolved.journal)
        .ok_or_else(|| format!("fit `{fit_spec}` has no resolved tolerance zone"))?;
    Interval::from_tol(nominal_mm, zone.lower_um * 1e-3, zone.upper_um * 1e-3)
        .map_err(|err| err.to_string())
}

#[must_use]
pub fn eval_corners(expr: &Expr, bounds: &[(String, Interval)]) -> CornerReport {
    eval_corners_with_config(expr, bounds, ProveConfig::default())
}

#[must_use]
pub fn eval_corners_with_config(
    expr: &Expr,
    bounds: &[(String, Interval)],
    config: ProveConfig,
) -> CornerReport {
    let k = bounds.len();
    let max_vars = config
        .max_corner_vars
        .min(usize::try_from(usize::BITS).unwrap_or(64).saturating_sub(1));
    if k > max_vars {
        let verdict = prove_expr(expr, bounds, config.max_boxes);
        let (boxes_checked, min_margin) = match &verdict {
            ProofVerdict::Proved {
                boxes_checked,
                min_margin,
            } => (*boxes_checked, Some(*min_margin)),
            ProofVerdict::Counterexample { .. } => (1, None),
            ProofVerdict::Undecided { .. } | ProofVerdict::Unsupported { .. } => (0, None),
        };
        return CornerReport {
            method: "interval_bnb",
            variables: k,
            corners_checked: boxes_checked,
            passed: verdict.is_proved(),
            verdict,
            min_margin,
            max_margin: None,
        };
    }

    let ExprKind::Binary(op, lhs, rhs) = &expr.kind else {
        return CornerReport {
            method: "exhaustive_corners",
            variables: k,
            corners_checked: 0,
            passed: false,
            verdict: ProofVerdict::Unsupported {
                reason: "check is not a comparison".to_owned(),
            },
            min_margin: None,
            max_margin: None,
        };
    };
    if *op == Op::And {
        let verdict = prove_expr(expr, bounds, config.max_boxes);
        let passed = verdict.is_proved();
        let min_margin = match &verdict {
            ProofVerdict::Proved { min_margin, .. } => Some(*min_margin),
            _ => None,
        };
        return CornerReport {
            method: "interval_bnb",
            variables: k,
            corners_checked: 1usize
                .checked_shl(u32::try_from(k).unwrap_or(0))
                .unwrap_or(0),
            passed,
            verdict,
            min_margin,
            max_margin: None,
        };
    }
    let Some(rel) = rel_of(*op) else {
        return CornerReport {
            method: "exhaustive_corners",
            variables: k,
            corners_checked: 0,
            passed: false,
            verdict: ProofVerdict::Unsupported {
                reason: format!("operator `{}` is not a comparison", op.text()),
            },
            min_margin: None,
            max_margin: None,
        };
    };

    let total = 1usize << k;
    let mut min_margin = f64::INFINITY;
    let mut max_margin = f64::NEG_INFINITY;
    let mut checked = 0usize;

    for mask in 0..total {
        let mut env = BTreeMap::new();
        let mut witness = BTreeMap::new();
        for (bit, (name, iv)) in bounds.iter().enumerate() {
            let val = if (mask >> bit) & 1 == 0 { iv.lo } else { iv.hi };
            let Ok(pt) = Interval::point(val) else {
                return CornerReport {
                    method: "exhaustive_corners",
                    variables: k,
                    corners_checked: checked,
                    passed: false,
                    verdict: ProofVerdict::Undecided {
                        remaining_boxes: total.saturating_sub(checked),
                        worst_bound: f64::NEG_INFINITY,
                    },
                    min_margin: None,
                    max_margin: None,
                };
            };
            env.insert(name.clone(), pt);
            witness.insert(name.clone(), val);
        }
        checked += 1;
        let (margin, kind) = match eval_margin(rel, lhs, rhs, &env) {
            Ok(pair) => pair,
            Err(reason) => {
                return CornerReport {
                    method: "exhaustive_corners",
                    variables: k,
                    corners_checked: checked,
                    passed: false,
                    verdict: ProofVerdict::Unsupported { reason },
                    min_margin: None,
                    max_margin: None,
                };
            }
        };
        min_margin = min_margin.min(margin.lo);
        max_margin = max_margin.max(margin.hi);
        let holds = if kind.is_strict() {
            margin.lo > 0.0
        } else {
            margin.lo >= 0.0
        };
        if !holds {
            let observed = super::bnb::eval_expr(lhs, &env).map_or(margin.lo, |v| v.mid());
            let bound = super::bnb::eval_expr(rhs, &env).map_or(0.0, |v| v.mid());
            return CornerReport {
                method: "exhaustive_corners",
                variables: k,
                corners_checked: checked,
                passed: false,
                verdict: ProofVerdict::Counterexample {
                    witness,
                    observed,
                    bound,
                },
                min_margin: Some(min_margin),
                max_margin: Some(max_margin),
            };
        }
    }

    let safe_min = if min_margin.is_finite() {
        min_margin
    } else {
        0.0
    };
    let safe_max = if max_margin.is_finite() {
        max_margin
    } else {
        0.0
    };
    CornerReport {
        method: "exhaustive_corners",
        variables: k,
        corners_checked: checked,
        passed: true,
        verdict: ProofVerdict::Proved {
            boxes_checked: checked,
            min_margin: safe_min,
        },
        min_margin: Some(safe_min),
        max_margin: Some(safe_max),
    }
}

pub fn tolerance_stack(terms: &[StackTerm]) -> Result<StackBounds, IntervalError> {
    let mut nominal_sum = 0.0_f64;
    let mut worst = Interval::point(0.0)?;
    let mut mid_total = Interval::point(0.0)?;
    let mut var_sum = Interval::point(0.0)?;

    for term in terms {
        if !term.sign.is_finite()
            || !term.nominal.is_finite()
            || !term.lower_tol.is_finite()
            || !term.upper_tol.is_finite()
        {
            return Err(IntervalError::NonFinite);
        }
        let sign_iv = Interval::point(term.sign)?;
        let iv = Interval::from_tol(term.nominal, term.lower_tol, term.upper_tol)?;
        let contrib = sign_iv.mul(iv)?;
        worst = worst.add(contrib)?;
        nominal_sum += term.sign * term.nominal;

        let mid = term.sign * (term.nominal + f64::midpoint(term.lower_tol, term.upper_tol));
        let half = term.sign.abs() * ((term.upper_tol - term.lower_tol) * 0.5);
        mid_total = mid_total.add(Interval::point(mid)?)?;
        let half_iv = Interval::point(half)?;
        var_sum = var_sum.add(half_iv.sq()?)?;
    }

    let sigma = var_sum.sqrt()?;
    let rss_lo = mid_total.sub(sigma)?.lo;
    let rss_hi = mid_total.add(sigma)?.hi;

    Ok(StackBounds {
        nominal: nominal_sum,
        worst_lo: worst.lo,
        worst_hi: worst.hi,
        rss_lo,
        rss_hi,
        terms: terms.len(),
    })
}
