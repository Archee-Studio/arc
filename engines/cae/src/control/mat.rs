use super::ControlError;

const PIVOT_EPS: f64 = 1e-14;
const QR_MAX_ITERS: usize = 400;
const QR_TOL: f64 = 1e-12;

#[inline]
pub(super) fn dot_slice(left: &[f64], right: &[f64]) -> f64 {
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
pub(super) fn dot_self(values: &[f64]) -> f64 {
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

pub(super) fn mat_mul_flat(
    rows: usize,
    mid: usize,
    cols: usize,
    a: &[f64],
    b: &[f64],
    out: &mut [f64],
) {
    if let Some(dst) = out.get_mut(..rows.saturating_mul(cols)) {
        dst.fill(0.0);
    }
    if mid == 0 || cols == 0 {
        return;
    }
    for (out_row, a_row) in out
        .chunks_exact_mut(cols)
        .take(rows)
        .zip(a.chunks_exact(mid))
    {
        for (&av, b_row) in a_row.iter().zip(b.chunks_exact(cols)) {
            if av.abs() > 0.0 {
                for (dst, &bv) in out_row.iter_mut().zip(b_row.iter()) {
                    *dst += av * bv;
                }
            }
        }
    }
}

pub(super) fn mat_mul_t_flat(
    rows: usize,
    mid: usize,
    cols: usize,
    a: &[f64],
    b: &[f64],
    out: &mut [f64],
) {
    if mid == 0 || cols == 0 {
        return;
    }
    for (out_row, a_row) in out
        .chunks_exact_mut(cols)
        .take(rows)
        .zip(a.chunks_exact(mid))
    {
        for (dst, b_row) in out_row.iter_mut().zip(b.chunks_exact(mid)) {
            *dst = dot_slice(a_row, b_row);
        }
    }
}

pub(super) fn mat_t_mul_flat(
    rows: usize,
    mid: usize,
    cols: usize,
    a: &[f64],
    b: &[f64],
    out: &mut [f64],
) {
    if let Some(dst) = out.get_mut(..rows.saturating_mul(cols)) {
        dst.fill(0.0);
    }
    if rows == 0 || cols == 0 {
        return;
    }
    for (a_row, b_row) in a.chunks_exact(rows).take(mid).zip(b.chunks_exact(cols)) {
        for (&av, out_row) in a_row.iter().zip(out.chunks_exact_mut(cols)) {
            if av.abs() > 0.0 {
                for (dst, &bv) in out_row.iter_mut().zip(b_row.iter()) {
                    *dst += av * bv;
                }
            }
        }
    }
}

pub(super) fn mat_vec_flat(cols: usize, a: &[f64], x: &[f64], out: &mut [f64]) {
    if cols == 0 {
        out.fill(0.0);
        return;
    }
    for (row, dst) in a.chunks_exact(cols).zip(out.iter_mut()) {
        *dst = dot_slice(row, x);
    }
}

pub(super) fn sym_flat(n: usize, a: &mut [f64]) {
    for r in 0..n {
        for c in (r + 1)..n {
            let i1 = r.saturating_mul(n).saturating_add(c);
            let i2 = c.saturating_mul(n).saturating_add(r);
            let v1 = a.get(i1).copied().unwrap_or(0.0);
            let v2 = a.get(i2).copied().unwrap_or(0.0);
            let avg = 0.5 * (v1 + v2);
            if let Some(s) = a.get_mut(i1) {
                *s = avg;
            }
            if let Some(s) = a.get_mut(i2) {
                *s = avg;
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DenseMat {
    pub(crate) rows: usize,
    pub(crate) cols: usize,
    pub(crate) data: Vec<f64>,
}

impl DenseMat {
    pub(crate) fn zeros(rows: usize, cols: usize) -> Self {
        Self {
            rows,
            cols,
            data: vec![0.0; rows.saturating_mul(cols)],
        }
    }

    pub(crate) fn identity(n: usize) -> Self {
        let mut mat = Self::zeros(n, n);
        for i in 0..n {
            mat.set(i, i, 1.0);
        }
        mat
    }

    pub(crate) fn from_slice(
        rows: usize,
        cols: usize,
        slice: &[f64],
    ) -> Result<Self, ControlError> {
        let expected = rows.saturating_mul(cols);
        if slice.len() != expected {
            return Err(ControlError::DimensionMismatch {
                expected,
                actual: slice.len(),
            });
        }
        if slice.iter().any(|v| !v.is_finite()) {
            return Err(ControlError::InvalidParameter("matrix entry is not finite"));
        }
        Ok(Self {
            rows,
            cols,
            data: slice.to_vec(),
        })
    }

    pub(crate) fn get(&self, row: usize, col: usize) -> f64 {
        self.data
            .get(row.saturating_mul(self.cols).saturating_add(col))
            .copied()
            .unwrap_or(0.0)
    }

    pub(crate) fn set(&mut self, row: usize, col: usize, val: f64) {
        if let Some(slot) = self
            .data
            .get_mut(row.saturating_mul(self.cols).saturating_add(col))
        {
            *slot = val;
        }
    }

    pub(crate) fn transpose(&self) -> Self {
        let mut out = Self::zeros(self.cols, self.rows);
        if self.cols == 0 {
            return out;
        }
        for (r, row) in self.data.chunks_exact(self.cols).enumerate() {
            for (c, &val) in row.iter().enumerate() {
                out.set(c, r, val);
            }
        }
        out
    }

    pub(crate) fn symmetrize(&mut self) {
        if self.rows == self.cols {
            sym_flat(self.rows, &mut self.data);
        }
    }

    pub(crate) fn mul(&self, other: &Self) -> Self {
        let mut out = Self::zeros(self.rows, other.cols);
        mat_mul_flat(
            self.rows,
            self.cols,
            other.cols,
            &self.data,
            &other.data,
            &mut out.data,
        );
        out
    }

    pub(crate) fn mul_vec(&self, v: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.rows];
        mat_vec_flat(self.cols, &self.data, v, &mut out);
        out
    }

    pub(crate) fn add(&self, other: &Self) -> Self {
        let data = self
            .data
            .iter()
            .zip(other.data.iter())
            .map(|(a, b)| a + b)
            .collect();
        Self {
            rows: self.rows,
            cols: self.cols,
            data,
        }
    }

    pub(crate) fn sub(&self, other: &Self) -> Self {
        let data = self
            .data
            .iter()
            .zip(other.data.iter())
            .map(|(a, b)| a - b)
            .collect();
        Self {
            rows: self.rows,
            cols: self.cols,
            data,
        }
    }

    pub(crate) fn max_abs(&self) -> f64 {
        self.data.iter().fold(0.0_f64, |acc, a| acc.max(a.abs()))
    }

    pub(crate) fn trace(&self) -> f64 {
        (0..self.rows.min(self.cols)).map(|i| self.get(i, i)).sum()
    }

    pub(crate) fn is_symmetric(&self, tol: f64) -> bool {
        if self.rows != self.cols {
            return false;
        }
        let scale = self.max_abs().max(1.0);
        for r in 0..self.rows {
            for c in (r + 1)..self.cols {
                if (self.get(r, c) - self.get(c, r)).abs() > tol * scale {
                    return false;
                }
            }
        }
        true
    }

    pub(crate) fn inverse(&self) -> Result<Self, ControlError> {
        if self.rows != self.cols {
            return Err(ControlError::InvalidParameter("matrix must be square"));
        }
        let n = self.rows;
        let mut a = self.clone();
        let mut inv = Self::identity(n);
        for col in 0..n {
            let mut pivot_row = col;
            let mut pivot_abs = a.get(col, col).abs();
            for r in (col + 1)..n {
                let candidate = a.get(r, col).abs();
                if candidate > pivot_abs {
                    pivot_abs = candidate;
                    pivot_row = r;
                }
            }
            if !pivot_abs.is_finite() || pivot_abs <= PIVOT_EPS {
                return Err(ControlError::SingularMatrix);
            }
            if pivot_row != col {
                for c in 0..n {
                    a.data.swap(col * n + c, pivot_row * n + c);
                    inv.data.swap(col * n + c, pivot_row * n + c);
                }
            }
            let pivot = a.get(col, col);
            if let Some(a_row) = a.data.get_mut(col * n..(col + 1) * n) {
                for v in a_row.iter_mut() {
                    *v /= pivot;
                }
            }
            if let Some(i_row) = inv.data.get_mut(col * n..(col + 1) * n) {
                for v in i_row.iter_mut() {
                    *v /= pivot;
                }
            }
            for r in 0..n {
                if r == col {
                    continue;
                }
                let factor = a.get(r, col);
                if factor.abs() > 0.0 {
                    for c in 0..n {
                        let ac = a.get(col, c);
                        let ic = inv.get(col, c);
                        if let Some(slot) = a.data.get_mut(r * n + c) {
                            *slot -= factor * ac;
                        }
                        if let Some(slot) = inv.data.get_mut(r * n + c) {
                            *slot -= factor * ic;
                        }
                    }
                }
            }
        }
        Ok(inv)
    }
}

pub(crate) fn symmetric_min_eigenvalue(mat: &DenseMat) -> Result<f64, ControlError> {
    let (evals, _, _) =
        crate::modal::jacobi_symmetric(mat.rows, &mat.data).map_err(|err| match err {
            crate::modal::ModalError::DidNotConverge { .. } => ControlError::DidNotConverge,
            _ => ControlError::InvalidParameter("eigenvalue solver failed"),
        })?;
    Ok(evals.into_iter().fold(f64::INFINITY, f64::min))
}

fn to_hessenberg(mat: &DenseMat) -> DenseMat {
    let n = mat.rows;
    let mut h = mat.clone();
    if n <= 2 {
        return h;
    }
    let mut u = Vec::with_capacity(n);
    for k in 0..(n - 2) {
        let m_len = n - k - 1;
        u.clear();
        for r in (k + 1)..n {
            u.push(h.get(r, k));
        }
        let norm = dot_self(&u).sqrt();
        if norm <= PIVOT_EPS {
            continue;
        }
        let first = u.first().copied().unwrap_or(0.0);
        let sign = if first >= 0.0 { 1.0 } else { -1.0 };
        if let Some(slot) = u.first_mut() {
            *slot += sign * norm;
        }
        let u_norm_sq = dot_self(&u);
        if u_norm_sq <= PIVOT_EPS * PIVOT_EPS {
            continue;
        }
        let beta = 2.0 / u_norm_sq;
        for c in k..n {
            let mut dot = 0.0;
            for (i, &ui) in u.iter().enumerate() {
                dot += ui * h.get(k + 1 + i, c);
            }
            let scale = beta * dot;
            for (i, &ui) in u.iter().enumerate() {
                if let Some(slot) = h.data.get_mut((k + 1 + i) * n + c) {
                    *slot -= scale * ui;
                }
            }
        }
        for r in 0..n {
            let r_slice = h
                .data
                .get(r * n + k + 1..r * n + k + 1 + m_len)
                .unwrap_or(&[]);
            let scale = beta * dot_slice(r_slice, &u);
            if let Some(dst) = h.data.get_mut(r * n + k + 1..r * n + k + 1 + m_len) {
                for (slot, &ui) in dst.iter_mut().zip(u.iter()) {
                    *slot -= scale * ui;
                }
            }
        }
        for r in (k + 2)..n {
            h.set(r, k, 0.0);
        }
    }
    h
}

fn qr_step_shifted(h: &mut DenseMat, m: usize, shift: f64, cs: &mut Vec<(f64, f64)>) {
    let n = h.cols;
    cs.clear();
    cs.resize(m.saturating_sub(1), (1.0, 0.0));
    for i in 0..m {
        if let Some(slot) = h.data.get_mut(i * n + i) {
            *slot -= shift;
        }
    }
    for (k, pair) in cs.iter_mut().enumerate() {
        let a = h.get(k, k);
        let b = h.get(k + 1, k);
        let r = a.hypot(b);
        if r <= PIVOT_EPS {
            *pair = (1.0, 0.0);
            continue;
        }
        let c = a / r;
        let s = b / r;
        *pair = (c, s);
        for col in k..m {
            let x = h.get(k, col);
            let y = h.get(k + 1, col);
            h.set(k, col, c * x + s * y);
            h.set(k + 1, col, -s * x + c * y);
        }
        h.set(k + 1, k, 0.0);
    }
    for (k, &(c, s)) in cs.iter().enumerate() {
        let max_row = (k + 2).min(m);
        for row in 0..max_row {
            let x = h.get(row, k);
            let y = h.get(row, k + 1);
            h.set(row, k, c * x + s * y);
            h.set(row, k + 1, -s * x + c * y);
        }
    }
    for i in 0..m {
        if let Some(slot) = h.data.get_mut(i * n + i) {
            *slot += shift;
        }
    }
}

fn block_2x2_max_abs(a: f64, b: f64, c: f64, d: f64) -> f64 {
    let trace = a + d;
    let diff = a - d;
    let disc = diff.mul_add(diff, 4.0 * b * c);
    if disc >= 0.0 {
        let root = disc.sqrt();
        let l1 = 0.5 * (trace + root);
        let l2 = 0.5 * (trace - root);
        l1.abs().max(l2.abs())
    } else {
        (a * d - b * c).max(0.0).sqrt()
    }
}

pub(crate) fn spectral_radius(mat: &DenseMat) -> Result<f64, ControlError> {
    let n = mat.rows;
    if n == 0 {
        return Ok(0.0);
    }
    if n == 1 {
        return Ok(mat.get(0, 0).abs());
    }
    if n == 2 {
        return Ok(block_2x2_max_abs(
            mat.get(0, 0),
            mat.get(0, 1),
            mat.get(1, 0),
            mat.get(1, 1),
        ));
    }

    let mut h = to_hessenberg(mat);
    let mut cs = Vec::with_capacity(n);
    let mut m = n;
    let mut radius = 0.0_f64;
    let mut iters = 0usize;
    let scale = mat.max_abs().max(1.0);

    while m > 0 {
        if m == 1 {
            radius = radius.max(h.get(0, 0).abs());
            break;
        }
        let sub = h.get(m - 1, m - 2).abs();
        let diag_sum = h.get(m - 1, m - 1).abs() + h.get(m - 2, m - 2).abs();
        if sub <= QR_TOL * diag_sum.max(scale * 1e-3) {
            radius = radius.max(h.get(m - 1, m - 1).abs());
            m -= 1;
            continue;
        }
        if m == 2 {
            radius = radius.max(block_2x2_max_abs(
                h.get(0, 0),
                h.get(0, 1),
                h.get(1, 0),
                h.get(1, 1),
            ));
            break;
        }
        let prev_sub = h.get(m - 2, m - 3).abs();
        let prev_sum = h.get(m - 2, m - 2).abs() + h.get(m - 3, m - 3).abs();
        let a = h.get(m - 2, m - 2);
        let b = h.get(m - 2, m - 1);
        let c = h.get(m - 1, m - 2);
        let d = h.get(m - 1, m - 1);
        let disc = (a - d) * (a - d) + 4.0 * b * c;
        if prev_sub <= QR_TOL * prev_sum.max(scale * 1e-3) && disc < 0.0 {
            radius = radius.max(block_2x2_max_abs(a, b, c, d));
            m -= 2;
            continue;
        }
        if iters >= QR_MAX_ITERS {
            return Err(ControlError::DidNotConverge);
        }
        let shift = if iters.is_multiple_of(10) && iters > 0 {
            0.75 * (a.abs() + d.abs()) + 0.4375 * b.abs()
        } else if disc >= 0.0 {
            let root = disc.sqrt();
            let l1 = 0.5 * (a + d + root);
            let l2 = 0.5 * (a + d - root);
            if (l1 - d).abs() <= (l2 - d).abs() {
                l1
            } else {
                l2
            }
        } else {
            d
        };
        qr_step_shifted(&mut h, m, shift, &mut cs);
        iters += 1;
    }

    Ok(radius)
}
