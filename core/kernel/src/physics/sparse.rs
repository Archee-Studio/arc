use crate::physics::error::PhysicsError;

#[derive(Debug, Clone, PartialEq)]
pub struct LinearSolveReport {
    pub solution: Vec<f64>,
    pub iterations: usize,
    pub relative_residual: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CsrMatrix {
    n_rows: usize,
    n_cols: usize,
    row_ptr: Vec<usize>,
    col_idx: Vec<usize>,
    values: Vec<f64>,
}

impl CsrMatrix {
    pub fn from_triplets(
        n_rows: usize,
        n_cols: usize,
        triplets: &[(usize, usize, f64)],
    ) -> Result<Self, PhysicsError> {
        let mut sorted = Vec::with_capacity(triplets.len());
        for &(r, c, v) in triplets {
            if r >= n_rows {
                return Err(PhysicsError::IndexOutOfBounds { index: r, size: n_rows });
            }
            if c >= n_cols {
                return Err(PhysicsError::IndexOutOfBounds { index: c, size: n_cols });
            }
            if !v.is_finite() {
                return Err(PhysicsError::NonFiniteValue { context: "csr triplet" });
            }
            sorted.push((r, c, v));
        }
        sorted.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let mut row_ptr = vec![0usize; n_rows.saturating_add(1)];
        let mut col_idx = Vec::with_capacity(sorted.len());
        let mut values = Vec::with_capacity(sorted.len());

        let mut current_row = 0usize;
        for (r, c, v) in sorted {
            while current_row < r {
                current_row = current_row.saturating_add(1);
                if let Some(slot) = row_ptr.get_mut(current_row) {
                    *slot = col_idx.len();
                }
            }
            let same_col = col_idx.last().copied() == Some(c)
                && row_ptr.get(r).copied().is_some_and(|start| col_idx.len() > start);
            if same_col {
                if let Some(last) = values.last_mut() {
                    *last += v;
                }
            } else {
                col_idx.push(c);
                values.push(v);
            }
        }
        while current_row < n_rows {
            current_row = current_row.saturating_add(1);
            if let Some(slot) = row_ptr.get_mut(current_row) {
                *slot = col_idx.len();
            }
        }

        Ok(Self {
            n_rows,
            n_cols,
            row_ptr,
            col_idx,
            values,
        })
    }

    #[must_use]
    pub const fn n_rows(&self) -> usize {
        self.n_rows
    }

    #[must_use]
    pub const fn n_cols(&self) -> usize {
        self.n_cols
    }

    #[must_use]
    pub fn nnz(&self) -> usize {
        self.values.len()
    }

    #[must_use]
    pub fn row_ptr(&self) -> &[usize] {
        &self.row_ptr
    }

    #[must_use]
    pub fn col_idx(&self) -> &[usize] {
        &self.col_idx
    }

    #[must_use]
    pub fn values(&self) -> &[f64] {
        &self.values
    }

    #[must_use]
    pub fn get(&self, row: usize, col: usize) -> f64 {
        let (Some(&start), Some(&end)) = (self.row_ptr.get(row), self.row_ptr.get(row.saturating_add(1))) else {
            return 0.0;
        };
        let (Some(cols), Some(vals)) = (self.col_idx.get(start..end), self.values.get(start..end)) else {
            return 0.0;
        };
        match cols.binary_search(&col) {
            Ok(pos) => vals.get(pos).copied().unwrap_or(0.0),
            Err(_) => 0.0,
        }
    }

    pub fn diagonal(&self) -> Result<Vec<f64>, PhysicsError> {
        if self.n_rows != self.n_cols {
            return Err(PhysicsError::NotSquare {
                rows: self.n_rows,
                cols: self.n_cols,
            });
        }
        let mut diag = Vec::with_capacity(self.n_rows);
        for r in 0..self.n_rows {
            diag.push(self.get(r, r));
        }
        Ok(diag)
    }

