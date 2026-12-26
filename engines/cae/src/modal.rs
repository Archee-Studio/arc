use std::f64::consts::PI;

use serde::{Deserialize, Serialize};
use thiserror::Error;

mod eigen;
pub mod frf;

use eigen::{
    at, bilinear, cholesky_lower_in_place, dot_slice, mat_vec_into, reduce_generalized_in_place,
    sget, solve_upper_transpose_into, symmetric_eigen_transposed, transpose_square_in_place,
};

const SYM_TOL: f64 = 1e-10;
const NEG_EIG_TOL: f64 = 1e-12;
const CANTILEVER_BETAS: [f64; 4] = [
    1.875_104_068_711_961_1,
    4.694_091_132_974_175,
    7.854_757_438_237_613,
    10.995_540_734_875_467,
];

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ModalError {
    #[error("modal system must have at least one degree of freedom")]
    EmptySystem,
    #[error("matrix has {actual} entries, expected {expected}")]
    DimensionMismatch { expected: usize, actual: usize },
    #[error("matrix is not symmetric at ({row}, {column})")]
    NotSymmetric { row: usize, column: usize },
    #[error("mass matrix is not positive definite at degree of freedom {dof}")]
    NotPositiveDefinite { dof: usize },
    #[error("eigenvalue solver did not converge within {sweeps} sweeps")]
    DidNotConverge { sweeps: usize },
    #[error("invalid modal parameter: {0}")]
    InvalidParameter(&'static str),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModalResult {
    pub frequencies_hz: Vec<f64>,
    pub omega_rad_s: Vec<f64>,
    pub mode_shapes: Vec<Vec<f64>>,
    pub sweeps: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResonanceCheck {
    pub passes: bool,
    pub closest_mode_hz: f64,
    pub closest_mode_index: usize,
    pub margin_pct: f64,
    pub required_margin_pct: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModalVerification {
    pub max_rayleigh_rel_err: f64,
    pub max_orthogonality_err: f64,
    pub max_normalization_err: f64,
    pub passes: bool,
}

fn check_symmetric_matrix(n: usize, data: &[f64]) -> Result<(), ModalError> {
    let expected = n.saturating_mul(n);
    if data.len() != expected {
        return Err(ModalError::DimensionMismatch {
            expected,
            actual: data.len(),
        });
    }
    let mut scale = 1.0_f64;
    for &value in data {
        if !value.is_finite() {
            return Err(ModalError::InvalidParameter("matrix entry is not finite"));
        }
        scale = scale.max(value.abs());
    }
    let tol = SYM_TOL * scale;
    for (row, r_slice) in data.chunks_exact(n).enumerate() {
        for col in (row + 1)..n {
            if (sget(r_slice, col) - at(data, n, col, row)).abs() > tol {
                return Err(ModalError::NotSymmetric { row, column: col });
            }
        }
    }
    Ok(())
}

pub(crate) fn jacobi_symmetric(
    n: usize,
    matrix: &[f64],
) -> Result<(Vec<f64>, Vec<f64>, usize), ModalError> {
    let mut z = matrix.to_vec();
    let mut d = vec![0.0; n];
    let mut e = vec![0.0; n];
    let mut w = vec![0.0; n];
    let iters = symmetric_eigen_transposed(n, &mut z, &mut d, &mut e, &mut w)?;
    transpose_square_in_place(n, &mut z);
    Ok((d, z, iters))
}

pub fn solve_generalized_eigen(
    n: usize,
    stiffness: &[f64],
    mass: &[f64],
) -> Result<ModalResult, ModalError> {
    if n == 0 {
        return Err(ModalError::EmptySystem);
    }
    check_symmetric_matrix(n, stiffness)?;
    check_symmetric_matrix(n, mass)?;
    let mut lower = mass.to_vec();
    cholesky_lower_in_place(n, &mut lower)?;
    let mut reduced = stiffness.to_vec();
    reduce_generalized_in_place(n, &lower, &mut reduced);
    let mut d = vec![0.0; n];
    let mut e = vec![0.0; n];
    let mut scratch = vec![0.0; n];
    let sweeps = symmetric_eigen_transposed(n, &mut reduced, &mut d, &mut e, &mut scratch)?;
    let max_diag = d.iter().fold(1.0_f64, |acc, val| acc.max(val.abs()));
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| sget(&d, a).total_cmp(&sget(&d, b)));
    let mut frequencies_hz = Vec::with_capacity(n);
    let mut omega_rad_s = Vec::with_capacity(n);
    let mut mode_shapes = Vec::with_capacity(n);
    for idx in order {
        let raw_lambda = sget(&d, idx);
        if raw_lambda < -NEG_EIG_TOL * max_diag {
            return Err(ModalError::InvalidParameter(
                "stiffness matrix is not positive semidefinite",
            ));
        }
        let omega = raw_lambda.max(0.0).sqrt();
        let start = idx.saturating_mul(n);
        let y = reduced.get(start..start.saturating_add(n)).unwrap_or(&[]);
        let mut phi = vec![0.0; n];
        solve_upper_transpose_into(n, &lower, y, &mut phi)?;
        mat_vec_into(n, mass, &phi, &mut scratch);
        let modal_mass = dot_slice(&phi, &scratch);
        if !modal_mass.is_finite() || modal_mass <= 0.0 {
            return Err(ModalError::NotPositiveDefinite { dof: idx });
        }
        let scale = 1.0 / modal_mass.sqrt();
        for entry in &mut phi {
            *entry *= scale;
        }
        omega_rad_s.push(omega);
        frequencies_hz.push(omega / (2.0 * PI));
        mode_shapes.push(phi);
    }
    Ok(ModalResult {
        frequencies_hz,
        omega_rad_s,
        mode_shapes,
        sweeps,
    })
}

pub fn rayleigh_quotient(
    n: usize,
    stiffness: &[f64],
    mass: &[f64],
    phi: &[f64],
) -> Result<f64, ModalError> {
    if n == 0 {
        return Err(ModalError::EmptySystem);
    }
    if phi.len() != n {
        return Err(ModalError::DimensionMismatch {
            expected: n,
            actual: phi.len(),
        });
    }
    check_symmetric_matrix(n, stiffness)?;
    check_symmetric_matrix(n, mass)?;
    let num = bilinear(n, phi, stiffness, phi);
    let den = bilinear(n, phi, mass, phi);
    if !den.is_finite() || den <= 0.0 {
        return Err(ModalError::InvalidParameter(
            "mode shape has non-positive modal mass",
        ));
    }
    Ok(num / den)
}

pub fn verify_modal_solution(
    n: usize,
    stiffness: &[f64],
    mass: &[f64],
    result: &ModalResult,
    tol: f64,
) -> Result<ModalVerification, ModalError> {
    if n == 0 {
        return Err(ModalError::EmptySystem);
    }
    if !tol.is_finite() || tol <= 0.0 {
        return Err(ModalError::InvalidParameter("tolerance must be positive"));
    }
    if result.mode_shapes.len() != n || result.omega_rad_s.len() != n {
        return Err(ModalError::DimensionMismatch {
            expected: n,
            actual: result.mode_shapes.len(),
        });
    }
    check_symmetric_matrix(n, stiffness)?;
    check_symmetric_matrix(n, mass)?;
    let mut k_phi = vec![0.0; n];
    let mut m_phi = vec![0.0; n];
    let mut max_rayleigh_rel_err = 0.0_f64;
    let mut max_orthogonality_err = 0.0_f64;
    let mut max_normalization_err = 0.0_f64;
    for (i, phi_i) in result.mode_shapes.iter().enumerate() {
        if phi_i.len() != n {
            return Err(ModalError::DimensionMismatch {
                expected: n,
                actual: phi_i.len(),
            });
        }
        let omega = sget(&result.omega_rad_s, i);
        let lambda = omega * omega;
        mat_vec_into(n, stiffness, phi_i, &mut k_phi);
        mat_vec_into(n, mass, phi_i, &mut m_phi);
        let num = dot_slice(phi_i, &k_phi);
        let den = dot_slice(phi_i, &m_phi);
        if !den.is_finite() || den <= 0.0 {
            return Err(ModalError::InvalidParameter(
                "mode shape has non-positive modal mass",
            ));
        }
        let rel = (num / den - lambda).abs() / lambda.max(1.0);
        max_rayleigh_rel_err = max_rayleigh_rel_err.max(rel);
        max_normalization_err = max_normalization_err.max((den - 1.0).abs());
        for phi_j in result.mode_shapes.iter().skip(i + 1) {
            max_orthogonality_err = max_orthogonality_err.max(dot_slice(phi_j, &m_phi).abs());
        }
    }
    let passes =
        max_rayleigh_rel_err < tol && max_orthogonality_err < tol && max_normalization_err < tol;
    Ok(ModalVerification {
        max_rayleigh_rel_err,
        max_orthogonality_err,
        max_normalization_err,
        passes,
    })
}

pub fn check_resonance(
    modes_hz: &[f64],
    excitation_hz: f64,
    margin_pct: f64,
) -> Result<ResonanceCheck, ModalError> {
    if modes_hz.is_empty() {
        return Err(ModalError::EmptySystem);
    }
    if !excitation_hz.is_finite() || excitation_hz < 0.0 {
        return Err(ModalError::InvalidParameter(
            "excitation frequency must be finite and non-negative",
        ));
    }
    if !margin_pct.is_finite() || margin_pct < 0.0 {
        return Err(ModalError::InvalidParameter(
            "resonance margin must be finite and non-negative",
        ));
    }
    let mut closest_idx = 0usize;
    let mut closest_mode = 0.0_f64;
    let mut best_margin = f64::INFINITY;
    for (idx, &mode) in modes_hz.iter().enumerate() {
        if !mode.is_finite() || mode <= 0.0 {
            return Err(ModalError::InvalidParameter(
                "natural frequencies must be finite and positive",
            ));
        }
        let margin = ((mode - excitation_hz).abs() / mode) * 100.0;
        if margin < best_margin {
            best_margin = margin;
            closest_idx = idx;
            closest_mode = mode;
        }
    }
    Ok(ResonanceCheck {
        passes: best_margin >= margin_pct,
        closest_mode_hz: closest_mode,
        closest_mode_index: closest_idx,
        margin_pct: best_margin,
        required_margin_pct: margin_pct,
    })
}

pub fn sdof_frequency_hz(stiffness_n_m: f64, mass_kg: f64) -> Result<f64, ModalError> {
    if !stiffness_n_m.is_finite() || stiffness_n_m < 0.0 {
        return Err(ModalError::InvalidParameter(
            "stiffness must be finite and non-negative",
        ));
    }
    if !mass_kg.is_finite() || mass_kg <= 0.0 {
        return Err(ModalError::InvalidParameter(
            "mass must be finite and positive",
        ));
    }
    Ok((stiffness_n_m / mass_kg).sqrt() / (2.0 * PI))
}

pub fn two_dof_frequencies_hz(
    k1_n_m: f64,
    k2_n_m: f64,
    m1_kg: f64,
    m2_kg: f64,
) -> Result<[f64; 2], ModalError> {
    if !k1_n_m.is_finite() || k1_n_m <= 0.0 || !k2_n_m.is_finite() || k2_n_m <= 0.0 {
        return Err(ModalError::InvalidParameter(
            "spring stiffnesses must be finite and positive",
        ));
    }
    if !m1_kg.is_finite() || m1_kg <= 0.0 || !m2_kg.is_finite() || m2_kg <= 0.0 {
        return Err(ModalError::InvalidParameter(
            "masses must be finite and positive",
        ));
    }
    let a = (k1_n_m + k2_n_m) / m1_kg;
    let d = k2_n_m / m2_kg;
    let trace = a + d;
    let det = (k1_n_m * k2_n_m) / (m1_kg * m2_kg);
    let disc = (trace * trace - 4.0 * det).max(0.0).sqrt();
    let l1 = (0.5 * (trace - disc)).max(0.0);
    let l2 = (0.5 * (trace + disc)).max(0.0);
    Ok([l1.sqrt() / (2.0 * PI), l2.sqrt() / (2.0 * PI)])
}

fn beam_frequency_hz(
    beta_l: f64,
    modulus_pa: f64,
    inertia_m4: f64,
    density_kg_m3: f64,
    area_m2: f64,
    length_m: f64,
) -> Result<f64, ModalError> {
    for value in [modulus_pa, inertia_m4, density_kg_m3, area_m2, length_m] {
        if !value.is_finite() || value <= 0.0 {
            return Err(ModalError::InvalidParameter(
                "beam properties must be finite and positive",
            ));
        }
    }
    let coeff = (beta_l * beta_l) / (2.0 * PI * length_m * length_m);
    Ok(coeff * ((modulus_pa * inertia_m4) / (density_kg_m3 * area_m2)).sqrt())
}

pub fn cantilever_beam_frequency_hz(
    mode: usize,
    modulus_pa: f64,
    inertia_m4: f64,
    density_kg_m3: f64,
    area_m2: f64,
    length_m: f64,
) -> Result<f64, ModalError> {
    if mode == 0 {
        return Err(ModalError::InvalidParameter("mode index must be >= 1"));
    }
    let mode_f64 = f64::from(u32::try_from(mode).unwrap_or(u32::MAX));
    let beta_l = CANTILEVER_BETAS
        .get(mode - 1)
        .copied()
        .unwrap_or((mode_f64 - 0.5) * PI);
    beam_frequency_hz(
        beta_l,
        modulus_pa,
        inertia_m4,
        density_kg_m3,
        area_m2,
        length_m,
    )
}

pub fn simply_supported_beam_frequency_hz(
    mode: usize,
    modulus_pa: f64,
    inertia_m4: f64,
    density_kg_m3: f64,
    area_m2: f64,
    length_m: f64,
) -> Result<f64, ModalError> {
    if mode == 0 {
        return Err(ModalError::InvalidParameter("mode index must be >= 1"));
    }
    let beta_l = f64::from(u32::try_from(mode).unwrap_or(u32::MAX)) * PI;
    beam_frequency_hz(
        beta_l,
        modulus_pa,
        inertia_m4,
        density_kg_m3,
        area_m2,
        length_m,
    )
}

pub fn whirl_speed_hz(
    mode: usize,
    modulus_pa: f64,
    outer_d_m: f64,
    inner_d_m: f64,
    density_kg_m3: f64,
    length_m: f64,
) -> Result<f64, ModalError> {
    if !outer_d_m.is_finite()
        || !inner_d_m.is_finite()
        || outer_d_m <= 0.0
        || inner_d_m < 0.0
        || inner_d_m >= outer_d_m
    {
        return Err(ModalError::InvalidParameter(
            "diameters must satisfy 0 <= inner_d < outer_d",
        ));
    }
    let do2 = outer_d_m * outer_d_m;
    let di2 = inner_d_m * inner_d_m;
    let inertia_m4 = PI * (do2 * do2 - di2 * di2) / 64.0;
    let area_m2 = PI * (do2 - di2) / 4.0;
    simply_supported_beam_frequency_hz(
        mode,
        modulus_pa,
        inertia_m4,
        density_kg_m3,
        area_m2,
        length_m,
    )
}

pub fn whirl_speed_rpm(
    mode: usize,
    modulus_pa: f64,
    outer_d_m: f64,
    inner_d_m: f64,
    density_kg_m3: f64,
    length_m: f64,
) -> Result<f64, ModalError> {
    Ok(whirl_speed_hz(
        mode,
        modulus_pa,
        outer_d_m,
        inner_d_m,
        density_kg_m3,
        length_m,
    )? * 60.0)
}
