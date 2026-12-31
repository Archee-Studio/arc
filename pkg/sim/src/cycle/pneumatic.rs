use std::f64::consts::PI;

use crate::error::SimError;

pub const ISO_6358_T0_K: f64 = 293.15;
pub const ISO_6358_RHO0: f64 = 1.185;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PneumaticMotorParams {
    pub cylinders: usize,
    pub bore_m: f64,
    pub crank_r_m: f64,
    pub rod_len_m: f64,
    pub p_supply_pa: f64,
    pub p_atm_pa: f64,
    pub t_supply_k: f64,
    pub cutoff_rad: f64,
    pub polytropic_n: f64,
    pub conductance_c: f64,
    pub critical_b: f64,
    pub rpm: f64,
    pub double_acting: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PneumaticMotorResult {
    pub mean_torque_nm: f64,
    pub min_torque_nm: f64,
    pub max_torque_nm: f64,
    pub torque_ripple_ratio: f64,
    pub power_w: f64,
    pub harmonic_6_nm: f64,
    pub harmonic_12_nm: f64,
    pub harmonic_18_nm: f64,
    pub peak_admission_mdot_kg_s: f64,
    pub torque_nm: Vec<f64>,
}

fn check_pos(field: &'static str, v: f64) -> Result<(), SimError> {
    if !v.is_finite() {
        return Err(SimError::NonFinite { field, value: v });
    }
    if v <= 0.0 {
        return Err(SimError::InvalidSpec { field, detail: format!("must be > 0, got {v}") });
    }
    Ok(())
}

fn usize_f64(v: usize, field: &'static str) -> Result<f64, SimError> {
    let u = u32::try_from(v).map_err(|_e| SimError::InvalidSpec {
        field,
        detail: "exceeds u32 range".to_owned(),
    })?;
    Ok(f64::from(u))
}

pub fn iso_6358_mass_flow(
    p1_pa: f64,
    p2_pa: f64,
    t1_k: f64,
    conductance_c: f64,
    critical_b: f64,
) -> Result<f64, SimError> {
    check_pos("iso6358.p1_pa", p1_pa)?;
    check_pos("iso6358.t1_k", t1_k)?;
    check_pos("iso6358.conductance_c", conductance_c)?;
    if !p2_pa.is_finite() || p2_pa < 0.0 {
        return Err(SimError::InvalidSpec {
            field: "iso6358.p2_pa",
            detail: "must be finite and >= 0".to_owned(),
        });
    }
    if !critical_b.is_finite() || critical_b <= 0.0 || critical_b >= 1.0 {
        return Err(SimError::InvalidSpec {
            field: "iso6358.critical_b",
            detail: "must lie in (0, 1)".to_owned(),
        });
    }
    if p2_pa >= p1_pa {
        return Ok(0.0);
    }
    let mdot_choked = p1_pa * conductance_c * ISO_6358_RHO0 * (ISO_6358_T0_K / t1_k).sqrt();
    let ratio = p2_pa / p1_pa;
    if ratio <= critical_b {
        Ok(mdot_choked)
    } else {
        let term = (ratio - critical_b) / (1.0 - critical_b);
        Ok(mdot_choked * (1.0 - term * term).max(0.0).sqrt())
    }
}

fn slider_vol(th: f64, r: f64, l: f64, area: f64) -> f64 {
    let s = th.sin();
    let c = th.cos();
    let x = r * (1.0 - c) + l - (l * l - r * r * s * s).max(0.0).sqrt();
    let v_cl = 0.05 * 2.0 * r * area;
    v_cl + x * area
}

fn cyl_pressure(p: &PneumaticMotorParams, th_local: f64, area: f64) -> f64 {
    let th = th_local.rem_euclid(2.0 * PI);
    if th >= PI {
        return p.p_atm_pa;
    }
    if th <= p.cutoff_rad {
        return p.p_supply_pa;
    }
    let v_cut = slider_vol(p.cutoff_rad, p.crank_r_m, p.rod_len_m, area);
    let v_now = slider_vol(th, p.crank_r_m, p.rod_len_m, area);
    (p.p_supply_pa * (v_cut / v_now).powf(p.polytropic_n)).max(p.p_atm_pa)
}

fn torque_factor(th: f64, lam: f64) -> f64 {
    let s = th.sin();
    let c = th.cos();
    s + lam * s * c / (1.0 - lam * lam * s * s).max(1e-9).sqrt()
}

fn harmonic_amplitude(samples: &[f64], order: usize) -> Result<f64, SimError> {
    let n = samples.len();
    let n_f = usize_f64(n, "pneumatic.steps")?;
    let ord_f = usize_f64(order, "pneumatic.order")?;
    let (mut re, mut im) = (0.0_f64, 0.0_f64);
    for (i, &y) in samples.iter().enumerate() {
        let ang = 2.0 * PI * ord_f * usize_f64(i, "pneumatic.idx")? / n_f;
        re += y * ang.cos();
        im -= y * ang.sin();
    }
    Ok(2.0 * re.hypot(im) / n_f)
}

pub fn solve_pneumatic_motor(
    p: &PneumaticMotorParams,
    steps: usize,
) -> Result<PneumaticMotorResult, SimError> {
    if p.cylinders == 0 {
        return Err(SimError::InvalidSpec {
            field: "pneumatic.cylinders",
            detail: "must be >= 1".to_owned(),
        });
    }
    check_pos("pneumatic.bore_m", p.bore_m)?;
    check_pos("pneumatic.crank_r_m", p.crank_r_m)?;
    check_pos("pneumatic.rod_len_m", p.rod_len_m)?;
    check_pos("pneumatic.p_supply_pa", p.p_supply_pa)?;
    check_pos("pneumatic.p_atm_pa", p.p_atm_pa)?;
    check_pos("pneumatic.t_supply_k", p.t_supply_k)?;
    check_pos("pneumatic.polytropic_n", p.polytropic_n)?;
    check_pos("pneumatic.conductance_c", p.conductance_c)?;
    check_pos("pneumatic.rpm", p.rpm)?;
    if p.rod_len_m <= p.crank_r_m {
        return Err(SimError::InvalidSpec {
            field: "pneumatic.rod_len_m",
            detail: "rod length must exceed crank radius".to_owned(),
        });
    }
    if p.p_supply_pa <= p.p_atm_pa {
        return Err(SimError::InvalidSpec {
            field: "pneumatic.p_supply_pa",
            detail: "supply pressure must exceed atmospheric pressure".to_owned(),
        });
    }
    if !p.cutoff_rad.is_finite() || p.cutoff_rad <= 0.0 || p.cutoff_rad > PI {
        return Err(SimError::InvalidSpec {
            field: "pneumatic.cutoff_rad",
            detail: "must lie in (0, pi]".to_owned(),
        });
    }
    if steps < 72 {
        return Err(SimError::InvalidSpec {
            field: "pneumatic.steps",
            detail: "must be >= 72".to_owned(),
        });
    }

    let area = 0.25 * PI * p.bore_m * p.bore_m;
    let lam = p.crank_r_m / p.rod_len_m;
    let n_f = usize_f64(steps, "pneumatic.steps")?;
    let cyl_f = usize_f64(p.cylinders, "pneumatic.cylinders")?;
    let dth = 2.0 * PI / n_f;
    let phase_step = 2.0 * PI / cyl_f;
    let mut torque_nm = Vec::with_capacity(steps);
    let (mut t_sum, mut t_min, mut t_max) = (0.0_f64, f64::INFINITY, f64::NEG_INFINITY);

    for i in 0..steps {
        let th = usize_f64(i, "pneumatic.idx")? * dth;
        let mut t_tot = 0.0_f64;
        for k in 0..p.cylinders {
            let th_k = (th + usize_f64(k, "pneumatic.cyl")? * phase_step).rem_euclid(2.0 * PI);
            let p_k = cyl_pressure(p, th_k, area);
            let f_k = (p_k - p.p_atm_pa) * area;
            t_tot += f_k * p.crank_r_m * torque_factor(th_k, lam);
            if p.double_acting {
                let th_b = (th_k + PI).rem_euclid(2.0 * PI);
                let p_b = cyl_pressure(p, th_b, area);
                let f_b = (p_b - p.p_atm_pa) * area;
                t_tot += f_b * p.crank_r_m * torque_factor(th_b, lam);
            }
        }
        t_sum += t_tot;
        t_min = t_min.min(t_tot);
        t_max = t_max.max(t_tot);
        torque_nm.push(t_tot);
    }

    let mean_torque_nm = t_sum / n_f;
    let torque_ripple_ratio = if mean_torque_nm.abs() > 1e-12 {
        (t_max - t_min) / mean_torque_nm
    } else {
        0.0
    };
    let omega = 2.0 * PI * p.rpm / 60.0;
    let power_w = mean_torque_nm * omega;
    let harmonic_6_nm = harmonic_amplitude(&torque_nm, 6)?;
    let harmonic_12_nm = harmonic_amplitude(&torque_nm, 12)?;
    let harmonic_18_nm = harmonic_amplitude(&torque_nm, 18)?;
    let peak_admission_mdot_kg_s =
        iso_6358_mass_flow(p.p_supply_pa, p.p_atm_pa, p.t_supply_k, p.conductance_c, p.critical_b)?;

    Ok(PneumaticMotorResult {
        mean_torque_nm,
        min_torque_nm: t_min,
        max_torque_nm: t_max,
        torque_ripple_ratio,
        power_w,
        harmonic_6_nm,
        harmonic_12_nm,
        harmonic_18_nm,
        peak_admission_mdot_kg_s,
        torque_nm,
    })
}
