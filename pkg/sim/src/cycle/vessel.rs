use arc_std::norms::materials::lookup_material;

use crate::calculix::von_mises_stress;
use crate::error::SimError;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LameStress {
    pub sigma_hoop_inner_mpa: f64,
    pub sigma_hoop_outer_mpa: f64,
    pub sigma_radial_inner_mpa: f64,
    pub sigma_axial_mpa: f64,
    pub barlow_hoop_mpa: f64,
    pub von_mises_inner_mpa: f64,
    pub is_thin_wall: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VesselAssessment {
    pub stress: LameStress,
    pub allowable_mpa: f64,
    pub safety_factor: f64,
    pub larson_miller_param: f64,
    pub passed: bool,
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

pub fn lame_cylinder(
    p_internal_mpa: f64,
    r_inner_mm: f64,
    r_outer_mm: f64,
    closed_ends: bool,
) -> Result<LameStress, SimError> {
    if !p_internal_mpa.is_finite() || p_internal_mpa < 0.0 {
        return Err(SimError::InvalidSpec {
            field: "vessel.p_internal_mpa",
            detail: "must be finite and >= 0".to_owned(),
        });
    }
    check_pos("vessel.r_inner_mm", r_inner_mm)?;
    check_pos("vessel.r_outer_mm", r_outer_mm)?;
    if r_outer_mm <= r_inner_mm {
        return Err(SimError::InvalidSpec {
            field: "vessel.r_outer_mm",
            detail: "outer radius must exceed inner radius".to_owned(),
        });
    }
    let ri2 = r_inner_mm * r_inner_mm;
    let ro2 = r_outer_mm * r_outer_mm;
    let denom = ro2 - ri2;
    let sigma_hoop_inner_mpa = p_internal_mpa * (ro2 + ri2) / denom;
    let sigma_hoop_outer_mpa = p_internal_mpa * (2.0 * ri2) / denom;
    let sigma_radial_inner_mpa = -p_internal_mpa;
    let sigma_axial_mpa = if closed_ends {
        p_internal_mpa * ri2 / denom
    } else {
        0.0
    };
    let t = r_outer_mm - r_inner_mm;
    let barlow_hoop_mpa = p_internal_mpa * (2.0 * r_outer_mm) / (2.0 * t);
    let von_mises_inner_mpa = von_mises_stress(
        sigma_hoop_inner_mpa,
        sigma_radial_inner_mpa,
        sigma_axial_mpa,
        0.0,
        0.0,
        0.0,
    );
    let is_thin_wall = (t / r_inner_mm) < 0.1;
    Ok(LameStress {
        sigma_hoop_inner_mpa,
        sigma_hoop_outer_mpa,
        sigma_radial_inner_mpa,
        sigma_axial_mpa,
        barlow_hoop_mpa,
        von_mises_inner_mpa,
        is_thin_wall,
    })
}

pub fn larson_miller_param(
    temp_c: f64,
    rupture_hours: f64,
    c_const: f64,
) -> Result<f64, SimError> {
    if !temp_c.is_finite() {
        return Err(SimError::NonFinite { field: "vessel.temp_c", value: temp_c });
    }
    let temp_k = temp_c + 273.15;
    if temp_k <= 0.0 {
        return Err(SimError::InvalidSpec {
            field: "vessel.temp_c",
            detail: "temperature must be above absolute zero".to_owned(),
        });
    }
    check_pos("vessel.rupture_hours", rupture_hours)?;
    check_pos("vessel.c_const", c_const)?;
    Ok(temp_k * (c_const + rupture_hours.log10()))
}

pub fn assess_vessel_at_temp(
    p_internal_mpa: f64,
    r_inner_mm: f64,
    r_outer_mm: f64,
    temp_c: f64,
    rupture_hours: f64,
    material_name: &str,
) -> Result<VesselAssessment, SimError> {
    let mat = lookup_material(material_name).ok_or_else(|| SimError::InvalidSpec {
        field: "vessel.material_name",
        detail: format!("unknown material '{material_name}'"),
    })?;
    let stress = lame_cylinder(p_internal_mpa, r_inner_mm, r_outer_mm, true)?;
    let allowable_mpa = mat.allowable_stress_mpa(temp_c);
    let safety_factor = if stress.sigma_hoop_inner_mpa > 0.0 {
        allowable_mpa / stress.sigma_hoop_inner_mpa
    } else {
        f64::INFINITY
    };
    let lmp = larson_miller_param(temp_c, rupture_hours, 20.0)?;
    let passed = stress.sigma_hoop_inner_mpa <= allowable_mpa;
    Ok(VesselAssessment { stress, allowable_mpa, safety_factor, larson_miller_param: lmp, passed })
}
