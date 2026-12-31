use std::f64::consts::PI;

use crate::error::SimError;

pub const GRAVITY_M_S2: f64 = 9.80665;
pub const SKF_61900_C_N: f64 = 2700.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PumpParams {
    pub d2_m: f64,
    pub b2_m: f64,
    pub d_eye_m: f64,
    pub d_shaft_m: f64,
    pub d_shroud_m: f64,
    pub z_blades: u32,
    pub beta2_rad: f64,
    pub rpm: f64,
    pub flow_m3_s: f64,
    pub flow_bep_m3_s: f64,
    pub density_kg_m3: f64,
    pub hydraulic_eff: f64,
    pub blockage_psi2: f64,
    pub belt_tension_n: f64,
    pub bearing_span_m: f64,
    pub overhang_m: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PumpResult {
    pub u2_m_s: f64,
    pub c_m2_m_s: f64,
    pub wiesner_slip: f64,
    pub pfleiderer_slip: f64,
    pub h_th_m: f64,
    pub head_m: f64,
    pub specific_speed_nq: f64,
    pub radial_thrust_n: f64,
    pub axial_thrust_n: f64,
    pub hydraulic_power_w: f64,
    pub skf_bearing_radial_n: f64,
    pub skf_equivalent_p_n: f64,
    pub l10_hours: f64,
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

pub fn wiesner_slip_factor(beta2_rad: f64, z_blades: u32) -> Result<f64, SimError> {
    if z_blades == 0 {
        return Err(SimError::InvalidSpec {
            field: "pump.z_blades",
            detail: "must be >= 1".to_owned(),
        });
    }
    if !beta2_rad.is_finite() || beta2_rad <= 0.0 || beta2_rad >= PI {
        return Err(SimError::InvalidSpec {
            field: "pump.beta2_rad",
            detail: "blade exit angle must lie in (0, pi)".to_owned(),
        });
    }
    let sigma = 1.0 - beta2_rad.sin().sqrt() / f64::from(z_blades).powf(0.7);
    Ok(sigma.clamp(0.1, 1.0))
}

pub fn pfleiderer_slip_factor(beta2_rad: f64, z_blades: u32, a_coeff: f64) -> Result<f64, SimError> {
    if z_blades == 0 {
        return Err(SimError::InvalidSpec {
            field: "pump.z_blades",
            detail: "must be >= 1".to_owned(),
        });
    }
    if !beta2_rad.is_finite() || beta2_rad <= 0.0 || beta2_rad >= PI {
        return Err(SimError::InvalidSpec {
            field: "pump.beta2_rad",
            detail: "blade exit angle must lie in (0, pi)".to_owned(),
        });
    }
    check_pos("pump.pfleiderer_a", a_coeff)?;
    let sigma = 1.0 - (a_coeff / f64::from(z_blades)) * (1.0 + beta2_rad.sin() / 1.2);
    Ok(sigma.clamp(0.1, 1.0))
}

pub fn ball_bearing_l10h(dyn_c_n: f64, equiv_p_n: f64, rpm: f64) -> Result<f64, SimError> {
    check_pos("bearing.dyn_c_n", dyn_c_n)?;
    check_pos("bearing.equiv_p_n", equiv_p_n)?;
    check_pos("bearing.rpm", rpm)?;
    Ok((1.0e6 / (60.0 * rpm)) * (dyn_c_n / equiv_p_n).powi(3))
}

pub fn solve_pump(p: &PumpParams) -> Result<PumpResult, SimError> {
    check_pos("pump.d2_m", p.d2_m)?;
    check_pos("pump.b2_m", p.b2_m)?;
    check_pos("pump.d_eye_m", p.d_eye_m)?;
    check_pos("pump.d_shaft_m", p.d_shaft_m)?;
    check_pos("pump.d_shroud_m", p.d_shroud_m)?;
    check_pos("pump.rpm", p.rpm)?;
    check_pos("pump.flow_bep_m3_s", p.flow_bep_m3_s)?;
    check_pos("pump.density_kg_m3", p.density_kg_m3)?;
    check_pos("pump.bearing_span_m", p.bearing_span_m)?;
    if !p.flow_m3_s.is_finite() || p.flow_m3_s < 0.0 {
        return Err(SimError::InvalidSpec {
            field: "pump.flow_m3_s",
            detail: "must be finite and >= 0".to_owned(),
        });
    }
    if !p.hydraulic_eff.is_finite() || p.hydraulic_eff <= 0.0 || p.hydraulic_eff > 1.0 {
        return Err(SimError::InvalidSpec {
            field: "pump.hydraulic_eff",
            detail: "must lie in (0, 1]".to_owned(),
        });
    }
    if !p.blockage_psi2.is_finite() || p.blockage_psi2 <= 0.0 || p.blockage_psi2 > 1.0 {
        return Err(SimError::InvalidSpec {
            field: "pump.blockage_psi2",
            detail: "must lie in (0, 1]".to_owned(),
        });
    }
    if !p.belt_tension_n.is_finite() || p.belt_tension_n < 0.0 {
        return Err(SimError::InvalidSpec {
            field: "pump.belt_tension_n",
            detail: "must be finite and >= 0".to_owned(),
        });
    }
    if !p.overhang_m.is_finite() || p.overhang_m < 0.0 {
        return Err(SimError::InvalidSpec {
            field: "pump.overhang_m",
            detail: "must be finite and >= 0".to_owned(),
        });
    }

    let u2_m_s = PI * p.d2_m * p.rpm / 60.0;
    let c_m2_m_s = p.flow_m3_s / (PI * p.d2_m * p.b2_m * p.blockage_psi2);
    let wiesner_slip = wiesner_slip_factor(p.beta2_rad, p.z_blades)?;
    let pfleiderer_slip = pfleiderer_slip_factor(p.beta2_rad, p.z_blades, 0.75)?;
    let cot_b2 = p.beta2_rad.cos() / p.beta2_rad.sin();
    let cu2 = (wiesner_slip * u2_m_s - c_m2_m_s * cot_b2).max(0.0);
    let h_th_m = u2_m_s * cu2 / GRAVITY_M_S2;
    let head_m = p.hydraulic_eff * h_th_m;
    let specific_speed_nq = if head_m > 0.0 {
        p.rpm * p.flow_m3_s.sqrt() / head_m.powf(0.75)
    } else {
        0.0
    };

    let q_ratio = p.flow_m3_s / p.flow_bep_m3_s;
    let k_r = 0.36 * (1.0 - q_ratio * q_ratio).max(0.0);
    let delta_p = p.density_kg_m3 * GRAVITY_M_S2 * head_m;
    let radial_thrust_n = k_r * p.d2_m * p.b2_m * delta_p;

    let a_shroud = 0.25 * PI * (p.d_shroud_m * p.d_shroud_m - p.d_shaft_m * p.d_shaft_m).max(0.0);
    let a_eye = (0.25 * PI * p.d_eye_m * p.d_eye_m).max(1e-9);
    let c_eye = p.flow_m3_s / a_eye;
    let axial_thrust_n = a_shroud * 0.75 * delta_p - p.density_kg_m3 * p.flow_m3_s * c_eye;
    let hydraulic_power_w = delta_p * p.flow_m3_s;

    let lever = (p.bearing_span_m + p.overhang_m) / p.bearing_span_m;
    let skf_bearing_radial_n = radial_thrust_n * 0.5 + p.belt_tension_n * lever;
    let f_a_abs = axial_thrust_n.abs();
    let skf_equivalent_p_n = (0.56 * skf_bearing_radial_n + 1.45 * f_a_abs)
        .max(skf_bearing_radial_n)
        .max(1e-3);
    let l10_hours = ball_bearing_l10h(SKF_61900_C_N, skf_equivalent_p_n, p.rpm)?;

    Ok(PumpResult {
        u2_m_s,
        c_m2_m_s,
        wiesner_slip,
        pfleiderer_slip,
        h_th_m,
        head_m,
        specific_speed_nq,
        radial_thrust_n,
        axial_thrust_n,
        hydraulic_power_w,
        skf_bearing_radial_n,
        skf_equivalent_p_n,
        l10_hours,
    })
}