    pub fn matvec_into(&self, x: &[f64], y: &mut [f64]) -> Result<(), PhysicsError> {
        if x.len() != self.n_cols {
            return Err(PhysicsError::DimensionMismatch {
                expected: self.n_cols,
                got: x.len(),
            });
        }
        if y.len() != self.n_rows {
            return Err(PhysicsError::DimensionMismatch {
                expected: self.n_rows,
                got: y.len(),
            });
        }
        for (r, y_val) in y.iter_mut().enumerate() {
            let (Some(&start), Some(&end)) = (self.row_ptr.get(r), self.row_ptr.get(r.saturating_add(1))) else {
                return Err(PhysicsError::IndexOutOfBounds { index: r, size: self.n_rows });
            };
            let (Some(cols), Some(vals)) = (self.col_idx.get(start..end), self.values.get(start..end)) else {
                return Err(PhysicsError::IndexOutOfBounds { index: end, size: self.values.len() });
            };
            let mut sum = 0.0;
            for (&c, &a) in cols.iter().zip(vals.iter()) {
                let Some(&xv) = x.get(c) else {
                    return Err(PhysicsError::IndexOutOfBounds { index: c, size: x.len() });
                };
                sum += a * xv;
            }
            *y_val = sum;
        }
        Ok(())
    }

    pub fn matvec(&self, x: &[f64]) -> Result<Vec<f64>, PhysicsError> {
        let mut y = vec![0.0; self.n_rows];
        self.matvec_into(x, &mut y)?;
        Ok(y)
    }

