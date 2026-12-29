use core::f64::consts::PI;

use crate::mcad::dfm::DfmError;

pub const STEEL_CTE_PER_K: f64 = 11.5e-6;
pub const CAST_IRON_CTE_PER_K: f64 = 10.5e-6;
pub const ALUMINUM_CTE_PER_K: f64 = 23.0e-6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParentMaterial { Steel, CastIron, Aluminum, Brass, Plastic }

impl ParentMaterial {
    #[must_use]
    pub fn min_engagement_ratio(self) -> f64 {
        match self { Self::Steel => 1.0, Self::CastIron => 1.5, Self::Aluminum => 2.0, Self::Brass => 1.25, Self::Plastic => 2.5 }
    }

    #[must_use]
    pub fn typical_shear_strength_pa(self) -> f64 {
        match self { Self::Steel => 310.0e6, Self::CastIron => 150.0e6, Self::Aluminum => 165.0e6, Self::Brass => 210.0e6, Self::Plastic => 35.0e6 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThreadEngagementInput {
    pub nominal_diameter_m: f64,
    pub pitch_m: f64,
    pub engagement_length_m: f64,
    pub bolt_proof_strength_pa: f64,
    pub parent_material: ParentMaterial,
    pub parent_shear_strength_pa: f64,
    pub axial_load_n: f64,
    pub required_safety_factor: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThreadEngagementReport {
    pub tensile_stress_area_m2: f64,
    pub internal_shear_area_m2: f64,
    pub bolt_proof_load_n: f64,
    pub thread_strip_load_n: f64,
    pub engagement_ratio: f64,
    pub min_engagement_ratio: f64,
    pub min_engagement_length_m: f64,
    pub strip_to_bolt_ratio: f64,
    pub shear_safety_factor: f64,
    pub engagement_sufficient: bool,
    pub passed: bool,
    pub warnings: Vec<String>,
}

fn inv(name: &'static str, value: f64) -> DfmError {
    DfmError::InvalidParameter { name, value }
}

fn req_pos(name: &'static str, v: f64) -> Result<f64, DfmError> {
    if !v.is_finite() || v <= 0.0 { Err(inv(name, v)) } else { Ok(v) }
}

fn req_nn(name: &'static str, v: f64) -> Result<f64, DfmError> {
    if !v.is_finite() || v < 0.0 { Err(inv(name, v)) } else { Ok(v) }
}

fn req_fin(name: &'static str, v: f64) -> Result<f64, DfmError> {
    if !v.is_finite() { Err(inv(name, v)) } else { Ok(v) }
}

fn req_range(name: &'static str, v: f64, lo: f64, hi: f64, lo_inc: bool, hi_inc: bool) -> Result<f64, DfmError> {
    let ok_lo = if lo_inc { v >= lo } else { v > lo };
    let ok_hi = if hi_inc { v <= hi } else { v < hi };
    if !v.is_finite() || !ok_lo || !ok_hi { Err(inv(name, v)) } else { Ok(v) }
}

pub fn check_thread_engagement(input: &ThreadEngagementInput) -> Result<ThreadEngagementReport, DfmError> {
    let d = req_pos("nominal_diameter_m", input.nominal_diameter_m)?;
    let p = req_pos("pitch_m", input.pitch_m)?;
    let l_e = req_pos("engagement_length_m", input.engagement_length_m)?;
    let s_p = req_pos("bolt_proof_strength_pa", input.bolt_proof_strength_pa)?;
    let tau_p = req_pos("parent_shear_strength_pa", input.parent_shear_strength_pa)?;
    let load = req_nn("axial_load_n", input.axial_load_n)?;
    let req_sf = req_pos("required_safety_factor", input.required_safety_factor)?;

    let d_eff = d - 0.938_194 * p;
    if d_eff <= 0.0 { return Err(inv("pitch_m", p)); }
    let d_pitch = d - 0.649_519_052_8 * p;
    let tensile_stress_area_m2 = 0.25 * PI * d_eff * d_eff;
    let internal_shear_area_m2 = PI * d * (l_e / p) * (0.5 * p + (d - d_pitch) / 3.0_f64.sqrt());
    let bolt_proof_load_n = tensile_stress_area_m2 * s_p;
    let thread_strip_load_n = internal_shear_area_m2 * tau_p;
    let engagement_ratio = l_e / d;
    let min_engagement_ratio = input.parent_material.min_engagement_ratio();
    let min_engagement_length_m = min_engagement_ratio * d;
    let strip_to_bolt_ratio = thread_strip_load_n / bolt_proof_load_n;
    let shear_safety_factor = thread_strip_load_n / if load > 0.0 { load } else { bolt_proof_load_n };
    let engagement_sufficient = l_e >= min_engagement_length_m;

    let mut warnings = Vec::new();
    if !engagement_sufficient {
        warnings.push(format!("insufficient thread engagement: {engagement_ratio:.2}d < {min_engagement_ratio:.2}d for {:?}", input.parent_material));
    }
    if strip_to_bolt_ratio < 1.0 {
        warnings.push(format!("parent threads strip before bolt proof load (ratio {strip_to_bolt_ratio:.2} < 1.00)"));
    }
    if shear_safety_factor < req_sf {
        warnings.push(format!("thread shear safety factor {shear_safety_factor:.2} < required {req_sf:.2}"));
    }

    Ok(ThreadEngagementReport {
        tensile_stress_area_m2, internal_shear_area_m2, bolt_proof_load_n, thread_strip_load_n,
        engagement_ratio, min_engagement_ratio, min_engagement_length_m, strip_to_bolt_ratio,
        shear_safety_factor, engagement_sufficient,
        passed: engagement_sufficient && shear_safety_factor >= req_sf,
        warnings,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HousingMaterial { Steel, CastIron, Aluminum }

impl HousingMaterial {
    #[must_use]
    pub fn cte_per_k(self) -> f64 {
        match self { Self::Steel => STEEL_CTE_PER_K, Self::CastIron => CAST_IRON_CTE_PER_K, Self::Aluminum => ALUMINUM_CTE_PER_K }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BearingThermalInput {
    pub shaft_span_m: f64,
    pub shaft_cte_per_k: f64,
    pub housing_cte_per_k: f64,
    pub delta_t_k: f64,
    pub delta_t_shaft_k: f64,
    pub float_clearance_m: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BearingThermalReport {
    pub shaft_expansion_m: f64,
    pub housing_expansion_m: f64,
    pub differential_expansion_m: f64,
    pub required_clearance_m: f64,
    pub clearance_margin_m: f64,
    pub thermal_lockup: bool,
    pub passed: bool,
    pub warnings: Vec<String>,
}

pub fn check_bearing_thermal_expansion(input: &BearingThermalInput) -> Result<BearingThermalReport, DfmError> {
    let span = req_pos("shaft_span_m", input.shaft_span_m)?;
    let a_shaft = req_pos("shaft_cte_per_k", input.shaft_cte_per_k)?;
    let a_housing = req_pos("housing_cte_per_k", input.housing_cte_per_k)?;
    let dt_h = req_fin("delta_t_k", input.delta_t_k)?;
    let dt_s = req_fin("delta_t_shaft_k", input.delta_t_shaft_k)?;
    let float_c = req_nn("float_clearance_m", input.float_clearance_m)?;

    let shaft_expansion_m = span * a_shaft * (dt_h + dt_s);
    let housing_expansion_m = span * a_housing * dt_h;
    let differential_expansion_m = shaft_expansion_m - housing_expansion_m;
    if !shaft_expansion_m.is_finite()
        || !housing_expansion_m.is_finite()
        || !differential_expansion_m.is_finite()
    {
        return Err(inv("delta_t_k", dt_h));
    }
    let required_clearance_m = differential_expansion_m.abs();
    let clearance_margin_m = float_c - required_clearance_m;
    let thermal_lockup = float_c < required_clearance_m;

    let warnings = if thermal_lockup {
        vec![format!("dual-fixed bearing thermal lockup: float clearance {:.4} mm < |delta_l| {:.4} mm", float_c * 1.0e3, required_clearance_m * 1.0e3)]
    } else {
        Vec::new()
    };

    Ok(BearingThermalReport {
        shaft_expansion_m, housing_expansion_m, differential_expansion_m,
        required_clearance_m, clearance_margin_m, thermal_lockup, passed: !thermal_lockup, warnings,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarinFactors {
    pub ka_surface: f64,
    pub kb_size: f64,
    pub kc_load: f64,
    pub kd_temp: f64,
    pub ke_reliability: f64,
}

impl MarinFactors {
    #[must_use]
    pub fn product(&self) -> f64 {
        self.ka_surface * self.kb_size * self.kc_load * self.kd_temp * self.ke_reliability
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShaftFatigueInput {
    pub diameter_m: f64,
    pub ultimate_strength_pa: f64,
    pub yield_strength_pa: f64,
    pub endurance_limit_base_pa: Option<f64>,
    pub marin: MarinFactors,
    pub kt_bending: f64,
    pub kt_torsion: f64,
    pub q_bending: f64,
    pub q_torsion: f64,
    pub moment_alt_nm: f64,
    pub moment_mean_nm: f64,
    pub torque_alt_nm: f64,
    pub torque_mean_nm: f64,
    pub required_safety_factor: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShaftFatigueReport {
    pub endurance_limit_pa: f64,
    pub kf_bending: f64,
    pub kf_torsion: f64,
    pub sigma_alt_eq_pa: f64,
    pub sigma_mean_eq_pa: f64,
    pub goodman_safety_factor: f64,
    pub asme_elliptic_safety_factor: f64,
    pub yield_safety_factor: f64,
    pub passed: bool,
}

pub fn check_shaft_fatigue_goodman(input: &ShaftFatigueInput) -> Result<ShaftFatigueReport, DfmError> {
    let d = req_pos("diameter_m", input.diameter_m)?;
    let s_ut = req_pos("ultimate_strength_pa", input.ultimate_strength_pa)?;
    let s_y = req_pos("yield_strength_pa", input.yield_strength_pa)?;
    let m = input.marin;
    for (n, v) in [("ka_surface", m.ka_surface), ("kb_size", m.kb_size), ("kc_load", m.kc_load), ("kd_temp", m.kd_temp), ("ke_reliability", m.ke_reliability)] {
        req_range(n, v, 0.0, 1.0, false, true)?;
    }
    let kt_b = req_range("kt_bending", input.kt_bending, 1.0, f64::MAX, true, true)?;
    let kt_t = req_range("kt_torsion", input.kt_torsion, 1.0, f64::MAX, true, true)?;
    let q_b = req_range("q_bending", input.q_bending, 0.0, 1.0, true, true)?;
    let q_t = req_range("q_torsion", input.q_torsion, 0.0, 1.0, true, true)?;
    let m_a = req_nn("moment_alt_nm", input.moment_alt_nm)?;
    let m_m = req_nn("moment_mean_nm", input.moment_mean_nm)?;
    let t_a = req_nn("torque_alt_nm", input.torque_alt_nm)?;
    let t_m = req_nn("torque_mean_nm", input.torque_mean_nm)?;
    let req_sf = req_pos("required_safety_factor", input.required_safety_factor)?;

    let se_prime = match input.endurance_limit_base_pa {
        Some(v) => req_pos("endurance_limit_base_pa", v)?,
        None => (0.5 * s_ut).min(700.0e6),
    };
    let endurance_limit_pa = m.product() * se_prime;
    if !endurance_limit_pa.is_finite() || endurance_limit_pa <= 0.0 {
        return Err(inv("marin", m.product()));
    }
    let kf_bending = 1.0 + q_b * (kt_b - 1.0);
    let kf_torsion = 1.0 + q_t * (kt_t - 1.0);
    let scale = 16.0 / (PI * d * d * d);
    let s3 = 3.0_f64.sqrt();
    let sigma_alt_eq_pa = scale * (2.0 * kf_bending * m_a).hypot(s3 * kf_torsion * t_a);
    let sigma_mean_eq_pa = scale * (2.0 * kf_bending * m_m).hypot(s3 * kf_torsion * t_m);
    let goodman_inv = sigma_alt_eq_pa / endurance_limit_pa + sigma_mean_eq_pa / s_ut;
    let asme_inv = (sigma_alt_eq_pa / endurance_limit_pa).hypot(sigma_mean_eq_pa / s_y);
    let peak_vm = sigma_alt_eq_pa + sigma_mean_eq_pa;

    let goodman_safety_factor = if goodman_inv > 0.0 { 1.0 / goodman_inv } else { f64::INFINITY };
    let asme_elliptic_safety_factor = if asme_inv > 0.0 { 1.0 / asme_inv } else { f64::INFINITY };
    let yield_safety_factor = if peak_vm > 0.0 { s_y / peak_vm } else { f64::INFINITY };

    Ok(ShaftFatigueReport {
        endurance_limit_pa, kf_bending, kf_torsion, sigma_alt_eq_pa, sigma_mean_eq_pa,
        goodman_safety_factor, asme_elliptic_safety_factor, yield_safety_factor,
        passed: goodman_safety_factor >= req_sf && yield_safety_factor >= 1.0,
    })
}

pub use crate::mcad::dfm::structural::{
    BucklingRegime, ColumnBucklingInput, ColumnBucklingReport, EndFixity, InterferenceFitInput,
    InterferenceFitReport, check_euler_johnson_buckling, check_interference_fit,
};
