use super::error::SolverError;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Matrix {
    rows: usize,
    columns: usize,
    data: Vec<f64>,
}

impl Matrix {
    #[must_use]
    pub(crate) fn zeros(rows: usize, columns: usize) -> Self {
        Self {
            rows,
            columns,
            data: vec![0.0; rows.saturating_mul(columns)],
        }
    }

    #[must_use]
    pub(crate) fn rows(&self) -> usize {
        self.rows
    }

    #[must_use]
    pub(crate) fn columns(&self) -> usize {
        self.columns
    }

    #[must_use]
    pub(crate) fn get(&self, row: usize, column: usize) -> f64 {
        if row >= self.rows || column >= self.columns {
            return 0.0;
        }
        self.data
            .get(row.saturating_mul(self.columns).saturating_add(column))
            .copied()
            .unwrap_or(0.0)
    }

    pub(crate) fn set(&mut self, row: usize, column: usize, value: f64) {
        if row >= self.rows || column >= self.columns {
            return;
        }
        if let Some(slot) = self
            .data
            .get_mut(row.saturating_mul(self.columns).saturating_add(column))
        {
            *slot = value;
        }
    }

    pub(crate) fn add(&mut self, row: usize, column: usize, value: f64) {
        if row >= self.rows || column >= self.columns {
            return;
        }
        if let Some(slot) = self
            .data
            .get_mut(row.saturating_mul(self.columns).saturating_add(column))
        {
            *slot += value;
        }
    }
}

#[inline]
fn dot_slice(left: &[f64], right: &[f64]) -> f64 {
    let (mut s0, mut s1, mut s2, mut s3) = (0.0, 0.0, 0.0, 0.0);
    let (lc, l_rem) = left.as_chunks::<4>();
    let (rc, r_rem) = right.as_chunks::<4>();
    for ([a0, a1, a2, a3], [b0, b1, b2, b3]) in lc.iter().zip(rc.iter()) {
        s0 += a0 * b0;
        s1 += a1 * b1;
        s2 += a2 * b2;
        s3 += a3 * b3;
    }
    let rem: f64 = l_rem.iter().zip(r_rem.iter()).map(|(a, b)| a * b).sum();
    (s0 + s1) + (s2 + s3) + rem
}

#[inline]
fn dot_self(values: &[f64]) -> f64 {
    let (mut s0, mut s1, mut s2, mut s3) = (0.0, 0.0, 0.0, 0.0);
    let (chunks, rem_slice) = values.as_chunks::<4>();
    for [a0, a1, a2, a3] in chunks {
        s0 += a0 * a0;
        s1 += a1 * a1;
        s2 += a2 * a2;
        s3 += a3 * a3;
    }
    let rem: f64 = rem_slice.iter().map(|v| v * v).sum();
    (s0 + s1) + (s2 + s3) + rem
}

pub(crate) fn cholesky(matrix: &Matrix) -> Result<Matrix, SolverError> {
    if matrix.rows() != matrix.columns() {
        return Err(SolverError::NotSquare {
            rows: matrix.rows(),
            columns: matrix.columns(),
        });
    }
    let size = matrix.rows();
    let mut lower = matrix.clone();
    for row in 0..size {
        let (prev, rest) = lower.data.split_at_mut(row.saturating_mul(size));
        let Some(r_slice) = rest.get_mut(..size) else {
            return Err(SolverError::UnstableStructure { dof: row });
        };
        for col in 0..row {
            let cb = col.saturating_mul(size);
            let Some(c_slice) = prev.get(cb..cb.saturating_add(col.saturating_add(1))) else {
                return Err(SolverError::UnstableStructure { dof: col });
            };
            let Some((&pivot, c_head)) = c_slice.split_last() else {
                return Err(SolverError::UnstableStructure { dof: col });
            };
            if !pivot.is_finite() || pivot.abs() <= f64::MIN_POSITIVE {
                return Err(SolverError::UnstableStructure { dof: col });
            }
            let dot = dot_slice(r_slice.get(..col).unwrap_or(&[]), c_head);
            if let Some(slot) = r_slice.get_mut(col) {
                *slot = (*slot - dot) / pivot;
            }
        }
        let dot = dot_self(r_slice.get(..row).unwrap_or(&[]));
        let Some(diag) = r_slice.get_mut(row) else {
            return Err(SolverError::UnstableStructure { dof: row });
        };
        let rem = *diag - dot;
        if rem <= 0.0 || !rem.is_finite() {
            return Err(SolverError::UnstableStructure { dof: row });
        }
        *diag = rem.sqrt();
        if let Some(tail) = r_slice.get_mut(row.saturating_add(1)..) {
            tail.fill(0.0);
        }
    }
    Ok(lower)
}