    pub fn is_symmetric(&self, tol: f64) -> Result<bool, PhysicsError> {
        if !tol.is_finite() || tol < 0.0 {
            return Err(PhysicsError::InvalidParameter { name: "tol", value: tol });
        }
        if self.n_rows != self.n_cols {
            return Ok(false);
        }
        for r in 0..self.n_rows {
            let (Some(&start), Some(&end)) = (self.row_ptr.get(r), self.row_ptr.get(r.saturating_add(1))) else {
                return Err(PhysicsError::IndexOutOfBounds { index: r, size: self.n_rows });
            };
            let (Some(cols), Some(vals)) = (self.col_idx.get(start..end), self.values.get(start..end)) else {
                return Err(PhysicsError::IndexOutOfBounds { index: end, size: self.values.len() });
            };
            for (&c, &v) in cols.iter().zip(vals.iter()) {
                let vt = self.get(c, r);
                let scale = v.abs().max(vt.abs());
                if (v - vt).abs() > tol * scale {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    pub fn to_dense(&self) -> Result<Vec<f64>, PhysicsError> {
        let len = self.n_rows.checked_mul(self.n_cols).ok_or(PhysicsError::DimensionMismatch {
            expected: usize::MAX,
            got: self.n_rows,
        })?;
        let mut dense = vec![0.0; len];
        for r in 0..self.n_rows {
            let (Some(&start), Some(&end)) = (self.row_ptr.get(r), self.row_ptr.get(r.saturating_add(1))) else {
                return Err(PhysicsError::IndexOutOfBounds { index: r, size: self.n_rows });
            };
            let (Some(cols), Some(vals)) = (self.col_idx.get(start..end), self.values.get(start..end)) else {
                return Err(PhysicsError::IndexOutOfBounds { index: end, size: self.values.len() });
            };
            let row_offset = r.saturating_mul(self.n_cols);
            for (&c, &v) in cols.iter().zip(vals.iter()) {
                if let Some(cell) = dense.get_mut(row_offset.saturating_add(c)) {
                    *cell = v;
                }
            }
        }
        Ok(dense)
    }
}

#[must_use]
pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b.iter()).map(|(&x, &y)| x * y).sum()
}

#[must_use]
pub fn vec_norm(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

pub fn pcg_solve(
    a: &CsrMatrix,
    b: &[f64],
    tol: f64,
    max_iter: usize,
) -> Result<LinearSolveReport, PhysicsError> {
    if a.n_rows != a.n_cols {
        return Err(PhysicsError::NotSquare {
            rows: a.n_rows,
            cols: a.n_cols,
        });
    }
    let n = a.n_rows;
    if b.len() != n {
        return Err(PhysicsError::DimensionMismatch { expected: n, got: b.len() });
    }
    if !tol.is_finite() || tol <= 0.0 {
        return Err(PhysicsError::InvalidParameter { name: "tol", value: tol });
    }
    if max_iter == 0 {
        return Err(PhysicsError::InvalidParameter { name: "max_iter", value: 0.0 });
    }
    for &bv in b {
        if !bv.is_finite() {
            return Err(PhysicsError::NonFiniteValue { context: "rhs vector" });
        }
    }
    if n == 0 {
        return Ok(LinearSolveReport {
            solution: Vec::new(),
            iterations: 0,
            relative_residual: 0.0,
        });
    }
    if !a.is_symmetric(1e-9)? {
        return Err(PhysicsError::NotSymmetric { tol: 1e-9 });
    }

    let diag = a.diagonal()?;
    let mut inv_diag = Vec::with_capacity(n);
    let mut max_diag = 0.0_f64;
    for (i, &d) in diag.iter().enumerate() {
        if !d.is_finite() || d <= 0.0 {
            return Err(PhysicsError::NotPositiveDefinite { index: i });
        }
        if d > max_diag {
            max_diag = d;
        }
        inv_diag.push(1.0 / d);
    }

    let b_norm = vec_norm(b);
    if b_norm == 0.0 {
        return Ok(LinearSolveReport {
            solution: vec![0.0; n],
            iterations: 0,
            relative_residual: 0.0,
        });
    }

    let mut x = vec![0.0; n];
    let mut r = b.to_vec();
    let mut z: Vec<f64> = r.iter().zip(inv_diag.iter()).map(|(&rv, &id)| rv * id).collect();
    let mut p = z.clone();
    let mut rz_old = dot(&r, &z);
    if !rz_old.is_finite() || rz_old < 0.0 {
        return Err(PhysicsError::NotPositiveDefinite { index: 0 });
    }

    let mut ap = vec![0.0; n];
    let mut iterations = 0usize;
    for iter in 0..max_iter {
        a.matvec_into(&p, &mut ap)?;
        let pap = dot(&p, &ap);
        let p_norm_sq = dot(&p, &p);
        if !pap.is_finite() || !p_norm_sq.is_finite() || p_norm_sq == 0.0 {
            return Err(PhysicsError::SingularMatrix { pivot: iter });
        }
        let rayleigh = pap / p_norm_sq;
        if !rayleigh.is_finite() || rayleigh <= 1e-30 * max_diag {
            return Err(PhysicsError::SingularMatrix { pivot: iter });
        }
        let alpha = rz_old / pap;
        if !alpha.is_finite() {
            return Err(PhysicsError::NonFiniteValue { context: "pcg alpha" });
        }
        for ((xv, &pv), (rv, &apv)) in x.iter_mut().zip(p.iter()).zip(r.iter_mut().zip(ap.iter())) {
            *xv += alpha * pv;
            *rv -= alpha * apv;
        }
        iterations = iter.saturating_add(1);
        let rel = vec_norm(&r) / b_norm;
        if !rel.is_finite() {
            return Err(PhysicsError::NonFiniteValue { context: "pcg residual" });
        }
        if rel <= tol {
            break;
        }
        for ((zv, &rv), &id) in z.iter_mut().zip(r.iter()).zip(inv_diag.iter()) {
            *zv = rv * id;
        }
        let rz_new = dot(&r, &z);
        if !rz_new.is_finite() || rz_old == 0.0 {
            return Err(PhysicsError::NotPositiveDefinite { index: iter });
        }
        let beta = rz_new / rz_old;
        for (pv, &zv) in p.iter_mut().zip(z.iter()) {
            *pv = zv + beta * *pv;
        }
        rz_old = rz_new;
    }

    a.matvec_into(&x, &mut ap)?;
    let res_norm = ap
        .iter()
        .zip(b.iter())
        .map(|(&axv, &bv)| {
            let d = bv - axv;
            d * d
        })
        .sum::<f64>()
        .sqrt();
    let rel_res = res_norm / b_norm;
    if !rel_res.is_finite() || rel_res > tol {
        return Err(PhysicsError::DidNotConverge {
            iterations,
            residual: rel_res,
        });
    }

    Ok(LinearSolveReport {
        solution: x,
        iterations,
        relative_residual: rel_res,
    })
}

pub fn solve_dense(
    n: usize,
    a: &[f64],
    b: &[f64],
    pivot_tol: f64,
) -> Result<LinearSolveReport, PhysicsError> {
    let expected_len = n.checked_mul(n).ok_or(PhysicsError::DimensionMismatch {
        expected: usize::MAX,
        got: a.len(),
    })?;
    if a.len() != expected_len {
        return Err(PhysicsError::DimensionMismatch {
            expected: expected_len,
            got: a.len(),
        });
    }
    if b.len() != n {
        return Err(PhysicsError::DimensionMismatch { expected: n, got: b.len() });
    }
    if !pivot_tol.is_finite() || pivot_tol <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "pivot_tol",
            value: pivot_tol,
        });
    }
    if a.iter().any(|v| !v.is_finite()) || b.iter().any(|v| !v.is_finite()) {
        return Err(PhysicsError::NonFiniteValue { context: "dense solve input" });
    }
    if n == 0 {
        return Ok(LinearSolveReport {
            solution: Vec::new(),
            iterations: 0,
            relative_residual: 0.0,
        });
    }

