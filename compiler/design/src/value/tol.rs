use arc_syntax::{Dims, Op, unit};

use crate::eval::{format_tol_fit, parse_tol_fit};
use crate::value::Quantity;

fn tol_of(q: &Quantity) -> Option<(f64, f64)> {
    q.fit.as_deref().and_then(parse_tol_fit)
}

fn format_for(lo: f64, hi: f64, dims: Dims, out_unit: Option<&str>) -> Option<String> {
    if !lo.is_finite() || !hi.is_finite() {
        return None;
    }
    let scale = lo.abs().max(hi.abs());
    if scale < 1e-12 {
        return None;
    }
    let unit_name = if dims == [0; 5] { None } else { out_unit };
    Some(format_tol_fit(lo, hi, unit_name))
}

pub(super) fn combine_tol(
    op: Op,
    a: &Quantity,
    b: &Quantity,
    out_base: f64,
    out_dims: Dims,
    out_unit: Option<&str>,
) -> Option<String> {
    let at = tol_of(a);
    let bt = tol_of(b);
    if at.is_none() && bt.is_none() {
        return None;
    }
    let (a_lo, a_hi) = at.unwrap_or((0.0, 0.0));
    let (b_lo, b_hi) = bt.unwrap_or((0.0, 0.0));
    let (lo, hi) = match op {
        Op::Add => (a_lo + b_lo, a_hi + b_hi),
        Op::Sub => (a_lo - b_hi, a_hi - b_lo),
        Op::Mul => {
            let xs = [a.base + a_lo, a.base + a_hi];
            let ys = [b.base + b_lo, b.base + b_hi];
            let mut min = f64::INFINITY;
            let mut max = f64::NEG_INFINITY;
            for x in xs {
                for y in ys {
                    let p = x * y;
                    min = min.min(p);
                    max = max.max(p);
                }
            }
            (min - out_base, max - out_base)
        }
        Op::Div => {
            let d_lo = b.base + b_lo;
            let d_hi = b.base + b_hi;
            if d_lo <= 0.0 && d_hi >= 0.0 {
                return None;
            }
            let xs = [a.base + a_lo, a.base + a_hi];
            let ys = [d_lo, d_hi];
            let mut min = f64::INFINITY;
            let mut max = f64::NEG_INFINITY;
            for x in xs {
                for y in ys {
                    let q = x / y;
                    min = min.min(q);
                    max = max.max(q);
                }
            }
            (min - out_base, max - out_base)
        }
        _ => return None,
    };
    let resolved_unit = out_unit.filter(|name| unit(name).is_some());
    format_for(lo, hi, out_dims, resolved_unit)
}

pub(super) fn scale_tol_neg(a: &Quantity) -> Option<String> {
    let (lo, hi) = tol_of(a)?;
    format_for(-hi, -lo, a.dims, a.unit.as_deref())
}

pub(super) fn affine_unit(q: &Quantity) -> Option<arc_syntax::Unit> {
    q.unit.as_deref().and_then(unit).filter(|u| u.is_affine())
}

pub(super) fn abs_temp(q: &Quantity) -> bool {
    affine_unit(q).is_some() || (q.worked && q.unit.as_deref() == Some("K"))
}

pub(super) const fn temp_kelvin(q: &Quantity) -> f64 {
    q.base
}

pub(super) fn norm_temp(q: &Quantity) -> (f64, Option<String>) {
    if affine_unit(q).is_some() {
        (q.base, Some("K".to_owned()))
    } else {
        (q.base, q.unit.clone())
    }
}
