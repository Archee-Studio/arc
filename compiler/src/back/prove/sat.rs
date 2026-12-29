use std::collections::BTreeMap;

use crate::back::prove::interval::{Interval, round_down, round_up};

#[derive(Clone, Debug, PartialEq)]
pub struct BoundConstraint {
    pub var: String,
    pub lo: f64,
    pub hi: f64,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoundConflict {
    pub var: String,
    pub lower_source: String,
    pub upper_source: String,
    pub lower_val: f64,
    pub upper_val: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LinearBoundConstraint {
    pub terms: Vec<(String, f64)>,
    pub lo: f64,
    pub hi: f64,
    pub source: String,
}

struct TrackedBound {
    lo: f64,
    hi: f64,
    lo_source: String,
    hi_source: String,
}

impl TrackedBound {
    fn from_constraint(c: &BoundConstraint) -> Self {
        Self {
            lo: c.lo,
            hi: c.hi,
            lo_source: c.source.clone(),
            hi_source: c.source.clone(),
        }
    }
}

fn tighten_tracked(
    state: &mut BTreeMap<String, TrackedBound>,
    var: &str,
    lo: f64,
    hi: f64,
    lo_source: &str,
    hi_source: &str,
) -> bool {
    let mut changed = false;
    match state.get_mut(var) {
        Some(entry) => {
            if lo > entry.lo {
                entry.lo = lo;
                lo_source.clone_into(&mut entry.lo_source);
                changed = true;
            }
            if hi < entry.hi {
                entry.hi = hi;
                hi_source.clone_into(&mut entry.hi_source);
                changed = true;
            }
        }
        None => {
            state.insert(
                var.to_owned(),
                TrackedBound {
                    lo,
                    hi,
                    lo_source: lo_source.to_owned(),
                    hi_source: hi_source.to_owned(),
                },
            );
            changed = true;
        }
    }
    changed
}

fn finalize_state(
    state: BTreeMap<String, TrackedBound>,
) -> Result<BTreeMap<String, Interval>, Vec<BoundConflict>> {
    let mut conflicts = Vec::new();
    let mut tight = BTreeMap::new();
    for (var, bound) in state {
        if bound.lo.is_nan() || bound.hi.is_nan() || bound.lo > bound.hi {
            conflicts.push(BoundConflict {
                var,
                lower_source: bound.lo_source,
                upper_source: bound.hi_source,
                lower_val: bound.lo,
                upper_val: bound.hi,
            });
        } else if let Ok(iv) = Interval::new(bound.lo, bound.hi) {
            tight.insert(var, iv);
        }
    }
    if conflicts.is_empty() {
        Ok(tight)
    } else {
        Err(conflicts)
    }
}

fn collect_initial(constraints: &[BoundConstraint]) -> (BTreeMap<String, TrackedBound>, Vec<BoundConflict>) {
    let mut state: BTreeMap<String, TrackedBound> = BTreeMap::new();
    let mut conflicts = Vec::new();
    for c in constraints {
        if c.lo.is_nan() || c.hi.is_nan() || c.lo > c.hi {
            conflicts.push(BoundConflict {
                var: c.var.clone(),
                lower_source: c.source.clone(),
                upper_source: c.source.clone(),
                lower_val: c.lo,
                upper_val: c.hi,
            });
            continue;
        }
        match state.get_mut(&c.var) {
            Some(entry) => {
                if c.lo > entry.lo {
                    entry.lo = c.lo;
                    entry.lo_source.clone_from(&c.source);
                }
                if c.hi < entry.hi {
                    entry.hi = c.hi;
                    entry.hi_source.clone_from(&c.source);
                }
            }
            None => {
                state.insert(c.var.clone(), TrackedBound::from_constraint(c));
            }
        }
    }
    (state, conflicts)
}

pub fn check_bound_consistency(
    constraints: &[BoundConstraint],
) -> Result<BTreeMap<String, Interval>, Vec<BoundConflict>> {
    let (state, mut conflicts) = collect_initial(constraints);
    match finalize_state(state) {
        Ok(tight) if conflicts.is_empty() => Ok(tight),
        Ok(_) => Err(conflicts),
        Err(mut more) => {
            conflicts.append(&mut more);
            Err(conflicts)
        }
    }
}

fn term_interval(coeff: f64, lo: f64, hi: f64) -> (f64, f64) {
    if coeff >= 0.0 {
        (round_down(coeff * lo), round_up(coeff * hi))
    } else {
        (round_down(coeff * hi), round_up(coeff * lo))
    }
}

pub fn propagate_linear_bounds(
    constraints: &[BoundConstraint],
    linear: &[LinearBoundConstraint],
) -> Result<BTreeMap<String, Interval>, Vec<BoundConflict>> {
    const MAX_PASSES: usize = 64;

    let (mut state, mut conflicts) = collect_initial(constraints);
    if !conflicts.is_empty() {
        return Err(conflicts);
    }

    for _ in 0..MAX_PASSES {
        let mut changed = false;
        for lc in linear {
            if lc.lo.is_nan() || lc.hi.is_nan() || lc.lo > lc.hi {
                conflicts.push(BoundConflict {
                    var: lc.source.clone(),
                    lower_source: lc.source.clone(),
                    upper_source: lc.source.clone(),
                    lower_val: lc.lo,
                    upper_val: lc.hi,
                });
                return Err(conflicts);
            }
            if lc.terms.iter().all(|(_, c)| *c == 0.0) && (lc.lo > 0.0 || lc.hi < 0.0) {
                let (lower_val, upper_val) = if lc.lo > 0.0 {
                    (lc.lo, 0.0)
                } else {
                    (0.0, lc.hi)
                };
                conflicts.push(BoundConflict {
                    var: lc.source.clone(),
                    lower_source: lc.source.clone(),
                    upper_source: lc.source.clone(),
                    lower_val,
                    upper_val,
                });
                return Err(conflicts);
            }
            for (target_idx, (target_var, target_coeff)) in lc.terms.iter().enumerate() {
                if *target_coeff == 0.0 || !target_coeff.is_finite() {
                    continue;
                }
                let mut rest_lo = 0.0_f64;
                let mut rest_hi = 0.0_f64;
                let mut rest_bounded = true;
                for (other_idx, (other_var, other_coeff)) in lc.terms.iter().enumerate() {
                    if other_idx == target_idx || *other_coeff == 0.0 {
                        continue;
                    }
                    let Some(entry) = state.get(other_var) else {
                        rest_bounded = false;
                        break;
                    };
                    let (t_lo, t_hi) = term_interval(*other_coeff, entry.lo, entry.hi);
                    if !t_lo.is_finite() || !t_hi.is_finite() {
                        rest_bounded = false;
                        break;
                    }
                    rest_lo = round_down(rest_lo + t_lo);
                    rest_hi = round_up(rest_hi + t_hi);
                    if !rest_lo.is_finite() || !rest_hi.is_finite() {
                        rest_bounded = false;
                        break;
                    }
                }
                if !rest_bounded {
                    continue;
                }
                let rhs_lo = round_down(lc.lo - rest_hi);
                let rhs_hi = round_up(lc.hi - rest_lo);
                let (prop_lo, prop_hi) = if *target_coeff > 0.0 {
                    (round_down(rhs_lo / *target_coeff), round_up(rhs_hi / *target_coeff))
                } else {
                    (round_down(rhs_hi / *target_coeff), round_up(rhs_lo / *target_coeff))
                };
                if !prop_lo.is_nan() && !prop_hi.is_nan() && (prop_lo.is_finite() || prop_hi.is_finite()) {
                    let prev_lo = state.get(target_var).map_or(f64::NEG_INFINITY, |b| b.lo);
                    let prev_hi = state.get(target_var).map_or(f64::INFINITY, |b| b.hi);
                    if prop_lo > prev_lo && prop_lo > prev_hi {
                        let upper_source = state
                            .get(target_var)
                            .map_or_else(|| lc.source.clone(), |b| b.hi_source.clone());
                        conflicts.push(BoundConflict {
                            var: target_var.clone(),
                            lower_source: lc.source.clone(),
                            upper_source,
                            lower_val: prop_lo,
                            upper_val: prev_hi,
                        });
                        return Err(conflicts);
                    }
                    if prop_hi < prev_hi && prev_lo > prop_hi {
                        let lower_source = state
                            .get(target_var)
                            .map_or_else(|| lc.source.clone(), |b| b.lo_source.clone());
                        conflicts.push(BoundConflict {
                            var: target_var.clone(),
                            lower_source,
                            upper_source: lc.source.clone(),
                            lower_val: prev_lo,
                            upper_val: prop_hi,
                        });
                        return Err(conflicts);
                    }
                    if tighten_tracked(&mut state, target_var, prop_lo, prop_hi, &lc.source, &lc.source) {
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    finalize_state(state)
}

#[cfg(test)]
mod tests {
    use super::{
        BoundConstraint, LinearBoundConstraint, check_bound_consistency, propagate_linear_bounds,
    };

    #[test]
    fn tightens_consistent_bounds() {
        let constraints = vec![
            BoundConstraint {
                var: "wall_mm".to_owned(),
                lo: 2.0,
                hi: 10.0,
                source: "iso_min".to_owned(),
            },
            BoundConstraint {
                var: "wall_mm".to_owned(),
                lo: 3.5,
                hi: 6.0,
                source: "thermal_spec".to_owned(),
            },
        ];
        let res = check_bound_consistency(&constraints);
        assert!(res.is_ok());
        if let Ok(map) = res {
            let iv = map.get("wall_mm").copied();
            assert!(iv.is_some());
            if let Some(bound) = iv {
                assert_eq!(bound.lo(), 3.5);
                assert_eq!(bound.hi(), 6.0);
            }
        }
    }

    #[test]
    fn reports_exact_conflicting_provenance() {
        let constraints = vec![
            BoundConstraint {
                var: "bore_mm".to_owned(),
                lo: 25.0,
                hi: 30.0,
                source: "bearing_inner".to_owned(),
            },
            BoundConstraint {
                var: "bore_mm".to_owned(),
                lo: 18.0,
                hi: 22.0,
                source: "housing_outer".to_owned(),
            },
        ];
        let res = check_bound_consistency(&constraints);
        assert!(res.is_err());
        if let Err(conflicts) = res {
            assert_eq!(conflicts.len(), 1);
            if let Some(c) = conflicts.first() {
                assert_eq!(c.var, "bore_mm");
                assert_eq!(c.lower_source, "bearing_inner");
                assert_eq!(c.upper_source, "housing_outer");
                assert_eq!(c.lower_val, 25.0);
                assert_eq!(c.upper_val, 22.0);
            }
        }
    }

    #[test]
    fn propagates_linear_sum_and_detects_conflict() {
        let bounds = vec![
            BoundConstraint {
                var: "a".to_owned(),
                lo: 10.0,
                hi: 12.0,
                source: "part_a".to_owned(),
            },
            BoundConstraint {
                var: "b".to_owned(),
                lo: 10.0,
                hi: 12.0,
                source: "part_b".to_owned(),
            },
        ];
        let linear = vec![LinearBoundConstraint {
            terms: vec![("a".to_owned(), 1.0), ("b".to_owned(), 1.0)],
            lo: 0.0,
            hi: 18.0,
            source: "envelope_max".to_owned(),
        }];
        let res = propagate_linear_bounds(&bounds, &linear);
        assert!(res.is_err());
        if let Err(conflicts) = res {
            assert_eq!(conflicts.len(), 1);
            if let Some(c) = conflicts.first() {
                assert_eq!(c.upper_source, "envelope_max");
                assert!(c.lower_val > c.upper_val);
            }
        }
    }

    #[test]
    fn rejects_empty_or_zero_coeff_infeasible_linear_constraint() {
        let empty = vec![LinearBoundConstraint {
            terms: Vec::new(),
            lo: 5.0,
            hi: 10.0,
            source: "impossible_floor".to_owned(),
        }];
        assert!(propagate_linear_bounds(&[], &empty).is_err());

        let zero_coeff = vec![LinearBoundConstraint {
            terms: vec![("x".to_owned(), 0.0)],
            lo: -10.0,
            hi: -1.0,
            source: "impossible_ceiling".to_owned(),
        }];
        assert!(propagate_linear_bounds(&[], &zero_coeff).is_err());
    }

    #[test]
    fn skips_overflowing_linear_sum_without_inserting_nan_bound() {
        let bounds = vec![
            BoundConstraint {
                var: "x".to_owned(),
                lo: -1e308,
                hi: 1e308,
                source: "bx".to_owned(),
            },
            BoundConstraint {
                var: "y".to_owned(),
                lo: -1e308,
                hi: 1e308,
                source: "by".to_owned(),
            },
        ];
        let linear = vec![LinearBoundConstraint {
            terms: vec![
                ("x".to_owned(), 1.0),
                ("y".to_owned(), 1.0),
                ("z".to_owned(), 1.0),
            ],
            lo: f64::NEG_INFINITY,
            hi: 10.0,
            source: "wide_sum".to_owned(),
        }];
        assert!(propagate_linear_bounds(&bounds, &linear).is_ok());
    }
}
