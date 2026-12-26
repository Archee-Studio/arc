use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use super::ModalError;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PointMass {
    pub node_idx: usize,
    pub mass_kg: f64,
    pub inertia_diag: [f64; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HarmonicFrfResult {
    pub freqs_hz: Vec<f64>,
    pub real: Vec<f64>,
    pub imag: Vec<f64>,
    pub magnitude: Vec<f64>,
    pub phase_rad: Vec<f64>,
    pub peak_freq_hz: f64,
    pub peak_magnitude: f64,
    pub quality_factor_q: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CampbellCrossing {
    pub mode_index: usize,
    pub natural_freq_hz: f64,
    pub harmonic: f64,
    pub excitation_hz: f64,
    pub critical_rpm: f64,
    pub margin_pct: f64,
    pub passes: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CampbellReport {
    pub operating_rpm: f64,
    pub required_margin_pct: f64,
    pub min_margin_pct: f64,
    pub passes: bool,
    pub worst_crossing: Option<CampbellCrossing>,
    pub crossings: Vec<CampbellCrossing>,
}

fn validate_point_mass(n_nodes: usize, pm: &PointMass) -> Result<(), ModalError> {
    if pm.node_idx >= n_nodes {
        return Err(ModalError::InvalidParameter(
            "point mass node index out of range",
        ));
    }
    if !pm.mass_kg.is_finite() || pm.mass_kg < 0.0 {
        return Err(ModalError::InvalidParameter(
            "point mass must be finite and non-negative",
        ));
    }
    for &iner in &pm.inertia_diag {
        if !iner.is_finite() || iner < 0.0 {
            return Err(ModalError::InvalidParameter(
                "point mass inertia must be finite and non-negative",
            ));
        }
    }
    Ok(())
}

fn nodal_mass_contribution(pm: &PointMass, local_dof: usize) -> f64 {
    if local_dof < 3 {
        pm.mass_kg
    } else {
        pm.inertia_diag.get(local_dof - 3).copied().unwrap_or(0.0)
    }
}

pub fn attach_point_masses(
    n_nodes: usize,
    dofs_per_node: usize,
    mass: &mut [f64],
    point_masses: &[PointMass],
) -> Result<(), ModalError> {
    if n_nodes == 0 || dofs_per_node == 0 {
        return Err(ModalError::EmptySystem);
    }
    let n_dof = n_nodes.saturating_mul(dofs_per_node);
    let expected = n_dof.saturating_mul(n_dof);
    if mass.len() != expected {
        return Err(ModalError::DimensionMismatch {
            expected,
            actual: mass.len(),
        });
    }
    let active = dofs_per_node.min(6);
    for pm in point_masses {
        validate_point_mass(n_nodes, pm)?;
        let base = pm.node_idx.saturating_mul(dofs_per_node);
        for local_dof in 0..active {
            let dof = base.saturating_add(local_dof);
            let idx = dof.saturating_mul(n_dof).saturating_add(dof);
            if let Some(slot) = mass.get_mut(idx) {
                *slot += nodal_mass_contribution(pm, local_dof);
            }
        }
    }
    Ok(())
}

pub fn attach_point_masses_lumped(
    n_nodes: usize,
    dofs_per_node: usize,
    diag_mass: &mut [f64],
    point_masses: &[PointMass],
) -> Result<(), ModalError> {
    if n_nodes == 0 || dofs_per_node == 0 {
        return Err(ModalError::EmptySystem);
    }
    let n_dof = n_nodes.saturating_mul(dofs_per_node);
    if diag_mass.len() != n_dof {
        return Err(ModalError::DimensionMismatch {
            expected: n_dof,
            actual: diag_mass.len(),
        });
    }
    let active = dofs_per_node.min(6);
    for pm in point_masses {
        validate_point_mass(n_nodes, pm)?;
        let base = pm.node_idx.saturating_mul(dofs_per_node);
        for local_dof in 0..active {
            let dof = base.saturating_add(local_dof);
            if let Some(slot) = diag_mass.get_mut(dof) {
                *slot += nodal_mass_contribution(pm, local_dof);
            }
        }
    }
    Ok(())
}

pub fn modal_participation_force(
    mode_shapes: &[Vec<f64>],
    force_vec: &[f64],
) -> Result<Vec<f64>, ModalError> {
    if mode_shapes.is_empty() || force_vec.is_empty() {
        return Err(ModalError::EmptySystem);
    }
    let mut out = Vec::with_capacity(mode_shapes.len());
    for phi in mode_shapes {
        if phi.len() != force_vec.len() {
            return Err(ModalError::DimensionMismatch {
                expected: force_vec.len(),
                actual: phi.len(),
            });
        }
        let mut sum = 0.0_f64;
        for (&p, &f) in phi.iter().zip(force_vec.iter()) {
            sum += p * f;
        }
        out.push(sum);
    }
    Ok(out)
}

fn usize_to_f64(value: usize) -> f64 {
    let hi = u32::try_from(value >> 32).unwrap_or(0);
    let lo = u32::try_from(value & 0xffff_ffff).unwrap_or(0);
    f64::from(hi) * 4_294_967_296.0 + f64::from(lo)
}

fn eval_frf_point_unroll4(w_sq: &[f64], c_mod: &[f64], f_mod: &[f64], w: f64) -> (f64, f64) {
    let w2 = w * w;
    let (wc, wr) = w_sq.as_chunks::<4>();
    let (cc, cr) = c_mod.as_chunks::<4>();
    let (fc, fr) = f_mod.as_chunks::<4>();
    let (mut re0, mut re1, mut re2, mut re3) = (0.0, 0.0, 0.0, 0.0);
    let (mut im0, mut im1, mut im2, mut im3) = (0.0, 0.0, 0.0, 0.0);
    for ((w4, c4), f4) in wc.iter().zip(cc.iter()).zip(fc.iter()) {
        let [w0, w1, w2m, w3] = *w4;
        let [c0, c1, c2, c3] = *c4;
        let [f0, f1, f2, f3] = *f4;

        let dr0 = w0 - w2;
        let di0 = c0 * w;
        let s0 = f0 / (dr0 * dr0 + di0 * di0);
        re0 += dr0 * s0;
        im0 -= di0 * s0;

        let dr1 = w1 - w2;
        let di1 = c1 * w;
        let s1 = f1 / (dr1 * dr1 + di1 * di1);
        re1 += dr1 * s1;
        im1 -= di1 * s1;

        let dr2 = w2m - w2;
        let di2 = c2 * w;
        let s2 = f2 / (dr2 * dr2 + di2 * di2);
        re2 += dr2 * s2;
        im2 -= di2 * s2;

        let dr3 = w3 - w2;
        let di3 = c3 * w;
        let s3 = f3 / (dr3 * dr3 + di3 * di3);
        re3 += dr3 * s3;
        im3 -= di3 * s3;
    }
    let mut re = (re0 + re1) + (re2 + re3);
    let mut im = (im0 + im1) + (im2 + im3);
    for ((&wi2, &ci), &fi) in wr.iter().zip(cr.iter()).zip(fr.iter()) {
        let dr = wi2 - w2;
        let di = ci * w;
        let s = fi / (dr * dr + di * di);
        re += dr * s;
        im -= di * s;
    }
    (re, im)
}

fn validate_frf_inputs(
    modes: &[f64],
    damping_ratio: f64,
    force_modal: &[f64],
    freq_start_hz: f64,
    freq_end_hz: f64,
    n_points: usize,
) -> Result<(), ModalError> {
    if modes.is_empty() {
        return Err(ModalError::EmptySystem);
    }
    if modes.len() != force_modal.len() {
        return Err(ModalError::DimensionMismatch {
            expected: modes.len(),
            actual: force_modal.len(),
        });
    }
    if !damping_ratio.is_finite() || damping_ratio <= 0.0 {
        return Err(ModalError::InvalidParameter(
            "damping ratio must be finite and positive",
        ));
    }
    if !freq_start_hz.is_finite()
        || !freq_end_hz.is_finite()
        || freq_start_hz < 0.0
        || freq_end_hz < freq_start_hz
    {
        return Err(ModalError::InvalidParameter(
            "frequency sweep bounds must satisfy 0 <= start <= end",
        ));
    }
    if n_points == 0 {
        return Err(ModalError::InvalidParameter(
            "frequency sweep must have at least one point",
        ));
    }
    for (&freq, &force) in modes.iter().zip(force_modal.iter()) {
        if !freq.is_finite() || freq <= 0.0 {
            return Err(ModalError::InvalidParameter(
                "natural frequencies must be finite and positive",
            ));
        }
        if !force.is_finite() {
            return Err(ModalError::InvalidParameter(
                "modal force entries must be finite",
            ));
        }
    }
    Ok(())
}

pub fn harmonic_frf_sweep(
    modes: &[f64],
    damping_ratio: f64,
    force_modal: &[f64],
    freq_start_hz: f64,
    freq_end_hz: f64,
    n_points: usize,
) -> Result<HarmonicFrfResult, ModalError> {
    validate_frf_inputs(
        modes,
        damping_ratio,
        force_modal,
        freq_start_hz,
        freq_end_hz,
        n_points,
    )?;
    let n_modes = modes.len();
    let mut w_sq = Vec::with_capacity(n_modes);
    let mut c_mod = Vec::with_capacity(n_modes);
    for &freq_hz in modes {
        let wi = TAU * freq_hz;
        w_sq.push(wi * wi);
        c_mod.push(2.0 * damping_ratio * wi);
    }
    let step = if n_points > 1 {
        (freq_end_hz - freq_start_hz) / usize_to_f64(n_points - 1)
    } else {
        0.0
    };
    let mut freqs_hz = Vec::with_capacity(n_points);
    let mut real = Vec::with_capacity(n_points);
    let mut imag = Vec::with_capacity(n_points);
    let mut magnitude = Vec::with_capacity(n_points);
    let mut phase_rad = Vec::with_capacity(n_points);
    let mut peak_freq_hz = freq_start_hz;
    let mut peak_magnitude = -1.0_f64;

    for k in 0..n_points {
        let freq = freq_start_hz + step * usize_to_f64(k);
        let (re, im) = eval_frf_point_unroll4(&w_sq, &c_mod, force_modal, TAU * freq);
        let mag = (re * re + im * im).sqrt();
        let phase = im.atan2(re);
        freqs_hz.push(freq);
        real.push(re);
        imag.push(im);
        magnitude.push(mag);
        phase_rad.push(phase);
        if mag > peak_magnitude {
            peak_magnitude = mag;
            peak_freq_hz = freq;
        }
    }
    Ok(HarmonicFrfResult {
        freqs_hz,
        real,
        imag,
        magnitude,
        phase_rad,
        peak_freq_hz,
        peak_magnitude,
        quality_factor_q: 1.0 / (2.0 * damping_ratio),
    })
}

pub fn campbell_check(
    natural_freqs_hz: &[f64],
    operating_rpm: f64,
    harmonics: &[f64],
    margin_pct: f64,
) -> Result<CampbellReport, ModalError> {
    if natural_freqs_hz.is_empty() || harmonics.is_empty() {
        return Err(ModalError::EmptySystem);
    }
    if !operating_rpm.is_finite() || operating_rpm < 0.0 {
        return Err(ModalError::InvalidParameter(
            "operating rpm must be finite and non-negative",
        ));
    }
    if !margin_pct.is_finite() || margin_pct < 0.0 {
        return Err(ModalError::InvalidParameter(
            "campbell margin must be finite and non-negative",
        ));
    }
    let rotor_hz = operating_rpm / 60.0;
    let mut crossings = Vec::with_capacity(natural_freqs_hz.len().saturating_mul(harmonics.len()));
    let mut min_margin_pct = f64::INFINITY;
    let mut worst_crossing: Option<CampbellCrossing> = None;
    let mut all_pass = true;

    for &harmonic in harmonics {
        if !harmonic.is_finite() || harmonic <= 0.0 {
            return Err(ModalError::InvalidParameter(
                "harmonics must be finite and positive",
            ));
        }
        let excitation_hz = rotor_hz * harmonic;
        for (mode_index, &natural_freq_hz) in natural_freqs_hz.iter().enumerate() {
            if !natural_freq_hz.is_finite() || natural_freq_hz <= 0.0 {
                return Err(ModalError::InvalidParameter(
                    "natural frequencies must be finite and positive",
                ));
            }
            let critical_rpm = (natural_freq_hz / harmonic) * 60.0;
            let margin = ((natural_freq_hz - excitation_hz).abs() / natural_freq_hz) * 100.0;
            let passes = margin >= margin_pct;
            if !passes {
                all_pass = false;
            }
            let crossing = CampbellCrossing {
                mode_index,
                natural_freq_hz,
                harmonic,
                excitation_hz,
                critical_rpm,
                margin_pct: margin,
                passes,
            };
            if margin < min_margin_pct {
                min_margin_pct = margin;
                worst_crossing = Some(crossing);
            }
            crossings.push(crossing);
        }
    }

    Ok(CampbellReport {
        operating_rpm,
        required_margin_pct: margin_pct,
        min_margin_pct,
        passes: all_pass,
        worst_crossing,
        crossings,
    })
}

#[cfg(test)]
#[path = "frf.test.rs"]
mod tests;
