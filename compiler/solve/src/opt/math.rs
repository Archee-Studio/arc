#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum MathError {
    #[error("invalid clamp bounds: lo={lo}, hi={hi}")]
    InvalidBounds { lo: f64, hi: f64 },
    #[error("non-finite value encountered")]
    NonFinite,
    #[error("interpolation grid requires at least 2 points, got {len}")]
    GridTooShort { len: usize },
    #[error("interpolation grid length mismatch: xs={xs}, ys={ys}")]
    LengthMismatch { xs: usize, ys: usize },
    #[error("interpolation grid is not strictly increasing at index {index}")]
    NotStrictlyIncreasing { index: usize },
    #[error("query {x} outside grid domain [{lo}, {hi}]")]
    OutOfDomain { x: f64, lo: f64, hi: f64 },
    #[error("2D table shape mismatch: expected {rows}x{cols}, got row {row} len {got}")]
    TableShapeMismatch {
        rows: usize,
        cols: usize,
        row: usize,
        got: usize,
    },
    #[error("Simpson integration requires a positive even panel count, got {n}")]
    InvalidIntervals { n: usize },
    #[error("non-finite integrand evaluation at x={x}")]
    NonFiniteIntegrand { x: f64 },
}

pub fn clamp(x: f64, lo: f64, hi: f64) -> Result<f64, MathError> {
    if !x.is_finite() || !lo.is_finite() || !hi.is_finite() {
        return Err(MathError::NonFinite);
    }
    if lo > hi {
        return Err(MathError::InvalidBounds { lo, hi });
    }
    Ok(x.clamp(lo, hi))
}

pub fn lerp(a: f64, b: f64, t: f64) -> Result<f64, MathError> {
    if !a.is_finite() || !b.is_finite() || !t.is_finite() {
        return Err(MathError::NonFinite);
    }
    if (b - a).abs() <= 0.0 {
        return Ok(a);
    }
    let out = a + t * (b - a);
    if !out.is_finite() {
        return Err(MathError::NonFinite);
    }
    Ok(out)
}

fn validate_grid(grid: &[f64]) -> Result<(f64, f64), MathError> {
    if grid.len() < 2 {
        return Err(MathError::GridTooShort { len: grid.len() });
    }
    for (idx, &val) in grid.iter().enumerate() {
        if !val.is_finite() {
            return Err(MathError::NonFinite);
        }
        if let Some(prev) = idx.checked_sub(1).and_then(|p| grid.get(p))
            && val <= *prev
        {
            return Err(MathError::NotStrictlyIncreasing { index: idx });
        }
    }
    let lo = grid.first().copied().unwrap_or(0.0);
    let hi = grid.last().copied().unwrap_or(0.0);
    Ok((lo, hi))
}

fn bracket_index(grid: &[f64], x: f64) -> Result<(usize, f64), MathError> {
    let (lo, hi) = validate_grid(grid)?;
    if !x.is_finite() {
        return Err(MathError::NonFinite);
    }
    if x < lo || x > hi {
        return Err(MathError::OutOfDomain { x, lo, hi });
    }
    let pos = grid.partition_point(|&xi| xi < x);
    let i0 = if pos == 0 {
        0
    } else if pos >= grid.len() {
        grid.len().saturating_sub(2)
    } else {
        pos - 1
    };
    let x0 = grid.get(i0).copied().unwrap_or(lo);
    let x1 = grid.get(i0 + 1).copied().unwrap_or(hi);
    let t = (x - x0) / (x1 - x0);
    Ok((i0, t))
}

pub fn interp1d(xs: &[f64], ys: &[f64], x: f64) -> Result<f64, MathError> {
    if xs.len() != ys.len() {
        return Err(MathError::LengthMismatch {
            xs: xs.len(),
            ys: ys.len(),
        });
    }
    for &y in ys {
        if !y.is_finite() {
            return Err(MathError::NonFinite);
        }
    }
    let (i0, t) = bracket_index(xs, x)?;
    let y0 = ys.get(i0).copied().unwrap_or(0.0);
    let y1 = ys.get(i0 + 1).copied().unwrap_or(0.0);
    lerp(y0, y1, t)
}

pub fn interp2d<R: AsRef<[f64]>>(
    xs: &[f64],
    ys: &[f64],
    table: &[R],
    x: f64,
    y: f64,
) -> Result<f64, MathError> {
    let (ix, tx) = bracket_index(xs, x)?;
    let (iy, ty) = bracket_index(ys, y)?;
    if table.len() != xs.len() {
        return Err(MathError::TableShapeMismatch {
            rows: xs.len(),
            cols: ys.len(),
            row: 0,
            got: table.len(),
        });
    }
    for (row_idx, row) in table.iter().enumerate() {
        let slice = row.as_ref();
        if slice.len() != ys.len() {
            return Err(MathError::TableShapeMismatch {
                rows: xs.len(),
                cols: ys.len(),
                row: row_idx,
                got: slice.len(),
            });
        }
        for &val in slice {
            if !val.is_finite() {
                return Err(MathError::NonFinite);
            }
        }
    }
    let r0 = table.get(ix).map(AsRef::as_ref).unwrap_or(&[]);
    let r1 = table.get(ix + 1).map(AsRef::as_ref).unwrap_or(&[]);
    let z00 = r0.get(iy).copied().unwrap_or(0.0);
    let z01 = r0.get(iy + 1).copied().unwrap_or(0.0);
    let z10 = r1.get(iy).copied().unwrap_or(0.0);
    let z11 = r1.get(iy + 1).copied().unwrap_or(0.0);
    let q0 = lerp(z00, z01, ty)?;
    let q1 = lerp(z10, z11, ty)?;
    lerp(q0, q1, tx)
}

pub fn integrate_simpson<F>(mut f: F, a: f64, b: f64, n: usize) -> Result<f64, MathError>
where
    F: FnMut(f64) -> f64,
{
    if !a.is_finite() || !b.is_finite() {
        return Err(MathError::NonFinite);
    }
    if n < 2 || !n.is_multiple_of(2) {
        return Err(MathError::InvalidIntervals { n });
    }
    let n_u32 = u32::try_from(n)
        .ok()
        .ok_or(MathError::InvalidIntervals { n })?;
    let h = (b - a) / f64::from(n_u32);
    let mut sum = 0.0;
    for i in 0..=n {
        let i_u32 = u32::try_from(i)
            .ok()
            .ok_or(MathError::InvalidIntervals { n })?;
        let x = if i == n { b } else { a + f64::from(i_u32) * h };
        let fx = f(x);
        if !fx.is_finite() {
            return Err(MathError::NonFiniteIntegrand { x });
        }
        let weight = if i == 0 || i == n {
            1.0
        } else if i.is_multiple_of(2) {
            2.0
        } else {
            4.0
        };
        sum += weight * fx;
    }
    let integral = sum * h / 3.0;
    if !integral.is_finite() {
        return Err(MathError::NonFinite);
    }
    Ok(integral)
}
