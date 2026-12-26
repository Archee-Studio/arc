use serde::{Deserialize, Serialize};

use crate::vector::Box3;

const EPS: f64 = 1e-9;
const MM3_TO_LITERS: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SumpSpec {
    pub min_oil_liters: f64,
    pub min_immersion_ratio: f64,
    pub max_immersion_ratio: f64,
    pub drain_tol_mm: f64,
}

impl Default for SumpSpec {
    fn default() -> Self {
        Self {
            min_oil_liters: 0.0,
            min_immersion_ratio: 0.7,
            max_immersion_ratio: 2.0,
            drain_tol_mm: 0.5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SumpIssue {
    NonFiniteInput,
    InvalidCavity,
    InvalidToothHeight,
    InvalidSpec,
    OilOutsideCavity,
    InsufficientOilVolume,
    GearUnderImmersed,
    GearOverImmersed,
    DrainNotAtLowestZ,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SumpReport {
    pub passed: bool,
    pub oil_volume_liters: f64,
    pub min_oil_liters: f64,
    pub cavity_volume_liters: f64,
    pub immersion_mm: f64,
    pub immersion_ratio: f64,
    pub drain_offset_mm: f64,
    pub cavity_min_z: f64,
    pub issues: Vec<SumpIssue>,
}

fn push_unique(issues: &mut Vec<SumpIssue>, issue: SumpIssue) {
    if !issues.contains(&issue) {
        issues.push(issue);
    }
}

fn spec_valid(spec: SumpSpec) -> bool {
    spec.min_oil_liters.is_finite()
        && spec.min_immersion_ratio.is_finite()
        && spec.max_immersion_ratio.is_finite()
        && spec.drain_tol_mm.is_finite()
        && spec.min_oil_liters >= 0.0
        && spec.min_immersion_ratio >= 0.0
        && spec.max_immersion_ratio >= spec.min_immersion_ratio
        && spec.drain_tol_mm >= 0.0
}

#[must_use]
pub fn prove_sump_with_spec(
    cavity_box: Box3,
    oil_z: f64,
    wheel_bottom_z: f64,
    tooth_height_mm: f64,
    drain_z: f64,
    spec: SumpSpec,
) -> SumpReport {
    let mut issues = Vec::new();
    let cavity_min_z = cavity_box.low.z;
    let inputs_finite = cavity_box.low.x.is_finite()
        && cavity_box.low.y.is_finite()
        && cavity_box.low.z.is_finite()
        && cavity_box.high.x.is_finite()
        && cavity_box.high.y.is_finite()
        && cavity_box.high.z.is_finite()
        && oil_z.is_finite()
        && wheel_bottom_z.is_finite()
        && tooth_height_mm.is_finite()
        && drain_z.is_finite();
    if !inputs_finite {
        push_unique(&mut issues, SumpIssue::NonFiniteInput);
        return SumpReport {
            passed: false,
            oil_volume_liters: 0.0,
            min_oil_liters: spec.min_oil_liters,
            cavity_volume_liters: 0.0,
            immersion_mm: 0.0,
            immersion_ratio: 0.0,
            drain_offset_mm: 0.0,
            cavity_min_z,
            issues,
        };
    }

    if !spec_valid(spec) {
        push_unique(&mut issues, SumpIssue::InvalidSpec);
    }

    let size = cavity_box.size();
    let cavity_ok = size.x > EPS && size.y > EPS && size.z > EPS;
    if !cavity_ok {
        push_unique(&mut issues, SumpIssue::InvalidCavity);
    }

    let tooth_ok = tooth_height_mm > EPS;
    if !tooth_ok {
        push_unique(&mut issues, SumpIssue::InvalidToothHeight);
    }

    let cavity_volume_liters = if cavity_ok {
        size.x * size.y * size.z * MM3_TO_LITERS
    } else {
        0.0
    };

    if oil_z <= cavity_box.low.z + EPS || oil_z > cavity_box.high.z + EPS {
        push_unique(&mut issues, SumpIssue::OilOutsideCavity);
    }

    let oil_depth_mm = (oil_z - cavity_box.low.z).clamp(0.0, size.z.max(0.0));
    let oil_volume_liters = if cavity_ok {
        size.x * size.y * oil_depth_mm * MM3_TO_LITERS
    } else {
        0.0
    };

    if oil_volume_liters <= EPS || oil_volume_liters + EPS < spec.min_oil_liters {
        push_unique(&mut issues, SumpIssue::InsufficientOilVolume);
    }

    let immersion_mm = oil_z - wheel_bottom_z;
    let immersion_ratio = if tooth_ok {
        immersion_mm / tooth_height_mm
    } else {
        0.0
    };
    if tooth_ok {
        let min_imm_mm = spec.min_immersion_ratio * tooth_height_mm;
        let max_imm_mm = spec.max_immersion_ratio * tooth_height_mm;
        if immersion_mm < min_imm_mm - EPS {
            push_unique(&mut issues, SumpIssue::GearUnderImmersed);
        }
        if immersion_mm > max_imm_mm + EPS {
            push_unique(&mut issues, SumpIssue::GearOverImmersed);
        }
    }

    let drain_offset_mm = drain_z - cavity_min_z;
    if drain_offset_mm.abs() > spec.drain_tol_mm {
        push_unique(&mut issues, SumpIssue::DrainNotAtLowestZ);
    }

    SumpReport {
        passed: issues.is_empty(),
        oil_volume_liters,
        min_oil_liters: spec.min_oil_liters,
        cavity_volume_liters,
        immersion_mm,
        immersion_ratio,
        drain_offset_mm,
        cavity_min_z,
        issues,
    }
}

#[must_use]
pub fn prove_sump(
    cavity_box: Box3,
    oil_z: f64,
    wheel_bottom_z: f64,
    tooth_height_mm: f64,
    drain_z: f64,
) -> SumpReport {
    prove_sump_with_spec(
        cavity_box,
        oil_z,
        wheel_bottom_z,
        tooth_height_mm,
        drain_z,
        SumpSpec::default(),
    )
}
