use std::f64::consts::TAU;

use crate::physics::error::PhysicsError;
use crate::physics::sparse::{CsrMatrix, vec_norm};

#[derive(Debug, Clone, PartialEq)]
pub struct ModeShape {
    pub frequency_hz: f64,
    pub omega_rad_s: f64,
    pub eigenvalue: f64,
    pub vector: Vec<f64>,
    pub rayleigh_residual: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModalResult {
    pub modes: Vec<ModeShape>,
}

struct LuFactor {
    n: usize,
    lu: Vec<f64>,
    pivots: Vec<usize>,
}

impl LuFactor {
    fn factorize(n: usize, a: &[f64], pivot_tol: f64) -> Result<Self, PhysicsError> {
        let max_entry = a.iter().fold(0.0_f64, |acc, &v| acc.max(v.abs()));
        let eff_tol = pivot_tol * max_entry;
        let mut lu = a.to_vec();
        let mut pivots: Vec<usize> = (0..n).collect();

        for k in 0..n {
            let mut pivot_row = k;
            let mut pivot_abs = lu.get(k.saturating_mul(n).saturating_add(k)).copied().unwrap_or(0.0).abs();
            for i in k.saturating_add(1)..n {
                let val = lu.get(i.saturating_mul(n).saturating_add(k)).copied().unwrap_or(0.0).abs();
                if val > pivot_abs {
                    pivot_abs = val;
                    pivot_row = i;
                }
            }
            if !pivot_abs.is_finite() || pivot_abs <= eff_tol {
                return Err(PhysicsError::SingularMatrix { pivot: k });
            }
            if pivot_row != k {
                for col in 0..n {
                    let ik = k.saturating_mul(n).saturating_add(col);
                    let ip = pivot_row.saturating_mul(n).saturating_add(col);
                    lu.swap(ik, ip);
                }
                pivots.swap(k, pivot_row);
            }
            let pivot = lu.get(k.saturating_mul(n).saturating_add(k)).copied().unwrap_or(0.0);
            for i in k.saturating_add(1)..n {
                let ik = i.saturating_mul(n).saturating_add(k);
                let factor = lu.get(ik).copied().unwrap_or(0.0) / pivot;
                if let Some(cell) = lu.get_mut(ik) {
                    *cell = factor;
                }
                for col in k.saturating_add(1)..n {
                    let k_val = lu.get(k.saturating_mul(n).saturating_add(col)).copied().unwrap_or(0.0);
                    if let Some(cell) = lu.get_mut(i.saturating_mul(n).saturating_add(col)) {
                        *cell -= factor * k_val;
                    }
                }
            }
        }
        Ok(Self { n, lu, pivots })
    }