pub(crate) fn solve_cholesky(lower: &Matrix, rhs: &[f64]) -> Result<Vec<f64>, SolverError> {
    let size = lower.rows();
    if rhs.len() != size {
        return Err(SolverError::DimensionMismatch {
            expected: size,
            actual: rhs.len(),
        });
    }
    let mut solution = vec![0.0; size];
    for (row, l_row) in lower.data.chunks_exact(size).enumerate() {
        let dot = dot_slice(
            l_row.get(..row).unwrap_or(&[]),
            solution.get(..row).unwrap_or(&[]),
        );
        let pivot = l_row.get(row).copied().unwrap_or(0.0);
        if !pivot.is_finite() || pivot.abs() <= f64::MIN_POSITIVE {
            return Err(SolverError::UnstableStructure { dof: row });
        }
        let r_val = rhs.get(row).copied().unwrap_or(0.0);
        if let Some(slot) = solution.get_mut(row) {
            *slot = (r_val - dot) / pivot;
        }
    }
    for (row, l_row) in lower.data.chunks_exact(size).enumerate().rev() {
        let pivot = l_row.get(row).copied().unwrap_or(0.0);
        if !pivot.is_finite() || pivot.abs() <= f64::MIN_POSITIVE {
            return Err(SolverError::UnstableStructure { dof: row });
        }
        let value = solution.get(row).copied().unwrap_or(0.0) / pivot;
        if let Some(slot) = solution.get_mut(row) {
            *slot = value;
        }
        if let Some(dst) = solution.get_mut(..row) {
            for (s, &lk) in dst.iter_mut().zip(l_row.iter()) {
                *s -= lk * value;
            }
        }
    }
    Ok(solution)
}

#[must_use]
pub(crate) fn multiply(matrix: &Matrix, vector: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; matrix.rows()];
    if matrix.columns() == 0 {
        return out;
    }
    for (row, slot) in matrix.data.chunks_exact(matrix.columns()).zip(&mut out) {
        *slot = dot_slice(row, vector);
    }
    out
}

fn congruence_into(
    size: usize,
    inner: usize,
    t: &[f64],
    local: &[f64],
    temp: &mut [f64],
    out: &mut [f64],
) {
    temp.fill(0.0);
    out.fill(0.0);
    for (temp_row, local_row) in temp.chunks_exact_mut(size).zip(local.chunks_exact(inner)) {
        for (&lv, t_row) in local_row.iter().zip(t.chunks_exact(size)) {
            if lv.abs() > 0.0 {
                for (dst, &tv) in temp_row.iter_mut().zip(t_row.iter()) {
                    *dst += lv * tv;
                }
            }
        }
    }
    for (t_row, temp_row) in t.chunks_exact(size).zip(temp.chunks_exact(size)) {
        for (out_row, &ti) in out.chunks_exact_mut(size).zip(t_row.iter()) {
            if ti.abs() > 0.0 {
                for (dst, &tmp_j) in out_row.iter_mut().zip(temp_row.iter()) {
                    *dst += ti * tmp_j;
                }
            }
        }
    }
}

#[must_use]
pub(crate) fn congruence(transform: &Matrix, local: &Matrix) -> Matrix {
    let size = transform.rows();
    let inner = local.rows();
    let mut result = Matrix::zeros(size, size);
    if size == 0 || inner == 0 {
        return result;
    }
    let temp_len = size.saturating_mul(inner);
    if temp_len <= 144 {
        let mut temp = [0.0_f64; 144];
        congruence_into(
            size,
            inner,
            &transform.data,
            &local.data,
            temp.get_mut(..temp_len).unwrap_or(&mut []),
            &mut result.data,
        );
    } else {
        let mut temp = vec![0.0; temp_len];
        congruence_into(
            size,
            inner,
            &transform.data,
            &local.data,
            &mut temp,
            &mut result.data,
        );
    }
    result
}
