use std::f64::consts::PI;

use crate::error::SimError;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StirlingParams {
    pub v_se_m3: f64,
    pub v_sc_m3: f64,
    pub v_dead_h_m3: f64,
    pub v_dead_r_m3: f64,
    pub v_dead_k_m3: f64,
    pub t_e_k: f64,
    pub t_c_k: f64,
    pub phase_rad: f64,
    pub p_mean_pa: f64,
    pub p_buffer_pa: f64,
    pub bore_m: f64,
    pub rpm: f64,
    pub gamma: f64,
    pub cp_j_kg_k: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SchmidtResult {
    pub p_min_pa: f64,
    pub p_max_pa: f64,
    pub p_mean_pa: f64,
    pub work_j: f64,
    pub power_w: f64,
    pub peak_piston_force_n: f64,
    pub beale_number: f64,
    pub west_number: f64,
    pub t_r_k: f64,
    pub gas_mass_kg: f64,
    pub pressure_pa: Vec<f64>,
    pub piston_force_n: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AdiabaticResult {
    pub p_min_pa: f64,
    pub p_max_pa: f64,
    pub p_mean_pa: f64,
    pub work_j: f64,
    pub power_w: f64,
    pub q_h_j: f64,
    pub q_k_j: f64,
    pub q_r_j: f64,
    pub thermal_eff: f64,
    pub peak_piston_force_n: f64,
    pub cycles: usize,
    pub converged: bool,
    pub t_e_range_k: (f64, f64),
    pub t_c_range_k: (f64, f64),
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

fn check_non_neg(field: &'static str, v: f64) -> Result<(), SimError> {
    if !v.is_finite() {
        return Err(SimError::NonFinite { field, value: v });
    }
    if v < 0.0 {
        return Err(SimError::InvalidSpec { field, detail: format!("must be >= 0, got {v}") });
    }
    Ok(())
}

fn validate_params(p: &StirlingParams, steps: usize) -> Result<(f64, f64), SimError> {
    check_pos("stirling.v_se_m3", p.v_se_m3)?;
    check_pos("stirling.v_sc_m3", p.v_sc_m3)?;
    check_non_neg("stirling.v_dead_h_m3", p.v_dead_h_m3)?;
    check_non_neg("stirling.v_dead_r_m3", p.v_dead_r_m3)?;
    check_non_neg("stirling.v_dead_k_m3", p.v_dead_k_m3)?;
    check_pos("stirling.t_e_k", p.t_e_k)?;
    check_pos("stirling.t_c_k", p.t_c_k)?;
    check_pos("stirling.p_mean_pa", p.p_mean_pa)?;
    check_non_neg("stirling.p_buffer_pa", p.p_buffer_pa)?;
    check_pos("stirling.bore_m", p.bore_m)?;
    check_pos("stirling.rpm", p.rpm)?;
    check_pos("stirling.gamma", p.gamma)?;
    check_pos("stirling.cp_j_kg_k", p.cp_j_kg_k)?;
    if p.gamma <= 1.0 {
        return Err(SimError::InvalidSpec {
            field: "stirling.gamma",
            detail: "heat capacity ratio must be > 1".to_owned(),
        });
    }
    if p.t_e_k <= p.t_c_k {
        return Err(SimError::InvalidSpec {
            field: "stirling.t_e_k",
            detail: "expansion temperature must exceed compression temperature".to_owned(),
        });
    }
    if steps < 36 {
        return Err(SimError::InvalidSpec {
            field: "stirling.steps",
            detail: "must be >= 36 crank steps per cycle".to_owned(),
        });
    }
    let t_r_k = (p.t_e_k - p.t_c_k) / (p.t_e_k / p.t_c_k).ln();
    let gas_r = p.cp_j_kg_k * (p.gamma - 1.0) / p.gamma;
    Ok((t_r_k, gas_r))
}

fn steps_f64(steps: usize) -> Result<f64, SimError> {
    let u = u32::try_from(steps).map_err(|_e| SimError::InvalidSpec {
        field: "stirling.steps",
        detail: "exceeds u32 range".to_owned(),
    })?;
    Ok(f64::from(u))
}

pub fn solve_schmidt(p: &StirlingParams, steps: usize) -> Result<SchmidtResult, SimError> {
    let (t_r_k, gas_r) = validate_params(p, steps)?;
    let n_f = steps_f64(steps)?;
    let dead_term = p.v_dead_h_m3 / p.t_e_k + p.v_dead_r_m3 / t_r_k + p.v_dead_k_m3 / p.t_c_k;
    let s_term = 0.5 * (p.v_se_m3 / p.t_e_k + p.v_sc_m3 / p.t_c_k) + dead_term;
    let b_cos = 0.5 * (p.v_se_m3 / p.t_e_k + (p.v_sc_m3 / p.t_c_k) * p.phase_rad.cos());
    let c_sin = 0.5 * (p.v_sc_m3 / p.t_c_k) * p.phase_rad.sin();
    let b_amp = b_cos.hypot(c_sin) / s_term;
    let root = (1.0 - b_amp * b_amp).max(1e-12).sqrt();
    let gas_mass_kg = p.p_mean_pa * s_term * root / gas_r;
    let p_min_pa = p.p_mean_pa * ((1.0 - b_amp) / (1.0 + b_amp)).sqrt();
    let p_max_pa = p.p_mean_pa * ((1.0 + b_amp) / (1.0 - b_amp)).sqrt();

    let dth = 2.0 * PI / n_f;
    let area_p = 0.25 * PI * p.bore_m * p.bore_m;
    let mut pressure_pa = Vec::with_capacity(steps);
    let mut piston_force_n = Vec::with_capacity(steps);
    let mut work_j = 0.0_f64;
    let mut peak_piston_force_n = 0.0_f64;

    for i in 0..steps {
        let idx_f = steps_f64(i)?;
        let th = idx_f * dth;
        let v_e = 0.5 * p.v_se_m3 * (1.0 - th.cos());
        let v_c = 0.5 * p.v_sc_m3 * (1.0 - (th - p.phase_rad).cos());
        let dv_e = 0.5 * p.v_se_m3 * th.sin() * dth;
        let dv_c = 0.5 * p.v_sc_m3 * (th - p.phase_rad).sin() * dth;
        let press = gas_mass_kg * gas_r / (v_e / p.t_e_k + dead_term + v_c / p.t_c_k);
        let force = (press - p.p_buffer_pa) * area_p;
        if force.abs() > peak_piston_force_n {
            peak_piston_force_n = force.abs();
        }
        work_j += press * (dv_e + dv_c);
        pressure_pa.push(press);
        piston_force_n.push(force);
    }

    let freq_hz = p.rpm / 60.0;
    let power_w = work_j * freq_hz;
    let beale_number = power_w / (p.p_mean_pa * p.v_se_m3 * freq_hz);
    let west_number = beale_number * (p.t_e_k + p.t_c_k) / (p.t_e_k - p.t_c_k);

    Ok(SchmidtResult {
        p_min_pa,
        p_max_pa,
        p_mean_pa: p.p_mean_pa,
        work_j,
        power_w,
        peak_piston_force_n,
        beale_number,
        west_number,
        t_r_k,
        gas_mass_kg,
        pressure_pa,
        piston_force_n,
    })
}

struct AdiabaticDeriv {
    dt_c: f64,
    dt_e: f64,
    press: f64,
    dv_c: f64,
    dv_e: f64,
    dq_k: f64,
    dq_r: f64,
    dq_h: f64,
}

struct AdiabaticCtx<'a> {
    p: &'a StirlingParams,
    gas_r: f64,
    cv: f64,
    mass: f64,
    t_r: f64,
}

fn adiabatic_rhs(ctx: &AdiabaticCtx<'_>, th: f64, t_c: f64, t_e: f64) -> AdiabaticDeriv {
    let AdiabaticCtx { p, gas_r, cv, mass, t_r } = *ctx;
    let v_cl_e = 0.02 * p.v_se_m3;
    let v_cl_c = 0.02 * p.v_sc_m3;
    let v_e = v_cl_e + 0.5 * p.v_se_m3 * (1.0 - th.cos());
    let v_c = v_cl_c + 0.5 * p.v_sc_m3 * (1.0 - (th - p.phase_rad).cos());
    let dv_e = 0.5 * p.v_se_m3 * th.sin();
    let dv_c = 0.5 * p.v_sc_m3 * (th - p.phase_rad).sin();
    let dead_sum = p.v_dead_k_m3 / p.t_c_k + p.v_dead_r_m3 / t_r + p.v_dead_h_m3 / p.t_e_k;
    let press = mass * gas_r / (v_c / t_c + dead_sum + v_e / t_e);
    let m_c = press * v_c / (gas_r * t_c);
    let m_e = press * v_e / (gas_r * t_e);
    let m_k = press * p.v_dead_k_m3 / (gas_r * p.t_c_k);
    let m_r = press * p.v_dead_r_m3 / (gas_r * t_r);

    let mut t_ck = p.t_c_k;
    let mut t_he = p.t_e_k;
    let mut dp_over_p = 0.0_f64;
    let mut dm_c = 0.0_f64;
    let mut dm_e = 0.0_f64;
    for _ in 0..3 {
        let num = -p.gamma * (dv_c / t_ck + dv_e / t_he);
        let den = v_c / t_ck + p.gamma * dead_sum + v_e / t_he;
        dp_over_p = num / den;
        let dp = press * dp_over_p;
        dm_c = (press * dv_c + v_c * dp / p.gamma) / (gas_r * t_ck);
        dm_e = (press * dv_e + v_e * dp / p.gamma) / (gas_r * t_he);
        t_ck = if dm_c < 0.0 { t_c } else { p.t_c_k };
        t_he = if dm_e > 0.0 { p.t_e_k } else { t_e };
    }
    let dm_k = m_k * dp_over_p;
    let dm_r = m_r * dp_over_p;
    let ga_ck = -dm_c;
    let ga_kr = ga_ck - dm_k;
    let ga_rh = ga_kr - dm_r;
    let ga_he = dm_e;
    let t_kr = p.t_c_k;
    let t_rh = p.t_e_k;
    let dq_k = p.v_dead_k_m3 * (press * dp_over_p) * cv / gas_r
        - p.cp_j_kg_k * (t_ck * ga_ck - t_kr * ga_kr);
    let dq_r = p.v_dead_r_m3 * (press * dp_over_p) * cv / gas_r
        - p.cp_j_kg_k * (t_kr * ga_kr - t_rh * ga_rh);
    let dq_h = p.v_dead_h_m3 * (press * dp_over_p) * cv / gas_r
        - p.cp_j_kg_k * (t_rh * ga_rh - t_he * ga_he);
    let dt_c = t_c * (dp_over_p + dv_c / v_c - dm_c / m_c);
    let dt_e = t_e * (dp_over_p + dv_e / v_e - dm_e / m_e);
    AdiabaticDeriv { dt_c, dt_e, press, dv_c, dv_e, dq_k, dq_r, dq_h }
}

pub fn solve_adiabatic(p: &StirlingParams, steps: usize) -> Result<AdiabaticResult, SimError> {
    let (t_r, gas_r) = validate_params(p, steps)?;
    let cv = p.cp_j_kg_k - gas_r;
    let v_cl_e = 0.02 * p.v_se_m3;
    let v_cl_c = 0.02 * p.v_sc_m3;
    let mass = p.p_mean_pa
        * (0.5 * p.v_se_m3 / p.t_e_k
            + 0.5 * p.v_sc_m3 / p.t_c_k
            + v_cl_e / p.t_e_k
            + v_cl_c / p.t_c_k
            + p.v_dead_h_m3 / p.t_e_k
            + p.v_dead_r_m3 / t_r
            + p.v_dead_k_m3 / p.t_c_k)
        / gas_r;

    let dth = 2.0 * PI / steps_f64(steps)?;
    let area_p = 0.25 * PI * p.bore_m * p.bore_m;
    let mut t_c = p.t_c_k;
    let mut t_e = p.t_e_k;
    let mut converged = false;
    let mut cycles = 0_usize;
    let mut last = (f64::INFINITY, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let mut t_e_range = (t_e, t_e);
    let mut t_c_range = (t_c, t_c);

    let ctx = AdiabaticCtx { p, gas_r, cv, mass, t_r };
    for cyc in 1..=25 {
        cycles = cyc;
        let (tc0, te0) = (t_c, t_e);
        let (mut p_min, mut p_max, mut p_sum) = (f64::INFINITY, 0.0_f64, 0.0_f64);
        let (mut work, mut q_k, mut q_r, mut q_h, mut peak_f) =
            (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
        let (mut te_lo, mut te_hi, mut tc_lo, mut tc_hi) = (t_e, t_e, t_c, t_c);
        for i in 0..steps {
            let th = steps_f64(i)? * dth;
            let k1 = adiabatic_rhs(&ctx, th, t_c, t_e);
            let k2 = adiabatic_rhs(
                &ctx, th + 0.5 * dth,
                t_c + 0.5 * dth * k1.dt_c, t_e + 0.5 * dth * k1.dt_e,
            );
            let k3 = adiabatic_rhs(
                &ctx, th + 0.5 * dth,
                t_c + 0.5 * dth * k2.dt_c, t_e + 0.5 * dth * k2.dt_e,
            );
            let k4 = adiabatic_rhs(
                &ctx, th + dth,
                t_c + dth * k3.dt_c, t_e + dth * k3.dt_e,
            );
            t_c = (t_c + (dth / 6.0) * (k1.dt_c + 2.0 * k2.dt_c + 2.0 * k3.dt_c + k4.dt_c))
                .max(0.2 * p.t_c_k);
            t_e = (t_e + (dth / 6.0) * (k1.dt_e + 2.0 * k2.dt_e + 2.0 * k3.dt_e + k4.dt_e))
                .max(0.2 * p.t_c_k);
            p_min = p_min.min(k1.press);
            p_max = p_max.max(k1.press);
            p_sum += k1.press;
            work += k1.press * (k1.dv_c + k1.dv_e) * dth;
            q_k += k1.dq_k * dth;
            q_r += k1.dq_r * dth;
            q_h += k1.dq_h * dth;
            peak_f = peak_f.max(((k1.press - p.p_buffer_pa) * area_p).abs());
            te_lo = te_lo.min(t_e);
            te_hi = te_hi.max(t_e);
            tc_lo = tc_lo.min(t_c);
            tc_hi = tc_hi.max(t_c);
        }
        t_e_range = (te_lo, te_hi);
        t_c_range = (tc_lo, tc_hi);
        last = (p_min, p_max, p_sum / steps_f64(steps)?, work, q_k, q_r, q_h, peak_f);
        if (t_c - tc0).abs() < 1e-3 && (t_e - te0).abs() < 1e-3 {
            converged = true;
            break;
        }
    }

    let (p_min_pa, p_max_pa, p_mean_pa, work_j, q_k_j, q_r_j, q_h_j, peak_piston_force_n) = last;
    let power_w = work_j * (p.rpm / 60.0);
    let thermal_eff = if q_h_j.abs() > 1e-12 { work_j / q_h_j } else { 0.0 };
    Ok(AdiabaticResult {
        p_min_pa,
        p_max_pa,
        p_mean_pa,
        work_j,
        power_w,
        q_h_j,
        q_k_j,
        q_r_j,
        thermal_eff,
        peak_piston_force_n,
        cycles,
        converged,
        t_e_range_k: t_e_range,
        t_c_range_k: t_c_range,
    })
}

pub fn gedeon_wood_nusselt(re: f64, pr: f64, porosity: f64) -> Result<f64, SimError> {
    check_non_neg("gedeon_wood.re", re)?;
    check_pos("gedeon_wood.pr", pr)?;
    if !porosity.is_finite() || porosity <= 0.0 || porosity >= 1.0 {
        return Err(SimError::InvalidSpec {
            field: "gedeon_wood.porosity",
            detail: "must lie in (0, 1)".to_owned(),
        });
    }
    Ok((1.0 + 0.99 * (re * pr).powf(0.66)) * porosity.powf(1.79))
}

pub fn gedeon_wood_convection_h(
    re: f64,
    pr: f64,
    porosity: f64,
    k_gas_w_mk: f64,
    d_h_m: f64,
) -> Result<f64, SimError> {
    check_pos("gedeon_wood.k_gas_w_mk", k_gas_w_mk)?;
    check_pos("gedeon_wood.d_h_m", d_h_m)?;
    Ok(gedeon_wood_nusselt(re, pr, porosity)? * k_gas_w_mk / d_h_m)
}

pub fn annular_fin_efficiency(
    h_w_m2k: f64,
    k_w_mk: f64,
    r_inner_m: f64,
    r_outer_m: f64,
    thickness_m: f64,
) -> Result<f64, SimError> {
    check_pos("fin.h_w_m2k", h_w_m2k)?;
    check_pos("fin.k_w_mk", k_w_mk)?;
    check_pos("fin.r_inner_m", r_inner_m)?;
    check_pos("fin.r_outer_m", r_outer_m)?;
    check_pos("fin.thickness_m", thickness_m)?;
    if r_outer_m <= r_inner_m {
        return Err(SimError::InvalidSpec {
            field: "fin.r_outer_m",
            detail: "outer radius must exceed inner radius".to_owned(),
        });
    }
    let m = (2.0 * h_w_m2k / (k_w_mk * thickness_m)).sqrt();
    let l_c = (r_outer_m - r_inner_m) + 0.5 * thickness_m;
    let ml = m * l_c;
    if ml < 1e-6 {
        return Ok(1.0);
    }
    Ok(ml.tanh() / ml)
}