    fn solve_into(&self, b: &[f64], scratch: &mut [f64], out: &mut [f64]) {
        let n = self.n;
        for (i, &p) in self.pivots.iter().enumerate() {
            let mut sum = b.get(p).copied().unwrap_or(0.0);
            for j in 0..i {
                let l_ij = self.lu.get(i.saturating_mul(n).saturating_add(j)).copied().unwrap_or(0.0);
                let y_j = scratch.get(j).copied().unwrap_or(0.0);
                sum -= l_ij * y_j;
            }
            if let Some(slot) = scratch.get_mut(i) {
                *slot = sum;
            }
        }
        for rev in 0..n {
            let i = n.saturating_sub(1).saturating_sub(rev);
            let mut sum = scratch.get(i).copied().unwrap_or(0.0);
            for j in i.saturating_add(1)..n {
                let u_ij = self.lu.get(i.saturating_mul(n).saturating_add(j)).copied().unwrap_or(0.0);
                let x_j = out.get(j).copied().unwrap_or(0.0);
                sum -= u_ij * x_j;
            }
            let u_ii = self.lu.get(i.saturating_mul(n).saturating_add(i)).copied().unwrap_or(1.0);
            if let Some(slot) = out.get_mut(i) {
                *slot = sum / u_ii;
            }
        }
    }
}

fn m_dot(m: &[f64], a: &[f64], b: &[f64]) -> f64 {
    m.iter()
        .zip(a.iter().zip(b.iter()))
        .map(|(&mv, (&av, &bv))| mv * av * bv)
        .sum()
}

fn m_orthogonalize(m: &[f64], basis: &[Vec<f64>], v: &mut [f64]) {
    for _pass in 0..2 {
        for q in basis {
            let proj = m_dot(m, q, v);
            for (vi, &qi) in v.iter_mut().zip(q.iter()) {
                *vi -= proj * qi;
            }
        }
    }
}

fn m_normalize(m: &[f64], v: &mut [f64]) -> Result<(), PhysicsError> {
    let norm_sq = m_dot(m, v, v);
    if !norm_sq.is_finite() || norm_sq <= 0.0 {
        return Err(PhysicsError::SingularMatrix { pivot: 0 });
    }
    let inv_norm = 1.0 / norm_sq.sqrt();
    for vi in v.iter_mut() {
        *vi *= inv_norm;
    }
    Ok(())
}

fn dense_matvec_into(n: usize, a: &[f64], x: &[f64], out: &mut [f64]) {
    for (i, yi) in out.iter_mut().enumerate() {
        let base = i.saturating_mul(n);
        let mut sum = 0.0;
        for (j, &xj) in x.iter().enumerate() {
            sum += a.get(base.saturating_add(j)).copied().unwrap_or(0.0) * xj;
        }
        *yi = sum;
    }
}

fn build_seed(n_free: usize, mode_idx: usize, m_free: &[f64], basis: &[Vec<f64>]) -> Vec<f64> {
    let mut best = vec![0.0; n_free];
    let mut best_norm = 0.0_f64;
    let seed_offset = mode_idx.saturating_add(1);
    for candidate in 0..n_free.min(12) {
        let mut v = vec![0.0; n_free];
        for (i, vi) in v.iter_mut().enumerate() {
            let num = f64::from(u32::try_from(i.saturating_add(1)).unwrap_or(1));
            let k = f64::from(u32::try_from(seed_offset.saturating_add(candidate)).unwrap_or(1));
            *vi = (num * k * (std::f64::consts::SQRT_2 + 0.25)).sin()
                + 0.37 * (num * (k + 0.5)).cos();
        }
        m_orthogonalize(m_free, basis, &mut v);
        let nrm = m_dot(m_free, &v, &v).sqrt();
        if nrm > best_norm {
            best_norm = nrm;
            best = v;
        }
    }
    best
}

pub fn solve_modes(
    k_global: &CsrMatrix,
    m_diag: &[f64],
    constrained_dofs: &[usize],
    n_modes: usize,
    tol: f64,
    max_iter: usize,
) -> Result<ModalResult, PhysicsError> {
    let n_dof = k_global.n_rows();
    if k_global.n_cols() != n_dof {
        return Err(PhysicsError::NotSquare {
            rows: n_dof,
            cols: k_global.n_cols(),
        });
    }
    if m_diag.len() != n_dof {
        return Err(PhysicsError::DimensionMismatch {
            expected: n_dof,
            got: m_diag.len(),
        });
    }
    if !tol.is_finite() || tol <= 0.0 {
        return Err(PhysicsError::InvalidParameter { name: "tol", value: tol });
    }
    if max_iter == 0 {
        return Err(PhysicsError::InvalidParameter { name: "max_iter", value: 0.0 });
    }
    if n_modes == 0 {
        return Ok(ModalResult { modes: Vec::new() });
    }

    let mut is_fixed = vec![false; n_dof];
    for &dof in constrained_dofs {
        if dof >= n_dof {
            return Err(PhysicsError::IndexOutOfBounds { index: dof, size: n_dof });
        }
        if let Some(flag) = is_fixed.get_mut(dof) {
            *flag = true;
        }
    }

    let mut free_map: Vec<Option<usize>> = vec![None; n_dof];
    let mut free_dofs = Vec::new();
    let mut m_free = Vec::new();
    for (dof, &fixed) in is_fixed.iter().enumerate() {
        if !fixed {
            let m_val = m_diag.get(dof).copied().unwrap_or(0.0);
            if !m_val.is_finite() || m_val <= 0.0 {
                return Err(PhysicsError::InvalidParameter {
                    name: "lumped_mass",
                    value: m_val,
                });
            }
            if let Some(slot) = free_map.get_mut(dof) {
                *slot = Some(free_dofs.len());
            }
            free_dofs.push(dof);
            m_free.push(m_val);
        }
    }

    let n_free = free_dofs.len();
    if n_modes > n_free {
        return Err(PhysicsError::InsufficientDofs {
            requested: n_modes,
            available: n_free,
        });
    }

    let mut k_triplets = Vec::new();
    for (fi, &gdof) in free_dofs.iter().enumerate() {
        let (Some(&start), Some(&end)) = (
            k_global.row_ptr().get(gdof),
            k_global.row_ptr().get(gdof.saturating_add(1)),
        ) else {
            return Err(PhysicsError::IndexOutOfBounds { index: gdof, size: n_dof });
        };
        let (Some(cols), Some(vals)) = (
            k_global.col_idx().get(start..end),
            k_global.values().get(start..end),
        ) else {
            return Err(PhysicsError::IndexOutOfBounds {
                index: end,
                size: k_global.values().len(),
            });
        };
        for (&col, &val) in cols.iter().zip(vals.iter()) {
            if let Some(fj) = free_map.get(col).copied().flatten() {
                k_triplets.push((fi, fj, val));
            }
        }
    }
    let k_ff = CsrMatrix::from_triplets(n_free, n_free, &k_triplets)?;
    let k_dense = k_ff.to_dense()?;
    let lu = LuFactor::factorize(n_free, &k_dense, 1e-12)?;

    let mut converged_free: Vec<Vec<f64>> = Vec::with_capacity(n_modes);
    let mut modes = Vec::with_capacity(n_modes);
    let mut mx = vec![0.0; n_free];
    let mut lu_scratch = vec![0.0; n_free];
    let mut y = vec![0.0; n_free];
    let mut ky = vec![0.0; n_free];

    for mode_idx in 0..n_modes {
        let mut x = build_seed(n_free, mode_idx, &m_free, &converged_free);
        m_normalize(&m_free, &mut x)?;
        let mut lambda = 0.0_f64;
        let mut residual = f64::INFINITY;

        for _iter in 0..max_iter {
            for (mxi, (&mv, &xv)) in mx.iter_mut().zip(m_free.iter().zip(x.iter())) {
                *mxi = mv * xv;
            }
            lu.solve_into(&mx, &mut lu_scratch, &mut y);
            m_orthogonalize(&m_free, &converged_free, &mut y);
            m_normalize(&m_free, &mut y)?;

            dense_matvec_into(n_free, &k_dense, &y, &mut ky);
            let new_lambda = y.iter().zip(ky.iter()).map(|(&yv, &kyv)| yv * kyv).sum::<f64>();
            if !new_lambda.is_finite() || new_lambda < 0.0 {
                return Err(PhysicsError::NotPositiveDefinite { index: mode_idx });
            }
            let ky_norm = vec_norm(&ky);
            let mut diff_sq = 0.0;
            for ((&kyv, &mv), &yv) in ky.iter().zip(m_free.iter()).zip(y.iter()) {
                let d = kyv - new_lambda * mv * yv;
                diff_sq += d * d;
            }
            residual = if ky_norm == 0.0 {
                diff_sq.sqrt()
            } else {
                diff_sq.sqrt() / ky_norm
            };
            let rel_shift = if new_lambda > 0.0 {
                (new_lambda - lambda).abs() / new_lambda
            } else {
                (new_lambda - lambda).abs()
            };
            lambda = new_lambda;
            std::mem::swap(&mut x, &mut y);
            if residual <= tol && rel_shift <= tol {
                break;
            }
        }

        if !residual.is_finite() || residual > tol * 100.0 {
            return Err(PhysicsError::DidNotConverge {
                iterations: max_iter,
                residual,
            });
        }

        let omega = lambda.sqrt();
        let freq = omega / TAU;
        let mut full_vec = vec![0.0; n_dof];
        for (fi, &gdof) in free_dofs.iter().enumerate() {
            if let (Some(slot), Some(&val)) = (full_vec.get_mut(gdof), x.get(fi)) {
                *slot = val;
            }
        }
        converged_free.push(x);
        modes.push(ModeShape {
            frequency_hz: freq,
            omega_rad_s: omega,
            eigenvalue: lambda,
            vector: full_vec,
            rayleigh_residual: residual,
        });
    }

    modes.sort_by(|a, b| a.eigenvalue.total_cmp(&b.eigenvalue));
    Ok(ModalResult { modes })
}
