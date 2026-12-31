use std::f64::consts::PI;

use crate::error::SimError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngagementKind {
    Nut,
    TappedHole,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceRoughness {
    Fine,
    Medium,
    Coarse,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoltJointSpec {
    pub name: String,
    pub bolt_d_mm: f64,
    pub pitch_mm: f64,
    pub dw_mm: f64,
    pub dh_mm: f64,
    pub da_mm: f64,
    pub lk_mm: f64,
    pub l_shank_mm: f64,
    pub l_thread_free_mm: f64,
    pub m_eng_mm: f64,
    pub e_bolt_mpa: f64,
    pub e_plate_mpa: f64,
    pub alpha_bolt_per_k: f64,
    pub alpha_plate_per_k: f64,
    pub delta_t_k: f64,
    pub f_a_max_n: f64,
    pub f_a_min_n: f64,
    pub f_q_n: f64,
    pub mu_interface: f64,
    pub mu_bearing: f64,
    pub mu_thread: f64,
    pub alpha_a: f64,
    pub rp02_bolt_mpa: f64,
    pub rm_bolt_mpa: f64,
    pub rm_plate_mpa: f64,
    pub p_max_allow_plate_mpa: f64,
    pub load_intro_n: f64,
    pub engagement: EngagementKind,
    pub roughness: SurfaceRoughness,
    pub n_interfaces: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoltJointReport {
    pub name: String,
    pub d2_mm: f64,
    pub d3_mm: f64,
    pub a_s_mm2: f64,
    pub a_3_mm2: f64,
    pub delta_s_mm_per_n: f64,
    pub delta_p_mm_per_n: f64,
    pub tan_phi: f64,
    pub is_pure_cone: bool,
    pub phi: f64,
    pub phi_n: f64,
    pub delta_f_s_n: f64,
    pub delta_f_p_n: f64,
    pub f_z_um: f64,
    pub preload_loss_embed_n: f64,
    pub preload_shift_thermal_n: f64,
    pub f_k_req_n: f64,
    pub f_m_min_n: f64,
    pub f_m_max_n: f64,
    pub f_m_allow_n: f64,
    pub bearing_pressure_mpa: f64,
    pub sigma_a_mpa: f64,
    pub sigma_asv_mpa: f64,
    pub strip_ratio_rs: f64,
    pub utilization: f64,
    pub passed_preload: bool,
    pub passed_bearing: bool,
    pub passed_fatigue: bool,
    pub passed_stripping: bool,
    pub passed_all: bool,
}

fn check_pos(field: &'static str, v: f64) -> Result<(), SimError> {
    if !v.is_finite() {
        return Err(SimError::NonFinite { field, value: v });
    }
    if v <= 0.0 {
        return Err(SimError::InvalidSpec {
            field,
            detail: format!("must be > 0, got {v}"),
        });
    }
    Ok(())
}

fn check_non_neg(field: &'static str, v: f64) -> Result<(), SimError> {
    if !v.is_finite() {
        return Err(SimError::NonFinite { field, value: v });
    }
    if v < 0.0 {
        return Err(SimError::InvalidSpec {
            field,
            detail: format!("must be >= 0, got {v}"),
        });
    }
    Ok(())
}

#[must_use]
pub fn embedding_loss_um(roughness: SurfaceRoughness, n_interfaces: u32) -> f64 {
    let (thread, bearing, interface) = match roughness {
        SurfaceRoughness::Fine => (3.0, 2.5, 1.5),
        SurfaceRoughness::Medium => (3.0, 3.0, 2.0),
        SurfaceRoughness::Coarse => (3.0, 4.0, 3.0),
    };
    thread + bearing + f64::from(n_interfaces) * interface
}

#[must_use]
pub fn bolt_fatigue_limit_mpa(bolt_d_mm: f64) -> f64 {
    let d_eff = bolt_d_mm.clamp(1.0, 30.0);
    0.85 * (150.0 / d_eff + 45.0)
}

pub fn evaluate_vdi2230_joint(spec: &BoltJointSpec) -> Result<BoltJointReport, SimError> {
    check_pos("bolt.d_mm", spec.bolt_d_mm)?;
    check_pos("bolt.pitch_mm", spec.pitch_mm)?;
    check_pos("bolt.dw_mm", spec.dw_mm)?;
    check_pos("bolt.dh_mm", spec.dh_mm)?;
    check_pos("bolt.da_mm", spec.da_mm)?;
    check_pos("bolt.lk_mm", spec.lk_mm)?;
    check_non_neg("bolt.l_shank_mm", spec.l_shank_mm)?;
    check_non_neg("bolt.l_thread_free_mm", spec.l_thread_free_mm)?;
    check_pos("bolt.m_eng_mm", spec.m_eng_mm)?;
    check_pos("bolt.e_bolt_mpa", spec.e_bolt_mpa)?;
    check_pos("bolt.e_plate_mpa", spec.e_plate_mpa)?;
    check_pos("bolt.mu_interface", spec.mu_interface)?;
    check_pos("bolt.mu_bearing", spec.mu_bearing)?;
    check_pos("bolt.mu_thread", spec.mu_thread)?;
    check_pos("bolt.alpha_a", spec.alpha_a)?;
    check_pos("bolt.rp02_bolt_mpa", spec.rp02_bolt_mpa)?;
    check_pos("bolt.rm_bolt_mpa", spec.rm_bolt_mpa)?;
    check_pos("bolt.rm_plate_mpa", spec.rm_plate_mpa)?;
    check_pos("bolt.p_max_allow_plate_mpa", spec.p_max_allow_plate_mpa)?;
    check_pos("bolt.load_intro_n", spec.load_intro_n)?;
    check_non_neg("bolt.f_q_n", spec.f_q_n)?;
    if !spec.f_a_max_n.is_finite()
        || !spec.f_a_min_n.is_finite()
        || !spec.delta_t_k.is_finite()
        || !spec.alpha_bolt_per_k.is_finite()
        || !spec.alpha_plate_per_k.is_finite()
    {
        return Err(SimError::InvalidSpec {
            field: "bolt.loads_or_thermal",
            detail: "loads and thermal fields must be finite".to_owned(),
        });
    }
    if spec.dw_mm <= spec.dh_mm {
        return Err(SimError::InvalidSpec {
            field: "bolt.dw_mm",
            detail: "bearing head diameter dw must exceed hole diameter dh".to_owned(),
        });
    }
    if spec.da_mm <= spec.dw_mm {
        return Err(SimError::InvalidSpec {
            field: "bolt.da_mm",
            detail: "outer clamping diameter da must exceed dw".to_owned(),
        });
    }
    if spec.f_a_max_n < spec.f_a_min_n {
        return Err(SimError::InvalidSpec {
            field: "bolt.f_a_max_n",
            detail: "f_a_max must be >= f_a_min".to_owned(),
        });
    }
    if spec.load_intro_n > 1.0 {
        return Err(SimError::InvalidSpec {
            field: "bolt.load_intro_n",
            detail: "load introduction factor n must be in (0, 1]".to_owned(),
        });
    }

    let d = spec.bolt_d_mm;
    let p = spec.pitch_mm;
    let d2 = d - 0.649_519_05 * p;
    let d3 = d - 1.226_869 * p;
    let d1 = d - 1.082_532 * p;
    if d3 <= 0.0 || d1 <= 0.0 {
        return Err(SimError::InvalidSpec {
            field: "bolt.pitch_mm",
            detail: "thread pitch too large for nominal diameter".to_owned(),
        });
    }
    let a_n = 0.25 * PI * d * d;
    let a_3 = 0.25 * PI * d3 * d3;
    let d_s = 0.5 * (d2 + d3);
    let a_s = 0.25 * PI * d_s * d_s;

    let w = match spec.engagement {
        EngagementKind::Nut => 1.0,
        EngagementKind::TappedHole => 2.0,
    };

    let delta_sk = 0.5 * d / (spec.e_bolt_mpa * a_n);
    let delta_shank = spec.l_shank_mm / (spec.e_bolt_mpa * a_n);
    let delta_thread_free = spec.l_thread_free_mm / (spec.e_bolt_mpa * a_3);
    let delta_g = 0.5 * d / (spec.e_bolt_mpa * a_3);
    let delta_m = match spec.engagement {
        EngagementKind::Nut => 0.4 * d / (spec.e_bolt_mpa * a_n),
        EngagementKind::TappedHole => 0.33 * d / (spec.e_plate_mpa * a_n),
    };
    let delta_s = delta_sk + delta_shank + delta_thread_free + delta_g + delta_m;

    let dw = spec.dw_mm;
    let dh = spec.dh_mm;
    let da = spec.da_mm;
    let lk = spec.lk_mm;
    let tan_phi_raw = 0.362 + 0.032 * (lk / (2.0 * dw)).ln() + 0.153 * (da / dw).ln();
    let tan_phi = tan_phi_raw.max(0.05);
    let da_limit = dw + w * lk * tan_phi;
    let is_pure_cone = da >= da_limit;

    let delta_p = if is_pure_cone {
        let num = (dw + dh) * (da_limit - dh);
        let den = (dw - dh) * (da_limit + dh);
        (2.0 / (w * spec.e_plate_mpa * PI * dh * tan_phi)) * (num / den).ln()
    } else {
        let num = (dw + dh) * (da - dh);
        let den = (dw - dh) * (da + dh);
        let cone_term = (2.0 / (w * PI * dh * tan_phi)) * (num / den).ln();
        let l_sleeve = lk - (da - dw) / (w * tan_phi);
        let sleeve_term = (4.0 / (PI * (da * da - dh * dh))) * l_sleeve;
        (cone_term + sleeve_term) / spec.e_plate_mpa
    };

    let phi = delta_p / (delta_s + delta_p);
    let phi_n = spec.load_intro_n * phi;
    let delta_f_s = phi_n * spec.f_a_max_n;
    let delta_f_p = (1.0 - phi_n) * spec.f_a_max_n;

    let f_z_um = embedding_loss_um(spec.roughness, spec.n_interfaces);
    let f_z_mm = f_z_um * 1e-3;
    let preload_loss_embed_n = f_z_mm / (delta_s + delta_p);
    let preload_shift_thermal_n =
        lk * (spec.alpha_plate_per_k - spec.alpha_bolt_per_k) * spec.delta_t_k / (delta_s + delta_p);

    let f_k_slip = spec.f_q_n / spec.mu_interface;
    let f_k_req = f_k_slip.max(0.0);
    let f_m_min = (f_k_req + delta_f_p + preload_loss_embed_n + preload_shift_thermal_n).max(0.0);
    let f_m_max = spec.alpha_a * f_m_min;

    let mu_g_factor = 1.155 * spec.mu_thread * (d2 / d_s) + (p / (PI * d_s));
    let denom_yield = (1.0 + 3.0 * (2.0 * mu_g_factor).powi(2)).sqrt();
    let f_m_allow_vdi = 0.9 * spec.rp02_bolt_mpa * a_s / denom_yield;

    let a_bearing = 0.25 * PI * (dw * dw - dh * dh);
    let bearing_pressure_mpa = f_m_max / a_bearing;

    let sigma_a_mpa = phi_n * (spec.f_a_max_n - spec.f_a_min_n) / (2.0 * a_s);
    let sigma_asv_mpa = bolt_fatigue_limit_mpa(d);

    let inv_sqrt3 = 1.0 / 3.0_f64.sqrt();
    let a_ss = (PI * d1 * spec.m_eng_mm / p) * (0.5 * p + (d2 - d1) * inv_sqrt3);
    let a_sm = (PI * d * spec.m_eng_mm / p) * (0.5 * p + (d - d2) * inv_sqrt3);
    let tau_bs = 0.65 * spec.rm_bolt_mpa;
    let tau_bm = 0.65 * spec.rm_plate_mpa;
    let strip_ratio_rs = (a_sm * tau_bm) / (a_ss * tau_bs);

    let utilization = (f_m_max / f_m_allow_vdi).max(bearing_pressure_mpa / spec.p_max_allow_plate_mpa);
    let passed_preload = f_m_max <= f_m_allow_vdi;
    let passed_bearing = bearing_pressure_mpa <= spec.p_max_allow_plate_mpa;
    let passed_fatigue = sigma_a_mpa <= sigma_asv_mpa;
    let passed_stripping = strip_ratio_rs >= 1.0;

    Ok(BoltJointReport {
        name: spec.name.clone(),
        d2_mm: d2,
        d3_mm: d3,
        a_s_mm2: a_s,
        a_3_mm2: a_3,
        delta_s_mm_per_n: delta_s,
        delta_p_mm_per_n: delta_p,
        tan_phi,
        is_pure_cone,
        phi,
        phi_n,
        delta_f_s_n: delta_f_s,
        delta_f_p_n: delta_f_p,
        f_z_um,
        preload_loss_embed_n,
        preload_shift_thermal_n,
        f_k_req_n: f_k_req,
        f_m_min_n: f_m_min,
        f_m_max_n: f_m_max,
        f_m_allow_n: f_m_allow_vdi,
        bearing_pressure_mpa,
        sigma_a_mpa,
        sigma_asv_mpa,
        strip_ratio_rs,
        utilization,
        passed_preload,
        passed_bearing,
        passed_fatigue,
        passed_stripping,
        passed_all: passed_preload && passed_bearing && passed_fatigue && passed_stripping,
    })
}
