use core::f64::consts::PI;

use crate::mcad::dfm::DfmError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndFixity {
    PinnedPinned,
    FixedFree,
    FixedFixed,
    FixedPinned,
}

impl EndFixity {
    #[must_use]
    pub fn k_factor(self) -> f64 {
        match self {
            Self::PinnedPinned => 1.0,
            Self::FixedFree => 2.0,
            Self::FixedFixed => 0.5,
            Self::FixedPinned => 0.7,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BucklingRegime {
    JohnsonParabolic,
    EulerHyperbolic,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnBucklingInput {
    pub length_m: f64,
    pub area_m2: f64,
    pub min_inertia_m4: f64,
    pub elastic_modulus_pa: f64,
    pub yield_strength_pa: f64,
    pub end_fixity: EndFixity,
    pub compressive_load_n: f64,
    pub required_safety_factor: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnBucklingReport {
    pub regime: BucklingRegime,
    pub effective_length_m: f64,
    pub radius_of_gyration_m: f64,
    pub slenderness_ratio: f64,
    pub critical_slenderness_ratio: f64,
    pub critical_stress_pa: f64,
    pub critical_load_n: f64,
    pub applied_stress_pa: f64,
    pub safety_factor: f64,
    pub passed: bool,
}

fn req_pos(name: &'static str, v: f64) -> Result<f64, DfmError> {
    if !v.is_finite() || v <= 0.0 {
        Err(DfmError::InvalidParameter { name, value: v })
    } else {
        Ok(v)
    }
}

fn req_nn(name: &'static str, v: f64) -> Result<f64, DfmError> {
    if !v.is_finite() || v < 0.0 {
        Err(DfmError::InvalidParameter { name, value: v })
    } else {
        Ok(v)
    }
}

fn req_range(
    name: &'static str,
    v: f64,
    lo: f64,
    hi: f64,
    lo_inc: bool,
    hi_inc: bool,
) -> Result<f64, DfmError> {
    let ok_lo = if lo_inc { v >= lo } else { v > lo };
    let ok_hi = if hi_inc { v <= hi } else { v < hi };
    if !v.is_finite() || !ok_lo || !ok_hi {
        Err(DfmError::InvalidParameter { name, value: v })
    } else {
        Ok(v)
    }
}

pub fn check_euler_johnson_buckling(
    input: &ColumnBucklingInput,
) -> Result<ColumnBucklingReport, DfmError> {
    let length = req_pos("length_m", input.length_m)?;
    let area = req_pos("area_m2", input.area_m2)?;
    let inertia = req_pos("min_inertia_m4", input.min_inertia_m4)?;
    let modulus = req_pos("elastic_modulus_pa", input.elastic_modulus_pa)?;
    let s_y = req_pos("yield_strength_pa", input.yield_strength_pa)?;
    let load = req_nn("compressive_load_n", input.compressive_load_n)?;
    let req_sf = req_pos("required_safety_factor", input.required_safety_factor)?;

    let effective_length_m = input.end_fixity.k_factor() * length;
    let radius_of_gyration_m = (inertia / area).sqrt();
    let slenderness_ratio = effective_length_m / radius_of_gyration_m;
    let critical_slenderness_ratio = (2.0 * PI * PI * modulus / s_y).sqrt();

    let (regime, critical_stress_pa) = if slenderness_ratio < critical_slenderness_ratio {
        let ratio = s_y / (2.0 * PI);
        let sigma = s_y - (ratio * ratio * slenderness_ratio * slenderness_ratio) / modulus;
        (BucklingRegime::JohnsonParabolic, sigma)
    } else {
        let sigma = (PI * PI * modulus) / (slenderness_ratio * slenderness_ratio);
        (BucklingRegime::EulerHyperbolic, sigma)
    };

    let critical_load_n = critical_stress_pa * area;
    let safety_factor = if load > 0.0 { critical_load_n / load } else { f64::INFINITY };
    Ok(ColumnBucklingReport {
        regime,
        effective_length_m,
        radius_of_gyration_m,
        slenderness_ratio,
        critical_slenderness_ratio,
        critical_stress_pa,
        critical_load_n,
        applied_stress_pa: load / area,
        safety_factor,
        passed: safety_factor >= req_sf,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InterferenceFitInput {
    pub nominal_diameter_m: f64,
    pub shaft_inner_diameter_m: f64,
    pub hub_outer_diameter_m: f64,
    pub fit_length_m: f64,
    pub radial_interference_m: f64,
    pub shaft_modulus_pa: f64,
    pub shaft_poisson: f64,
    pub hub_modulus_pa: f64,
    pub hub_poisson: f64,
    pub hub_yield_strength_pa: f64,
    pub friction_coeff: f64,
    pub hub_cte_per_k: f64,
    pub assembly_clearance_m: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InterferenceFitReport {
    pub contact_pressure_pa: f64,
    pub hub_hoop_stress_pa: f64,
    pub hub_radial_stress_pa: f64,
    pub hub_von_mises_pa: f64,
    pub shaft_hoop_stress_pa: f64,
    pub torque_capacity_nm: f64,
    pub axial_slip_force_n: f64,
    pub delta_t_shrink_k: f64,
    pub hub_yield_safety_factor: f64,
    pub passed: bool,
}

pub fn check_interference_fit(
    input: &InterferenceFitInput,
) -> Result<InterferenceFitReport, DfmError> {
    let d = req_pos("nominal_diameter_m", input.nominal_diameter_m)?;
    let d_i = req_range("shaft_inner_diameter_m", input.shaft_inner_diameter_m, 0.0, d, true, false)?;
    let d_o = req_range("hub_outer_diameter_m", input.hub_outer_diameter_m, d, f64::MAX, false, true)?;
    let length = req_pos("fit_length_m", input.fit_length_m)?;
    let delta = req_pos("radial_interference_m", input.radial_interference_m)?;
    let e_i = req_pos("shaft_modulus_pa", input.shaft_modulus_pa)?;
    let nu_i = req_range("shaft_poisson", input.shaft_poisson, 0.0, 0.5, true, false)?;
    let e_o = req_pos("hub_modulus_pa", input.hub_modulus_pa)?;
    let nu_o = req_range("hub_poisson", input.hub_poisson, 0.0, 0.5, true, false)?;
    let s_y_hub = req_pos("hub_yield_strength_pa", input.hub_yield_strength_pa)?;
    let mu = req_pos("friction_coeff", input.friction_coeff)?;
    let cte_hub = req_pos("hub_cte_per_k", input.hub_cte_per_k)?;
    let clearance = req_nn("assembly_clearance_m", input.assembly_clearance_m)?;

    let (r, r_i, r_o) = (0.5 * d, 0.5 * d_i, 0.5 * d_o);
    let (r2, ri2, ro2) = (r * r, r_i * r_i, r_o * r_o);
    let hub_denom = ro2 - r2;
    let shaft_denom = r2 - ri2;
    if !r2.is_finite()
        || !ri2.is_finite()
        || !ro2.is_finite()
        || !hub_denom.is_finite()
        || hub_denom <= 0.0
        || !shaft_denom.is_finite()
        || shaft_denom <= 0.0
    {
        return Err(DfmError::InvalidParameter { name: "hub_outer_diameter_m", value: d_o });
    }
    let hub_geom = (ro2 + r2) / hub_denom;
    let shaft_geom = (r2 + ri2) / shaft_denom;
    let contact_pressure_pa = delta / (r * ((hub_geom + nu_o) / e_o + (shaft_geom - nu_i) / e_i));
    let hub_hoop_stress_pa = contact_pressure_pa * hub_geom;
    let hub_radial_stress_pa = -contact_pressure_pa;
    let hub_von_mises_pa = (hub_hoop_stress_pa * hub_hoop_stress_pa
        - hub_hoop_stress_pa * hub_radial_stress_pa
        + hub_radial_stress_pa * hub_radial_stress_pa)
        .sqrt();
    let axial_slip_force_n = PI * mu * contact_pressure_pa * d * length;
    let hub_yield_safety_factor = s_y_hub / hub_von_mises_pa;

    Ok(InterferenceFitReport {
        contact_pressure_pa,
        hub_hoop_stress_pa,
        hub_radial_stress_pa,
        hub_von_mises_pa,
        shaft_hoop_stress_pa: -contact_pressure_pa * shaft_geom,
        torque_capacity_nm: axial_slip_force_n * r,
        axial_slip_force_n,
        delta_t_shrink_k: (delta + clearance) / (r * cte_hub),
        hub_yield_safety_factor,
        passed: hub_yield_safety_factor >= 1.0,
    })
}