    let max_entry = a.iter().fold(0.0_f64, |acc, &v| acc.max(v.abs()));
    let eff_tol = pivot_tol * max_entry;

    let mut mat = a.to_vec();
    let mut rhs = b.to_vec();

    for k in 0..n {
        let mut pivot_row = k;
        let mut pivot_abs = mat.get(k.saturating_mul(n).saturating_add(k)).copied().unwrap_or(0.0).abs();
        for i in k.saturating_add(1)..n {
            let val = mat.get(i.saturating_mul(n).saturating_add(k)).copied().unwrap_or(0.0).abs();
            if val > pivot_abs {
                pivot_abs = val;
                pivot_row = i;
            }
        }
        if !pivot_abs.is_finite() || pivot_abs <= eff_tol {
            return Err(PhysicsError::SingularMatrix { pivot: k });
        }
        if pivot_row != k {
            for col in k..n {
                let idx_k = k.saturating_mul(n).saturating_add(col);
                let idx_p = pivot_row.saturating_mul(n).saturating_add(col);
                mat.swap(idx_k, idx_p);
            }
            rhs.swap(k, pivot_row);
        }
        let pivot = mat.get(k.saturating_mul(n).saturating_add(k)).copied().unwrap_or(0.0);
        let rhs_k = rhs.get(k).copied().unwrap_or(0.0);
        for i in k.saturating_add(1)..n {
            let ik = i.saturating_mul(n).saturating_add(k);
            let factor = mat.get(ik).copied().unwrap_or(0.0) / pivot;
            if let Some(cell) = mat.get_mut(ik) {
                *cell = 0.0;
            }
            for col in k.saturating_add(1)..n {
                let k_val = mat.get(k.saturating_mul(n).saturating_add(col)).copied().unwrap_or(0.0);
                if let Some(cell) = mat.get_mut(i.saturating_mul(n).saturating_add(col)) {
                    *cell -= factor * k_val;
                }
            }
            if let Some(rv) = rhs.get_mut(i) {
                *rv -= factor * rhs_k;
            }
        }
    }

    let mut x = vec![0.0; n];
    for rev in 0..n {
        let i = n.saturating_sub(1).saturating_sub(rev);
        let mut sum = rhs.get(i).copied().unwrap_or(0.0);
        for col in i.saturating_add(1)..n {
            let a_ic = mat.get(i.saturating_mul(n).saturating_add(col)).copied().unwrap_or(0.0);
            let x_c = x.get(col).copied().unwrap_or(0.0);
            sum -= a_ic * x_c;
        }
        let diag = mat.get(i.saturating_mul(n).saturating_add(i)).copied().unwrap_or(0.0);
        let xi = sum / diag;
        if !xi.is_finite() {
            return Err(PhysicsError::SingularMatrix { pivot: i });
        }
        if let Some(slot) = x.get_mut(i) {
            *slot = xi;
        }
    }

    let mut res_sq = 0.0;
    for (i, &bv) in b.iter().enumerate() {
        let mut row_sum = 0.0;
        let base = i.saturating_mul(n);
        for (j, &xv) in x.iter().enumerate() {
            row_sum += a.get(base.saturating_add(j)).copied().unwrap_or(0.0) * xv;
        }
        let diff = bv - row_sum;
        res_sq += diff * diff;
    }
    let b_norm = vec_norm(b);
    let rel_res = if b_norm == 0.0 {
        res_sq.sqrt()
    } else {
        res_sq.sqrt() / b_norm
    };

    Ok(LinearSolveReport {
        solution: x,
        iterations: 1,
        relative_residual: rel_res,
    })
}
