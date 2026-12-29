use crate::math::dual::Dual;
use crate::math::error::MathError;
use crate::math::interval::Interval;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NewtonResult {
    pub root: f64,
    pub residual: f64,
    pub iterations: usize,
    pub bracket: Interval,
}

fn same_sign(a: f64, b: f64) -> bool {
    a.is_sign_positive() == b.is_sign_positive()
}

fn midpoint(a: f64, b: f64) -> f64 {
    let span = b - a;
    if span.is_finite() {
        a + 0.5 * span
    } else {
        0.5 * a + 0.5 * b
    }
}

pub fn newton_solve_1d<F>(
    mut f: F,
    lo: f64,
    hi: f64,
    tol: f64,
    max_iter: usize,
) -> Result<NewtonResult, MathError>
where
    F: FnMut(Dual) -> Dual,
{
    if !lo.is_finite() || !hi.is_finite() || lo >= hi {
        return Err(MathError::InvalidInterval { lo, hi });
    }
    if !tol.is_finite() || tol <= 0.0 || max_iter == 0 {
        return Err(MathError::DomainError {
            op: "newton_solve_1d",
        });
    }

    let mut a = lo;
    let mut b = hi;
    let mut fa = f(Dual::constant(a)).val;
    let fb = f(Dual::constant(b)).val;
    if !fa.is_finite() || !fb.is_finite() {
        return Err(MathError::NonFinite);
    }
    if fa.abs() <= tol {
        return Ok(NewtonResult {
            root: a,
            residual: fa,
            iterations: 0,
            bracket: Interval::new(a, b)?,
        });
    }
    if fb.abs() <= tol {
        return Ok(NewtonResult {
            root: b,
            residual: fb,
            iterations: 0,
            bracket: Interval::new(a, b)?,
        });
    }
    if same_sign(fa, fb) {
        return Err(MathError::InvalidBracket { fa, fb });
    }

    let mut x = midpoint(a, b);
    let mut last_res = fa;
    for iter in 1..=max_iter {
        let d = f(Dual::var(x));
        if !d.val.is_finite() {
            return Err(MathError::NonFinite);
        }
        last_res = d.val;
        if d.val.abs() <= tol || (b - a) <= tol * (1.0 + x.abs()) {
            return Ok(NewtonResult {
                root: x,
                residual: d.val,
                iterations: iter,
                bracket: Interval::new(a, b)?,
            });
        }
        if same_sign(fa, d.val) {
            a = x;
            fa = d.val;
        } else {
            b = x;
        }
        let next = if d.der.is_finite() && d.der.abs() > 1e-15 {
            let candidate = x - d.val / d.der;
            if candidate > a && candidate < b && candidate.is_finite() {
                candidate
            } else {
                midpoint(a, b)
            }
        } else {
            midpoint(a, b)
        };
        if next == x {
            return Ok(NewtonResult {
                root: x,
                residual: d.val,
                iterations: iter,
                bracket: Interval::new(a, b)?,
            });
        }
        x = next;
    }

    Err(MathError::SolverDidNotConverge {
        iterations: max_iter,
        residual: last_res,
    })
}
