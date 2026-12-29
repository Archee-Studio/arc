use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::back::prove::error::ProveError;
use crate::back::prove::interval::Interval;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BnbConfig {
    pub max_boxes: usize,
    pub tol: f64,
}

impl Default for BnbConfig {
    fn default() -> Self {
        Self {
            max_boxes: 8_192,
            tol: 1e-9,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoxDomain {
    bounds: Vec<Interval>,
}

impl BoxDomain {
    pub fn new(bounds: Vec<Interval>) -> Result<Self, ProveError> {
        for (idx, iv) in bounds.iter().enumerate() {
            if !iv.is_finite() || iv.lo() > iv.hi() {
                return Err(ProveError::InvalidBox {
                    var: idx,
                    lo: iv.lo(),
                    hi: iv.hi(),
                });
            }
        }
        Ok(Self { bounds })
    }

    pub fn from_ranges(ranges: &[(f64, f64)]) -> Result<Self, ProveError> {
        let mut bounds = Vec::with_capacity(ranges.len());
        for (idx, &(lo, hi)) in ranges.iter().enumerate() {
            if !lo.is_finite() || !hi.is_finite() || lo > hi {
                return Err(ProveError::InvalidBox { var: idx, lo, hi });
            }
            bounds.push(Interval::new(lo, hi)?);
        }
        Ok(Self { bounds })
    }

    pub fn bounds(&self) -> &[Interval] {
        &self.bounds
    }

    pub fn dim(&self) -> usize {
        self.bounds.len()
    }

    pub fn midpoint(&self) -> Vec<f64> {
        self.bounds.iter().map(Interval::midpoint).collect()
    }

    pub fn widest_axis(&self) -> Option<(usize, f64)> {
        let mut best: Option<(usize, f64)> = None;
        for (idx, iv) in self.bounds.iter().enumerate() {
            let width = iv.width();
            let replace = match best {
                Some((_, best_w)) => width > best_w,
                None => true,
            };
            if replace {
                best = Some((idx, width));
            }
        }
        best
    }

    pub fn split_axis(&self, axis: usize) -> Option<(Self, Self)> {
        let iv = self.bounds.get(axis)?;
        let (left_iv, right_iv) = iv.split()?;
        let mut left = self.bounds.clone();
        let mut right = self.bounds.clone();
        if let Some(slot) = left.get_mut(axis) {
            *slot = left_iv;
        }
        if let Some(slot) = right.get_mut(axis) {
            *slot = right_iv;
        }
        Some((Self { bounds: left }, Self { bounds: right }))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum BnbVerdict {
    Verified,
    Counterexample(Vec<f64>),
    Inconclusive { remaining_boxes: usize },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BoundKind {
    NonPositive,
    StrictlyPositive,
}

struct QueueEntry {
    score: f64,
    seq: u64,
    domain: BoxDomain,
}

impl PartialEq for QueueEntry {
    fn eq(&self, other: &Self) -> bool {
        self.score.to_bits() == other.score.to_bits() && self.seq == other.seq
    }
}

impl Eq for QueueEntry {}

impl PartialOrd for QueueEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for QueueEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.score.total_cmp(&other.score) {
            Ordering::Equal => other.seq.cmp(&self.seq),
            ord => ord,
        }
    }
}

fn eval_midpoint<F>(domain: &BoxDomain, eval: &F, pts: &mut Vec<Interval>) -> Option<(Vec<f64>, Interval)>
where
    F: Fn(&[Interval]) -> Interval,
{
    pts.clear();
    let mut coords = Vec::with_capacity(domain.dim());
    for iv in domain.bounds() {
        let mid = iv.midpoint();
        pts.push(Interval::point(mid).ok()?);
        coords.push(mid);
    }
    Some((coords, eval(pts)))
}

fn priority_and_status(iv: Interval, kind: BoundKind) -> (bool, bool, f64) {
    if iv.lo().is_nan() || iv.hi().is_nan() {
        return (false, false, f64::INFINITY);
    }
    match kind {
        BoundKind::NonPositive => (iv.hi() <= 0.0, iv.lo() > 0.0, iv.hi()),
        BoundKind::StrictlyPositive => (iv.lo() > 0.0, iv.hi() <= 0.0, -iv.lo()),
    }
}

fn point_refutes(pt_iv: Interval, kind: BoundKind) -> bool {
    if pt_iv.lo().is_nan() || pt_iv.hi().is_nan() {
        return false;
    }
    match kind {
        BoundKind::NonPositive => pt_iv.lo() > 0.0,
        BoundKind::StrictlyPositive => pt_iv.hi() <= 0.0,
    }
}

fn run_bnb<F>(domain: &BoxDomain, config: &BnbConfig, kind: BoundKind, eval: F) -> BnbVerdict
where
    F: Fn(&[Interval]) -> Interval,
{
    if config.max_boxes == 0 || !config.tol.is_finite() || config.tol < 0.0 {
        return BnbVerdict::Inconclusive { remaining_boxes: 1 };
    }
    let mut heap = BinaryHeap::new();
    let mut seq = 0_u64;
    let initial_iv = eval(domain.bounds());
    let (verified, refuted, score) = priority_and_status(initial_iv, kind);
    if verified {
        return BnbVerdict::Verified;
    }
    if refuted {
        return BnbVerdict::Counterexample(domain.midpoint());
    }
    let mut pt_buf = Vec::with_capacity(domain.dim());
    if let Some((coords, pt_iv)) = eval_midpoint(domain, &eval, &mut pt_buf)
        && point_refutes(pt_iv, kind)
    {
        return BnbVerdict::Counterexample(coords);
    }
    heap.push(QueueEntry {
        score,
        seq,
        domain: domain.clone(),
    });
    seq = seq.saturating_add(1);

    let mut checked = 0_usize;
    let mut unresolved = 0_usize;

    while let Some(entry) = heap.pop() {
        checked = checked.saturating_add(1);
        if checked > config.max_boxes {
            return BnbVerdict::Inconclusive {
                remaining_boxes: heap.len().saturating_add(unresolved).saturating_add(1),
            };
        }

        let Some((axis, width)) = entry.domain.widest_axis() else {
            unresolved = unresolved.saturating_add(1);
            continue;
        };
        if width <= config.tol {
            unresolved = unresolved.saturating_add(1);
            continue;
        }
        let Some((left, right)) = entry.domain.split_axis(axis) else {
            unresolved = unresolved.saturating_add(1);
            continue;
        };

        for child in [left, right] {
            let child_iv = eval(child.bounds());
            let (child_ok, child_bad, child_score) = priority_and_status(child_iv, kind);
            if child_ok {
                continue;
            }
            if child_bad {
                return BnbVerdict::Counterexample(child.midpoint());
            }
            if let Some((coords, pt_iv)) = eval_midpoint(&child, &eval, &mut pt_buf)
                && point_refutes(pt_iv, kind)
            {
                return BnbVerdict::Counterexample(coords);
            }
            if child_iv.lo().is_nan() || child_iv.hi().is_nan() {
                unresolved = unresolved.saturating_add(1);
                continue;
            }
            heap.push(QueueEntry {
                score: child_score,
                seq,
                domain: child,
            });
            seq = seq.saturating_add(1);
        }
    }

    if unresolved == 0 {
        BnbVerdict::Verified
    } else {
        BnbVerdict::Inconclusive {
            remaining_boxes: unresolved,
        }
    }
}

pub fn prove_nonpositive<F>(domain: &BoxDomain, config: &BnbConfig, eval: F) -> BnbVerdict
where
    F: Fn(&[Interval]) -> Interval,
{
    run_bnb(domain, config, BoundKind::NonPositive, eval)
}

pub fn prove_positive<F>(domain: &BoxDomain, config: &BnbConfig, eval: F) -> BnbVerdict
where
    F: Fn(&[Interval]) -> Interval,
{
    run_bnb(domain, config, BoundKind::StrictlyPositive, eval)
}

#[cfg(test)]
mod tests {
    use super::{BnbConfig, BnbVerdict, BoxDomain, prove_nonpositive, prove_positive};
    use crate::back::prove::error::ProveError;
    use crate::back::prove::interval::Interval;

    fn poly_quad(x: Interval, b: f64, c: f64) -> Result<Interval, ProveError> {
        let b_iv = Interval::point(b)?;
        let c_iv = Interval::point(c)?;
        Ok(x.pow2() - b_iv * x + c_iv)
    }

    #[test]
    fn proves_positive_quadratic_on_box() {
        let domain = BoxDomain::from_ranges(&[(0.0, 5.0)]);
        assert!(domain.is_ok());
        if let Ok(domain) = domain {
            let verdict = prove_positive(&domain, &BnbConfig::default(), |xs| {
                let x = xs.first().copied().unwrap_or(Interval::ENTIRE);
                poly_quad(x, 4.0, 5.0).unwrap_or(Interval::ENTIRE)
            });
            assert_eq!(verdict, BnbVerdict::Verified);
        }
    }

    #[test]
    fn finds_counterexample_for_indefinite_quadratic() {
        let domain = BoxDomain::from_ranges(&[(0.0, 5.0)]);
        assert!(domain.is_ok());
        if let Ok(domain) = domain {
            let verdict = prove_positive(&domain, &BnbConfig::default(), |xs| {
                let x = xs.first().copied().unwrap_or(Interval::ENTIRE);
                poly_quad(x, 4.0, 3.0).unwrap_or(Interval::ENTIRE)
            });
            assert!(matches!(verdict, BnbVerdict::Counterexample(_)));
            if let BnbVerdict::Counterexample(pt) = verdict {
                let x = pt.first().copied().unwrap_or(f64::NAN);
                assert!((0.0..=5.0).contains(&x));
                assert!(x * x - 4.0 * x + 3.0 <= 0.0);
            }
        }
    }

    #[test]
    fn finds_off_center_counterexample_by_splitting() {
        let domain = BoxDomain::from_ranges(&[(0.0, 12.0)]);
        assert!(domain.is_ok());
        if let Ok(domain) = domain {
            let verdict = prove_positive(&domain, &BnbConfig::default(), |xs| {
                let x = xs.first().copied().unwrap_or(Interval::ENTIRE);
                poly_quad(x, 20.0, 99.0).unwrap_or(Interval::ENTIRE)
            });
            assert!(matches!(verdict, BnbVerdict::Counterexample(_)));
            if let BnbVerdict::Counterexample(pt) = verdict {
                let x = pt.first().copied().unwrap_or(f64::NAN);
                assert!(x * x - 20.0 * x + 99.0 <= 0.0);
            }
        }
    }

    #[test]
    fn proves_nonpositive_2d_box() {
        let domain = BoxDomain::from_ranges(&[(-1.0, 2.0), (-2.0, 1.0)]);
        assert!(domain.is_ok());
        if let Ok(domain) = domain {
            let verdict = prove_nonpositive(&domain, &BnbConfig::default(), |xs| {
                let x = xs.first().copied().unwrap_or(Interval::ENTIRE);
                let y = xs.get(1).copied().unwrap_or(Interval::ENTIRE);
                let offset = Interval::point(10.0).unwrap_or(Interval::ENTIRE);
                x.pow2() + y.pow2() - offset
            });
            assert_eq!(verdict, BnbVerdict::Verified);
        }
    }

    #[test]
    fn reports_inconclusive_when_budget_exhausted() {
        let domain = BoxDomain::from_ranges(&[(0.0, 5.0)]);
        assert!(domain.is_ok());
        if let Ok(domain) = domain {
            let cfg = BnbConfig {
                max_boxes: 1,
                tol: 1e-12,
            };
            let verdict = prove_positive(&domain, &cfg, |xs| {
                let x = xs.first().copied().unwrap_or(Interval::ENTIRE);
                poly_quad(x, 4.0, 5.0).unwrap_or(Interval::ENTIRE)
            });
            assert!(matches!(
                verdict,
                BnbVerdict::Inconclusive {
                    remaining_boxes
                } if remaining_boxes > 0
            ));
        }
    }
}
