use std::f64::consts::PI;

use crate::error::SimError;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SteamParams {
    pub p_admission_pa: f64,
    pub p_back_pa: f64,
    pub bore_m: f64,
    pub rod_dia_m: f64,
    pub stroke_m: f64,
    pub rod_len_m: f64,
    pub clearance_ratio: f64,
    pub cutoff_ratio: f64,
    pub polytropic_n: f64,
    pub diagram_factor: f64,
    pub double_acting: bool,
    pub rpm: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SteamResult {
    pub mep_theo_pa: f64,
    pub mep_actual_pa: f64,
    pub indicated_power_w: f64,
    pub peak_piston_force_n: f64,
    pub peak_comp_force_n: f64,
    pub peak_tens_force_n: f64,
    pub theta_cut_rad: f64,
    pub pressure_head_pa: Vec<f64>,
    pub pressure_crank_pa: Vec<f64>,
    pub piston_force_n: Vec<f64>,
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

fn steps_f64(steps: usize) -> Result<f64, SimError> {
    let u = u32::try_from(steps).map_err(|_e| SimError::InvalidSpec {
        field: "steam.steps",
        detail: "exceeds u32 range".to_owned(),
    })?;
    Ok(f64::from(u))
}

fn stroke_fraction(th: f64, crank_r: f64, rod_len: f64, stroke: f64) -> f64 {
    let s = th.sin();
    let c = th.cos();
    let x = crank_r * (1.0 - c) + rod_len - (rod_len * rod_len - crank_r * crank_r * s * s).max(0.0).sqrt();
    (x / stroke).clamp(0.0, 1.0)
}

fn cylinder_pressure(p: &SteamParams, th_local: f64, crank_r: f64) -> f64 {
    let th = th_local.rem_euclid(2.0 * PI);
    if th >= PI {
        return p.p_back_pa;
    }
    let f = stroke_fraction(th, crank_r, p.rod_len_m, p.stroke_m);
    if f <= p.cutoff_ratio {
        p.p_admission_pa
    } else {
        let v_cut = p.clearance_ratio + p.cutoff_ratio;
        let v = p.clearance_ratio + f;
        (p.p_admission_pa * (v_cut / v).powf(p.polytropic_n)).max(p.p_back_pa)
    }
}

fn find_cutoff_angle(p: &SteamParams, crank_r: f64) -> f64 {
    let (mut lo, mut hi) = (0.0_f64, PI);
    for _ in 0..48 {
        let mid = 0.5 * (lo + hi);
        if stroke_fraction(mid, crank_r, p.rod_len_m, p.stroke_m) < p.cutoff_ratio {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

pub fn solve_steam_indicator(p: &SteamParams, steps: usize) -> Result<SteamResult, SimError> {
    check_pos("steam.p_admission_pa", p.p_admission_pa)?;
    check_pos("steam.p_back_pa", p.p_back_pa)?;
    check_pos("steam.bore_m", p.bore_m)?;
    check_pos("steam.stroke_m", p.stroke_m)?;
    check_pos("steam.rod_len_m", p.rod_len_m)?;
    check_pos("steam.polytropic_n", p.polytropic_n)?;
    check_pos("steam.rpm", p.rpm)?;
    if p.p_admission_pa <= p.p_back_pa {
        return Err(SimError::InvalidSpec {
            field: "steam.p_admission_pa",
            detail: "admission pressure must exceed back pressure".to_owned(),
        });
    }
    if !p.rod_dia_m.is_finite() || p.rod_dia_m < 0.0 || p.rod_dia_m >= p.bore_m {
        return Err(SimError::InvalidSpec {
            field: "steam.rod_dia_m",
            detail: "must satisfy 0 <= rod_dia_m < bore_m".to_owned(),
        });
    }
    let crank_r = 0.5 * p.stroke_m;
    if p.rod_len_m <= crank_r {
        return Err(SimError::InvalidSpec {
            field: "steam.rod_len_m",
            detail: "connecting rod length must exceed crank radius".to_owned(),
        });
    }
    if !p.clearance_ratio.is_finite() || p.clearance_ratio < 0.0 {
        return Err(SimError::InvalidSpec {
            field: "steam.clearance_ratio",
            detail: "must be >= 0".to_owned(),
        });
    }
    if !p.cutoff_ratio.is_finite() || p.cutoff_ratio <= 0.0 || p.cutoff_ratio > 1.0 {
        return Err(SimError::InvalidSpec {
            field: "steam.cutoff_ratio",
            detail: "must lie in (0, 1]".to_owned(),
        });
    }
    if !p.diagram_factor.is_finite() || p.diagram_factor <= 0.0 || p.diagram_factor > 1.0 {
        return Err(SimError::InvalidSpec {
            field: "steam.diagram_factor",
            detail: "must lie in (0, 1]".to_owned(),
        });
    }
    if steps < 36 {
        return Err(SimError::InvalidSpec {
            field: "steam.steps",
            detail: "must be >= 36".to_owned(),
        });
    }

    let r_cut = p.cutoff_ratio;
    let c = p.clearance_ratio;
    let v_cut = c + r_cut;
    let v_end = c + 1.0;
    let expansion_work = if (p.polytropic_n - 1.0).abs() < 1e-9 {
        v_cut * (v_end / v_cut).ln()
    } else {
        (v_cut - v_cut.powf(p.polytropic_n) * v_end.powf(1.0 - p.polytropic_n)) / (p.polytropic_n - 1.0)
    };
    let mep_theo_pa = (p.p_admission_pa * (r_cut + expansion_work) - p.p_back_pa).max(0.0);
    let mep_actual_pa = p.diagram_factor * mep_theo_pa;

    let a_bore = 0.25 * PI * p.bore_m * p.bore_m;
    let a_rod = 0.25 * PI * p.rod_dia_m * p.rod_dia_m;
    let a_crank = a_bore - a_rod;
    let v_swept = a_bore * p.stroke_m;
    let rev_s = p.rpm / 60.0;
    let indicated_power_w = if p.double_acting {
        mep_actual_pa * (v_swept + a_crank * p.stroke_m) * rev_s
    } else {
        mep_actual_pa * v_swept * rev_s
    };

    let dth = 2.0 * PI / steps_f64(steps)?;
    let mut pressure_head_pa = Vec::with_capacity(steps);
    let mut pressure_crank_pa = Vec::with_capacity(steps);
    let mut piston_force_n = Vec::with_capacity(steps);
    let mut peak_comp_force_n = 0.0_f64;
    let mut peak_tens_force_n = 0.0_f64;

    for i in 0..steps {
        let th = steps_f64(i)? * dth;
        let p_h = cylinder_pressure(p, th, crank_r);
        let p_c = if p.double_acting {
            cylinder_pressure(p, th + PI, crank_r)
        } else {
            p.p_back_pa
        };
        let f = p_h * a_bore - p_c * a_crank;
        if f > peak_comp_force_n {
            peak_comp_force_n = f;
        }
        if -f > peak_tens_force_n {
            peak_tens_force_n = -f;
        }
        pressure_head_pa.push(p_h);
        pressure_crank_pa.push(p_c);
        piston_force_n.push(f);
    }

    Ok(SteamResult {
        mep_theo_pa,
        mep_actual_pa,
        indicated_power_w,
        peak_piston_force_n: peak_comp_force_n.max(peak_tens_force_n),
        peak_comp_force_n,
        peak_tens_force_n,
        theta_cut_rad: find_cutoff_angle(p, crank_r),
        pressure_head_pa,
        pressure_crank_pa,
        piston_force_n,
    })
}
