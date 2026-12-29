#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinearError {
    DimensionMismatch,
    Singular,
    NonFinite,
}

fn mat_get(mat: &[f64], n: usize, row: usize, col: usize) -> Result<f64, LinearError> {
    let idx = row
        .checked_mul(n)
        .and_then(|base| base.checked_add(col))
        .ok_or(LinearError::DimensionMismatch)?;
    mat.get(idx).copied().ok_or(LinearError::DimensionMismatch)
}

fn mat_set(mat: &mut [f64], n: usize, row: usize, col: usize, val: f64) -> Result<(), LinearError> {
    let idx = row
        .checked_mul(n)
        .and_then(|base| base.checked_add(col))
        .ok_or(LinearError::DimensionMismatch)?;
    let slot = mat.get_mut(idx).ok_or(LinearError::DimensionMismatch)?;
    *slot = val;
    Ok(())
}

fn swap_rows(
    mat: &mut [f64],
    rhs: &mut [f64],
    n: usize,
    r1: usize,
    r2: usize,
) -> Result<(), LinearError> {
    if r1 == r2 {
        return Ok(());
    }
    for col in 0..n {
        let a = mat_get(mat, n, r1, col)?;
        let b = mat_get(mat, n, r2, col)?;
        mat_set(mat, n, r1, col, b)?;
        mat_set(mat, n, r2, col, a)?;
    }
    let ra = *rhs.get(r1).ok_or(LinearError::DimensionMismatch)?;
    let rb = *rhs.get(r2).ok_or(LinearError::DimensionMismatch)?;
    if let Some(slot) = rhs.get_mut(r1) {
        *slot = rb;
    }
    if let Some(slot) = rhs.get_mut(r2) {
        *slot = ra;
    }
    Ok(())
}

pub(crate) fn solve_linear_system(
    n: usize,
    mat: &mut [f64],
    rhs: &mut [f64],
) -> Result<Vec<f64>, LinearError> {
    let expected = n.checked_mul(n).ok_or(LinearError::DimensionMismatch)?;
    if mat.len() != expected || rhs.len() != n {
        return Err(LinearError::DimensionMismatch);
    }
    if n == 0 {
        return Ok(Vec::new());
    }

    let mut max_entry = 0.0_f64;
    for &entry in mat.iter() {
        if !entry.is_finite() {
            return Err(LinearError::NonFinite);
        }
        let mag = entry.abs();
        if mag > max_entry {
            max_entry = mag;
        }
    }
    for &entry in rhs.iter() {
        if !entry.is_finite() {
            return Err(LinearError::NonFinite);
        }
    }
    let singular_tol = 1e-15 * max_entry.max(1.0);

    for k in 0..n {
        let mut pivot_row = k;
        let mut pivot_mag = mat_get(mat, n, k, k)?.abs();
        for row in k.saturating_add(1)..n {
            let cand = mat_get(mat, n, row, k)?.abs();
            if cand > pivot_mag {
                pivot_mag = cand;
                pivot_row = row;
            }
        }
        if !pivot_mag.is_finite() || pivot_mag <= singular_tol {
            return Err(LinearError::Singular);
        }
        swap_rows(mat, rhs, n, k, pivot_row)?;

        let pivot = mat_get(mat, n, k, k)?;
        let rhs_k = *rhs.get(k).ok_or(LinearError::DimensionMismatch)?;
        for row in k.saturating_add(1)..n {
            let factor = mat_get(mat, n, row, k)? / pivot;
            mat_set(mat, n, row, k, 0.0)?;
            for col in k.saturating_add(1)..n {
                let updated = mat_get(mat, n, row, col)? - factor * mat_get(mat, n, k, col)?;
                mat_set(mat, n, row, col, updated)?;
            }
            let rhs_row = *rhs.get(row).ok_or(LinearError::DimensionMismatch)?;
            if let Some(slot) = rhs.get_mut(row) {
                *slot = rhs_row - factor * rhs_k;
            }
        }
    }

    let mut sol = vec![0.0_f64; n];
    for row in (0..n).rev() {
        let mut sum = *rhs.get(row).ok_or(LinearError::DimensionMismatch)?;
        for col in row.saturating_add(1)..n {
            let x_col = *sol.get(col).ok_or(LinearError::DimensionMismatch)?;
            sum -= mat_get(mat, n, row, col)? * x_col;
        }
        let diag = mat_get(mat, n, row, row)?;
        let val = sum / diag;
        if !val.is_finite() {
            return Err(LinearError::NonFinite);
        }
        if let Some(slot) = sol.get_mut(row) {
            *slot = val;
        }
    }
    Ok(sol)
}
