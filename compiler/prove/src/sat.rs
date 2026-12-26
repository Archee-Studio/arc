use std::collections::BTreeMap;

use arc_syntax::{Expr, ExprKind, Op};
use serde::{Deserialize, Serialize};

use super::bnb::{BoundKind, RelKind, rel_of};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BoundConflict {
    pub variable: String,
    pub lower: f64,
    pub lower_strict: bool,
    pub upper: f64,
    pub upper_strict: bool,
}

fn eval_const(expr: &Expr, constants: &BTreeMap<String, f64>) -> Option<f64> {
    match &expr.kind {
        ExprKind::Number { value, unit, .. } => {
            let v = match unit {
                Some(u) => value * u.factor,
                None => *value,
            };
            v.is_finite().then_some(v)
        }
        ExprKind::Negate(inner) => eval_const(inner, constants).map(|v| -v),
        ExprKind::Path(path) => constants
            .get(&path.text())
            .copied()
            .filter(|v| v.is_finite()),
        ExprKind::Binary(op, lhs, rhs) => {
            let l = eval_const(lhs, constants)?;
            let r = eval_const(rhs, constants)?;
            let v = match op {
                Op::Add => l + r,
                Op::Sub => l - r,
                Op::Mul => l * r,
                Op::Div if r.abs() > 0.0 => l / r,
                _ => return None,
            };
            v.is_finite().then_some(v)
        }
        _ => None,
    }
}

fn extract_var_bound(
    expr: &Expr,
    constants: &BTreeMap<String, f64>,
    out: &mut Vec<(String, RelKind, f64)>,
) {
    let ExprKind::Binary(op, lhs, rhs) = &expr.kind else {
        return;
    };
    if *op == Op::And {
        extract_var_bound(lhs, constants, out);
        extract_var_bound(rhs, constants, out);
        return;
    }
    let Some(rel) = rel_of(*op) else {
        return;
    };
    if let ExprKind::Path(path) = &lhs.kind
        && let Some(val) = eval_const(rhs, constants)
    {
        out.push((path.text(), rel, val));
        return;
    }
    if let ExprKind::Path(path) = &rhs.kind
        && let Some(val) = eval_const(lhs, constants)
    {
        let flipped = match rel {
            RelKind::Ge => RelKind::Le,
            RelKind::Gt => RelKind::Lt,
            RelKind::Le => RelKind::Ge,
            RelKind::Lt => RelKind::Gt,
            RelKind::Eq => RelKind::Eq,
            RelKind::Ne => RelKind::Ne,
        };
        out.push((path.text(), flipped, val));
    }
}

#[derive(Clone, Copy)]
struct VarRange {
    lo: f64,
    lo_kind: BoundKind,
    hi: f64,
    hi_kind: BoundKind,
}

impl Default for VarRange {
    fn default() -> Self {
        Self {
            lo: f64::NEG_INFINITY,
            lo_kind: BoundKind::Closed,
            hi: f64::INFINITY,
            hi_kind: BoundKind::Closed,
        }
    }
}

impl VarRange {
    fn tighten_lo(&mut self, val: f64, kind: BoundKind) {
        if val > self.lo
            || (val.total_cmp(&self.lo).is_eq() && kind.is_strict() && !self.lo_kind.is_strict())
        {
            self.lo = val;
            self.lo_kind = kind;
        }
    }

    fn tighten_hi(&mut self, val: f64, kind: BoundKind) {
        if val < self.hi
            || (val.total_cmp(&self.hi).is_eq() && kind.is_strict() && !self.hi_kind.is_strict())
        {
            self.hi = val;
            self.hi_kind = kind;
        }
    }

    fn is_empty(self) -> bool {
        self.lo > self.hi
            || (self.lo.total_cmp(&self.hi).is_eq()
                && (self.lo_kind.is_strict() || self.hi_kind.is_strict()))
    }
}

#[must_use]
pub fn sat_check(checks: &[&Expr], constants: &BTreeMap<String, f64>) -> Vec<BoundConflict> {
    let mut extracted = Vec::new();
    for check in checks {
        extract_var_bound(check, constants, &mut extracted);
    }
    let mut ranges: BTreeMap<String, VarRange> = BTreeMap::new();
    for (var, rel, val) in extracted {
        let entry = ranges.entry(var).or_default();
        match rel {
            RelKind::Ge => entry.tighten_lo(val, BoundKind::Closed),
            RelKind::Gt => entry.tighten_lo(val, BoundKind::Open),
            RelKind::Le => entry.tighten_hi(val, BoundKind::Closed),
            RelKind::Lt => entry.tighten_hi(val, BoundKind::Open),
            RelKind::Eq => {
                entry.tighten_lo(val, BoundKind::Closed);
                entry.tighten_hi(val, BoundKind::Closed);
            }
            RelKind::Ne => {}
        }
    }
    ranges
        .into_iter()
        .filter_map(|(variable, range)| {
            range.is_empty().then_some(BoundConflict {
                variable,
                lower: range.lo,
                lower_strict: range.lo_kind.is_strict(),
                upper: range.hi,
                upper_strict: range.hi_kind.is_strict(),
            })
        })
        .collect()
}
