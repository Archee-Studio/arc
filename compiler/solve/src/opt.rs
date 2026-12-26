mod dual;
mod iso_series;
mod math;
mod pareto;

pub use dual::{AdError, Dual, gradient, jacobian};
pub use iso_series::{IsoError, IsoSeries, ceil_std, nearest, series_values};
pub use math::{MathError, clamp, integrate_simpson, interp1d, interp2d, lerp};
pub use pareto::{ParetoError, dominates, pareto_front};

pub const MAX_ITERS: usize = 512;
pub const DEFAULT_TOL: f64 = 1e-12;

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum OptError {
    #[error("invalid bracket [{a}, {b}]")]
    InvalidBracket { a: f64, b: f64 },
    #[error("root is not bracketed: f(a)={fa}, f(b)={fb}")]
    NotBracketed { fa: f64, fb: f64 },
    #[error("non-finite evaluation at x={x}")]
    NonFiniteEval { x: f64 },
    #[error("non-finite evaluation or input vector")]
    NonFiniteVector,
    #[error("dimension mismatch: x0 has {x_len}, bounds has {bounds_len}")]
    DimensionMismatch { x_len: usize, bounds_len: usize },
    #[error("optimization requires at least one variable")]
    EmptyDimensions,
    #[error("tolerance must be finite and positive, got {tol}")]
    InvalidTolerance { tol: f64 },
    #[error("max_iters must be positive")]
    InvalidIterations,
    #[error("solver did not converge in {iters} iterations (residual={residual})")]
    NoConvergence { iters: usize, residual: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OptResult1D {
    pub x: f64,
    pub fx: f64,
    pub iters: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OptResultNd {
    pub x: Vec<f64>,
    pub fx: f64,
    pub iters: usize,
}

fn validate_controls(tol: f64, max_iters: usize) -> Result<(), OptError> {
    if !tol.is_finite() || tol <= 0.0 {
        return Err(OptError::InvalidTolerance { tol });
    }
    if max_iters == 0 {
        return Err(OptError::InvalidIterations);
    }
    Ok(())
}

fn eval_1d<F: FnMut(f64) -> f64>(f: &mut F, x: f64) -> Result<f64, OptError> {
    let fx = f(x);
    if !fx.is_finite() {
        return Err(OptError::NonFiniteEval { x });
    }
    Ok(fx)
}

struct BrentState {
    a: f64,
    b: f64,
    c: f64,
    fa: f64,
    fb: f64,
    fc: f64,
    d: f64,
    e: f64,
}

fn brent_step(s: &BrentState, xm: f64, tol1: f64) -> (f64, f64) {
    if s.e.abs() >= tol1 && s.fa.abs() > s.fb.abs() {
        let ratio = s.fb / s.fa;
        let (p, q) = if (s.a - s.c).abs() <= 0.0 {
            (2.0 * xm * ratio, 1.0 - ratio)
        } else {
            let q0 = s.fa / s.fc;
            let r = s.fb / s.fc;
            let p_num = ratio * (2.0 * xm * q0 * (q0 - r) - (s.b - s.a) * (r - 1.0));
            let q_den = (q0 - 1.0) * (r - 1.0) * (ratio - 1.0);
            (p_num, q_den)
        };
        let (p, q) = if p > 0.0 { (p, -q) } else { (-p, q) };
        let cond1 = 2.0 * p < 3.0 * xm * q - (tol1 * q).abs();
        let cond2 = 2.0 * p < (s.e * q).abs();
        if cond1 && cond2 && q.abs() > 0.0 {
            return (p / q, s.d);
        }
    }
    (xm, xm)
}

pub fn root_brent<F>(mut f: F, a: f64, b: f64, tol: f64, max_iters: usize) -> Result<f64, OptError>
where
    F: FnMut(f64) -> f64,
{
    validate_controls(tol, max_iters)?;
    if !a.is_finite() || !b.is_finite() {
        return Err(OptError::InvalidBracket { a, b });
    }
    let fa = eval_1d(&mut f, a)?;
    let fb = eval_1d(&mut f, b)?;
    if fa.abs() <= 0.0 {
        return Ok(a);
    }
    if fb.abs() <= 0.0 {
        return Ok(b);
    }
    if (fa > 0.0 && fb > 0.0) || (fa < 0.0 && fb < 0.0) {
        return Err(OptError::NotBracketed { fa, fb });
    }

    let mut s = BrentState {
        a,
        b,
        c: b,
        fa,
        fb,
        fc: fb,
        d: b - a,
        e: b - a,
    };

    for _ in 0..max_iters {
        if (s.fb > 0.0 && s.fc > 0.0) || (s.fb < 0.0 && s.fc < 0.0) {
            s.c = s.a;
            s.fc = s.fa;
            s.d = s.b - s.a;
            s.e = s.d;
        }
        if s.fc.abs() < s.fb.abs() {
            s.a = s.b;
            s.b = s.c;
            s.c = s.a;
            s.fa = s.fb;
            s.fb = s.fc;
            s.fc = s.fa;
        }
        let tol1 = 2.0 * f64::EPSILON * s.b.abs() + 0.5 * tol;
        let xm = 0.5 * (s.c - s.b);
        if xm.abs() <= tol1 || s.fb.abs() <= 0.0 {
            return Ok(s.b);
        }
        let (next_d, next_e) = brent_step(&s, xm, tol1);
        s.d = next_d;
        s.e = next_e;
        s.a = s.b;
        s.fa = s.fb;
        s.b += if s.d.abs() > tol1 {
            s.d
        } else if xm > 0.0 {
            tol1
        } else {
            -tol1
        };
        s.fb = eval_1d(&mut f, s.b)?;
    }

    Err(OptError::NoConvergence {
        iters: max_iters,
        residual: s.fb.abs(),
    })
}

pub fn minimize_bounded<F>(
    mut f: F,
    lo: f64,
    hi: f64,
    tol: f64,
    max_iters: usize,
) -> Result<OptResult1D, OptError>
where
    F: FnMut(f64) -> f64,
{
    validate_controls(tol, max_iters)?;
    if !lo.is_finite() || !hi.is_finite() || lo >= hi {
        return Err(OptError::InvalidBracket { a: lo, b: hi });
    }
    let ratio = 0.5 * (3.0 - 5.0_f64.sqrt());
    let mut a = lo;
    let mut b = hi;
    let mut c = a + ratio * (b - a);
    let mut d = b - ratio * (b - a);
    let mut fc = eval_1d(&mut f, c)?;
    let mut fd = eval_1d(&mut f, d)?;

    for iter in 0..max_iters {
        let stop_tol = tol.max(2.0 * f64::EPSILON * (a.abs() + b.abs()));
        if (b - a) <= stop_tol {
            let mut best_x = if fc <= fd { c } else { d };
            let mut best_f = fc.min(fd);
            let f_lo = eval_1d(&mut f, lo)?;
            if f_lo < best_f {
                best_x = lo;
                best_f = f_lo;
            }
            let f_hi = eval_1d(&mut f, hi)?;
            if f_hi < best_f {
                best_x = hi;
                best_f = f_hi;
            }
            return Ok(OptResult1D {
                x: best_x,
                fx: best_f,
                iters: iter,
            });
        }
        if fc <= fd {
            b = d;
            d = c;
            fd = fc;
            c = a + ratio * (b - a);
            fc = eval_1d(&mut f, c)?;
        } else {
            a = c;
            c = d;
            fc = fd;
            d = b - ratio * (b - a);
            fd = eval_1d(&mut f, d)?;
        }
    }

    Err(OptError::NoConvergence {
        iters: max_iters,
        residual: b - a,
    })
}

fn clamp_vec(v: &[f64], bounds: &[(f64, f64)]) -> Vec<f64> {
    v.iter()
        .zip(bounds.iter())
        .map(|(&val, &(lo, hi))| val.clamp(lo, hi))
        .collect()
}

fn eval_nd<F: FnMut(&[f64]) -> f64>(f: &mut F, x: &[f64]) -> Result<f64, OptError> {
    let val = f(x);
    if !val.is_finite() {
        return Err(OptError::NonFiniteVector);
    }
    Ok(val)
}

fn build_simplex<F: FnMut(&[f64]) -> f64>(
    f: &mut F,
    x0: &[f64],
    bounds: &[(f64, f64)],
) -> Result<Vec<(Vec<f64>, f64)>, OptError> {
    let n = x0.len();
    let mut simplex = Vec::with_capacity(n + 1);
    let base = clamp_vec(x0, bounds);
    let f_base = eval_nd(f, &base)?;
    simplex.push((base.clone(), f_base));

    for dim in 0..n {
        let mut vertex = base.clone();
        if let (Some(coord), Some(&(lo, hi))) = (vertex.get_mut(dim), bounds.get(dim)) {
            let step = 0.05 * (hi - lo);
            let shifted = *coord + step;
            *coord = if shifted <= hi {
                shifted
            } else {
                *coord - step
            }
            .clamp(lo, hi);
        }
        let fv = eval_nd(f, &vertex)?;
        simplex.push((vertex, fv));
    }
    Ok(simplex)
}

fn simplex_spread(simplex: &[(Vec<f64>, f64)]) -> (f64, f64) {
    let (best, f_best) = match simplex.first() {
        Some((v, fv)) => (v.as_slice(), *fv),
        None => return (f64::INFINITY, f64::INFINITY),
    };
    let f_worst = simplex.last().map_or(f_best, |(_, fv)| *fv);
    let mut diam = 0.0_f64;
    for (v, _) in simplex.iter().skip(1) {
        let dist = v
            .iter()
            .zip(best.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f64, f64::max);
        diam = diam.max(dist);
    }
    ((f_worst - f_best).abs(), diam)
}

fn simplex_centroid(simplex: &[(Vec<f64>, f64)], n: usize) -> Vec<f64> {
    let mut centroid = vec![0.0; n];
    let count = u32::try_from(n).map_or(1.0, f64::from);
    for (vertex, _) in simplex.iter().take(n) {
        for (acc, &coord) in centroid.iter_mut().zip(vertex.iter()) {
            *acc += coord;
        }
    }
    for acc in &mut centroid {
        *acc /= count;
    }
    centroid
}

fn affine_clamped(centroid: &[f64], worst: &[f64], coeff: f64, bounds: &[(f64, f64)]) -> Vec<f64> {
    centroid
        .iter()
        .zip(worst.iter())
        .zip(bounds.iter())
        .map(|((&c, &w), &(lo, hi))| (c + coeff * (c - w)).clamp(lo, hi))
        .collect()
}

fn validate_nd(x0: &[f64], bounds: &[(f64, f64)]) -> Result<(), OptError> {
    if x0.is_empty() {
        return Err(OptError::EmptyDimensions);
    }
    if x0.len() != bounds.len() {
        return Err(OptError::DimensionMismatch {
            x_len: x0.len(),
            bounds_len: bounds.len(),
        });
    }
    for (&x, &(lo, hi)) in x0.iter().zip(bounds.iter()) {
        if !x.is_finite() || !lo.is_finite() || !hi.is_finite() {
            return Err(OptError::NonFiniteVector);
        }
        if lo >= hi {
            return Err(OptError::InvalidBracket { a: lo, b: hi });
        }
    }
    Ok(())
}

fn nelder_mead_step<F: FnMut(&[f64]) -> f64>(
    f: &mut F,
    simplex: &mut [(Vec<f64>, f64)],
    bounds: &[(f64, f64)],
    n: usize,
) -> Result<(), OptError> {
    let centroid = simplex_centroid(simplex, n);
    let f_best = simplex.first().map_or(f64::INFINITY, |v| v.1);
    let f_second = simplex.get(n - 1).map_or(f64::INFINITY, |v| v.1);
    let worst = simplex.last().map(|v| v.0.as_slice()).unwrap_or(&[]);
    let f_worst = simplex.last().map_or(f64::INFINITY, |v| v.1);

    let xr = affine_clamped(&centroid, worst, 1.0, bounds);
    let fr = eval_nd(f, &xr)?;

    if fr < f_best {
        let xe = affine_clamped(&centroid, worst, 2.0, bounds);
        let fe = eval_nd(f, &xe)?;
        if let Some(slot) = simplex.last_mut() {
            *slot = if fe < fr { (xe, fe) } else { (xr, fr) };
        }
        return Ok(());
    }
    if fr < f_second {
        if let Some(slot) = simplex.last_mut() {
            *slot = (xr, fr);
        }
        return Ok(());
    }
    let candidate = if fr < f_worst {
        affine_clamped(&centroid, &xr, -0.5, bounds)
    } else {
        affine_clamped(&centroid, worst, -0.5, bounds)
    };
    let fc = eval_nd(f, &candidate)?;
    if fc < f_worst.min(fr) {
        if let Some(slot) = simplex.last_mut() {
            *slot = (candidate, fc);
        }
        return Ok(());
    }
    shrink_simplex(f, simplex, bounds)
}

pub fn minimize_nelder_mead_bounded<F>(
    mut f: F,
    x0: &[f64],
    bounds: &[(f64, f64)],
    tol: f64,
    max_iters: usize,
) -> Result<OptResultNd, OptError>
where
    F: FnMut(&[f64]) -> f64,
{
    validate_controls(tol, max_iters)?;
    validate_nd(x0, bounds)?;

    let n = x0.len();
    let mut simplex = build_simplex(&mut f, x0, bounds)?;
    for iter in 0..max_iters {
        simplex.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (f_spread, diam) = simplex_spread(&simplex);
        if f_spread <= tol && diam <= tol {
            let (best_x, best_f) = simplex.first().cloned().unwrap_or_default();
            return Ok(OptResultNd {
                x: best_x,
                fx: best_f,
                iters: iter,
            });
        }
        nelder_mead_step(&mut f, &mut simplex, bounds, n)?;
    }

    simplex.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (f_spread, diam) = simplex_spread(&simplex);
    Err(OptError::NoConvergence {
        iters: max_iters,
        residual: f_spread.max(diam),
    })
}

fn shrink_simplex<F: FnMut(&[f64]) -> f64>(
    f: &mut F,
    simplex: &mut [(Vec<f64>, f64)],
    bounds: &[(f64, f64)],
) -> Result<(), OptError> {
    let best_vec = simplex.first().map(|v| v.0.clone()).unwrap_or_default();
    for (vertex, fv) in simplex.iter_mut().skip(1) {
        for ((coord, &b_coord), &(lo, hi)) in
            vertex.iter_mut().zip(best_vec.iter()).zip(bounds.iter())
        {
            *coord = (b_coord + 0.5 * (*coord - b_coord)).clamp(lo, hi);
        }
        *fv = eval_nd(f, vertex)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "opt.test.rs"]
mod tests;
