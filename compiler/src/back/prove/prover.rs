use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::back::prove::expr::{FlatExpr, ProofExpr};
use crate::back::prove::interval::Interval;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProofConfig {
    pub max_boxes: usize,
    pub max_depth: usize,
    pub min_width: f64,
}

impl Default for ProofConfig {
    fn default() -> Self {
        Self {
            max_boxes: 65_536,
            max_depth: 32,
            min_width: 1e-12,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reason {
    BoxBudgetExhausted { explored: usize, pending: usize },
    DepthLimitReached { depth: usize, width: f64 },
    WidthToleranceReached { width: f64 },
    DomainError { detail: String },
    NonFiniteResult,
    InvalidInput { detail: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProofOutcome {
    Proved,
    Counterexample(Vec<f64>),
    Unknown(Reason),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProofReport {
    pub outcome: ProofOutcome,
    pub boxes_checked: usize,
    pub min_margin_lo: Option<f64>,
}

struct QueueItem {
    margin_lo: f64,
    seq: u64,
    depth: usize,
    bounds: Vec<Interval>,
}

impl PartialEq for QueueItem {
    fn eq(&self, other: &Self) -> bool {
        self.margin_lo.to_bits() == other.margin_lo.to_bits() && self.seq == other.seq
    }
}

impl Eq for QueueItem {}

impl PartialOrd for QueueItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for QueueItem {
    fn cmp(&self, other: &Self) -> Ordering {
        match other.margin_lo.total_cmp(&self.margin_lo) {
            Ordering::Equal => other.seq.cmp(&self.seq),
            ord => ord,
        }
    }
}

fn validate_config_and_box(box_bounds: &[Interval], config: &ProofConfig) -> Result<(), Reason> {
    if config.max_boxes == 0 {
        return Err(Reason::BoxBudgetExhausted {
            explored: 0,
            pending: 1,
        });
    }
    if !config.min_width.is_finite() || config.min_width < 0.0 {
        return Err(Reason::InvalidInput {
            detail: "min_width must be finite and non-negative".to_owned(),
        });
    }
    for (idx, iv) in box_bounds.iter().enumerate() {
        if !iv.is_finite() || iv.lo() > iv.hi() {
            return Err(Reason::InvalidInput {
                detail: format!("non-finite or invalid box bound at variable {idx}"),
            });
        }
    }
    Ok(())
}

fn fill_midpoint_env(bounds: &[Interval], pts: &mut Vec<f64>, env: &mut Vec<Interval>) {
    pts.clear();
    env.clear();
    for iv in bounds {
        let m = iv.midpoint();
        pts.push(m);
        if let Ok(p) = Interval::point(m) {
            env.push(p);
        }
    }
}

fn pick_split_dim(bounds: &[Interval], active_vars: &[usize]) -> Option<(usize, f64)> {
    let mut best: Option<(usize, f64)> = None;
    for &idx in active_vars {
        let Some(iv) = bounds.get(idx) else {
            continue;
        };
        let w = iv.width();
        let replace = match best {
            None => true,
            Some((_, best_w)) => w > best_w,
        };
        if replace {
            best = Some((idx, w));
        }
    }
    best
}

pub fn prove_bound(
    expr: &ProofExpr,
    box_bounds: &[Interval],
    config: &ProofConfig,
) -> ProofOutcome {
    prove_bound_with_report(expr, box_bounds, config).outcome
}

pub fn prove_bound_with_report(
    expr: &ProofExpr,
    box_bounds: &[Interval],
    config: &ProofConfig,
) -> ProofReport {
    if let Err(reason) = validate_config_and_box(box_bounds, config) {
        return ProofReport {
            outcome: ProofOutcome::Unknown(reason),
            boxes_checked: 0,
            min_margin_lo: None,
        };
    }

    let flat = FlatExpr::compile(expr);
    let mut scratch = vec![Interval::ENTIRE; flat.len()];
    let mut mid_pts = Vec::with_capacity(box_bounds.len());
    let mut mid_env = Vec::with_capacity(box_bounds.len());

    let initial_margin = match flat.eval_into(box_bounds, &mut scratch) {
        Ok(m) => m,
        Err(err) => {
            return ProofReport {
                outcome: ProofOutcome::Unknown(Reason::DomainError {
                    detail: err.to_string(),
                }),
                boxes_checked: 1,
                min_margin_lo: None,
            };
        }
    };

    let mut heap = BinaryHeap::new();
    let mut seq = 0u64;
    heap.push(QueueItem {
        margin_lo: initial_margin.lo(),
        seq,
        depth: 0,
        bounds: box_bounds.to_vec(),
    });

    let mut boxes_checked = 0usize;
    let mut min_margin_lo: Option<f64> = None;
    let mut deferred_unknown: Option<Reason> = None;

    while let Some(item) = heap.pop() {
        if boxes_checked >= config.max_boxes {
            let reason = deferred_unknown.unwrap_or(Reason::BoxBudgetExhausted {
                explored: boxes_checked,
                pending: heap.len().saturating_add(1),
            });
            return ProofReport {
                outcome: ProofOutcome::Unknown(reason),
                boxes_checked,
                min_margin_lo,
            };
        }
        boxes_checked = boxes_checked.saturating_add(1);

        let margin = match flat.eval_into(&item.bounds, &mut scratch) {
            Ok(m) => m,
            Err(err) => {
                if deferred_unknown.is_none() {
                    deferred_unknown = Some(Reason::DomainError {
                        detail: err.to_string(),
                    });
                }
                continue;
            }
        };

        if !margin.is_finite() {
            if item.depth >= config.max_depth {
                if deferred_unknown.is_none() {
                    deferred_unknown = Some(Reason::NonFiniteResult);
                }
                continue;
            }
        } else if margin.lo() >= 0.0 {
            min_margin_lo = Some(match min_margin_lo {
                None => margin.lo(),
                Some(prev) => prev.min(margin.lo()),
            });
            continue;
        }

        fill_midpoint_env(&item.bounds, &mut mid_pts, &mut mid_env);
        if mid_env.len() == item.bounds.len()
            && let Ok(mid_margin) = flat.eval_into(&mid_env, &mut scratch)
            && mid_margin.hi() < 0.0
        {
            return ProofReport {
                outcome: ProofOutcome::Counterexample(mid_pts),
                boxes_checked,
                min_margin_lo,
            };
        }

        if margin.is_finite() && margin.hi() < 0.0 {
            if deferred_unknown.is_none() {
                deferred_unknown = Some(Reason::DomainError {
                    detail: "box strictly negative but midpoint evaluation failed".to_owned(),
                });
            }
            continue;
        }

        let Some((split_dim, width)) = pick_split_dim(&item.bounds, flat.active_vars()) else {
            if deferred_unknown.is_none() {
                deferred_unknown = Some(Reason::WidthToleranceReached { width: 0.0 });
            }
            continue;
        };

        if item.depth >= config.max_depth {
            if deferred_unknown.is_none() {
                deferred_unknown = Some(Reason::DepthLimitReached {
                    depth: item.depth,
                    width,
                });
            }
            continue;
        }

        if width <= config.min_width {
            if deferred_unknown.is_none() {
                deferred_unknown = Some(Reason::WidthToleranceReached { width });
            }
            continue;
        }

        let Some(target) = item.bounds.get(split_dim).copied() else {
            if deferred_unknown.is_none() {
                deferred_unknown = Some(Reason::InvalidInput {
                    detail: "split variable out of bounds".to_owned(),
                });
            }
            continue;
        };

        let Some((left_iv, right_iv)) = target.split() else {
            if deferred_unknown.is_none() {
                deferred_unknown = Some(Reason::WidthToleranceReached { width });
            }
            continue;
        };

        let mut left_bounds = item.bounds.clone();
        if let Some(slot) = left_bounds.get_mut(split_dim) {
            *slot = left_iv;
        }
        let mut right_bounds = item.bounds;
        if let Some(slot) = right_bounds.get_mut(split_dim) {
            *slot = right_iv;
        }

        let left_lo = flat
            .eval_into(&left_bounds, &mut scratch)
            .map(|m| m.lo())
            .unwrap_or(f64::NEG_INFINITY);
        let right_lo = flat
            .eval_into(&right_bounds, &mut scratch)
            .map(|m| m.lo())
            .unwrap_or(f64::NEG_INFINITY);

        seq = seq.saturating_add(1);
        heap.push(QueueItem {
            margin_lo: left_lo,
            seq,
            depth: item.depth.saturating_add(1),
            bounds: left_bounds,
        });
        seq = seq.saturating_add(1);
        heap.push(QueueItem {
            margin_lo: right_lo,
            seq,
            depth: item.depth.saturating_add(1),
            bounds: right_bounds,
        });
    }

    match deferred_unknown {
        Some(reason) => ProofReport {
            outcome: ProofOutcome::Unknown(reason),
            boxes_checked,
            min_margin_lo,
        },
        None => ProofReport {
            outcome: ProofOutcome::Proved,
            boxes_checked,
            min_margin_lo,
        },
    }
}
