use serde::{Deserialize, Serialize};

use crate::vector::V3;

pub const DEFAULT_MAX_TILT_DEG: f64 = 5.0;
pub const HEAVY_ASSEMBLY_KG: f64 = 25.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InertiaTensor {
    pub ixx: f64,
    pub iyy: f64,
    pub izz: f64,
    pub ixy: f64,
    pub ixz: f64,
    pub iyz: f64,
}

impl InertiaTensor {
    #[must_use]
    pub fn box_about_cg(mass_kg: f64, size: V3) -> Self {
        let factor = mass_kg / 12.0;
        let dx2 = size.x * size.x;
        let dy2 = size.y * size.y;
        let dz2 = size.z * size.z;
        Self {
            ixx: factor * (dy2 + dz2),
            iyy: factor * (dx2 + dz2),
            izz: factor * (dx2 + dy2),
            ixy: 0.0,
            ixz: 0.0,
            iyz: 0.0,
        }
    }

    fn is_finite(self) -> bool {
        self.ixx.is_finite()
            && self.iyy.is_finite()
            && self.izz.is_finite()
            && self.ixy.is_finite()
            && self.ixz.is_finite()
            && self.iyz.is_finite()
    }

    fn has_non_negative_diag(self) -> bool {
        self.ixx >= 0.0 && self.iyy >= 0.0 && self.izz >= 0.0
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MassPart {
    pub name: String,
    pub mass_kg: f64,
    pub cg: V3,
    pub local_inertia: InertiaTensor,
}

impl MassPart {
    #[must_use]
    pub fn point(name: impl Into<String>, mass_kg: f64, cg: V3) -> Self {
        Self {
            name: name.into(),
            mass_kg,
            cg,
            local_inertia: InertiaTensor::default(),
        }
    }

    #[must_use]
    pub fn box_part(name: impl Into<String>, mass_kg: f64, cg: V3, size: V3) -> Self {
        Self {
            name: name.into(),
            mass_kg,
            cg,
            local_inertia: InertiaTensor::box_about_cg(mass_kg, size),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiftingIssue {
    EmptyAssembly,
    NonFiniteInput,
    NonPositiveMass,
    InvalidTiltLimit,
    NegativeLocalInertia,
    LugNotAboveCg,
    TiltExceeded,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LiftingReport {
    pub passed: bool,
    pub requires_lifting_lug: bool,
    pub total_mass_kg: f64,
    pub cg: V3,
    pub inertia: InertiaTensor,
    pub lug_pos: V3,
    pub tilt_deg: f64,
    pub max_tilt_deg: f64,
    pub lever_arm: f64,
    pub issues: Vec<LiftingIssue>,
}

fn push_unique(issues: &mut Vec<LiftingIssue>, issue: LiftingIssue) {
    if !issues.contains(&issue) {
        issues.push(issue);
    }
}

fn vec_finite(v: V3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn fail_report(lug_pos: V3, max_tilt_deg: f64, issues: Vec<LiftingIssue>) -> LiftingReport {
    LiftingReport {
        passed: false,
        requires_lifting_lug: false,
        total_mass_kg: 0.0,
        cg: V3::default(),
        inertia: InertiaTensor::default(),
        lug_pos,
        tilt_deg: 0.0,
        max_tilt_deg,
        lever_arm: 0.0,
        issues,
    }
}

#[must_use]
pub fn prove_lifting(parts: &[MassPart], lug_pos: V3, max_tilt_deg: f64) -> LiftingReport {
    let mut issues = Vec::new();
    if parts.is_empty() {
        push_unique(&mut issues, LiftingIssue::EmptyAssembly);
        return fail_report(lug_pos, max_tilt_deg, issues);
    }
    if !vec_finite(lug_pos) || !max_tilt_deg.is_finite() {
        push_unique(&mut issues, LiftingIssue::NonFiniteInput);
        return fail_report(lug_pos, max_tilt_deg, issues);
    }
    if max_tilt_deg <= 0.0 || max_tilt_deg >= 90.0 {
        push_unique(&mut issues, LiftingIssue::InvalidTiltLimit);
    }

    let mut total_mass_kg = 0.0;
    let mut moment = V3::default();
    for part in parts {
        if !part.mass_kg.is_finite() || !vec_finite(part.cg) || !part.local_inertia.is_finite() {
            push_unique(&mut issues, LiftingIssue::NonFiniteInput);
            return fail_report(lug_pos, max_tilt_deg, issues);
        }
        if part.mass_kg <= 0.0 {
            push_unique(&mut issues, LiftingIssue::NonPositiveMass);
        }
        if !part.local_inertia.has_non_negative_diag() {
            push_unique(&mut issues, LiftingIssue::NegativeLocalInertia);
        }
        total_mass_kg += part.mass_kg;
        moment = moment + part.cg * part.mass_kg;
    }

    if total_mass_kg <= 0.0 || !total_mass_kg.is_finite() || !vec_finite(moment) {
        push_unique(&mut issues, LiftingIssue::NonPositiveMass);
        return fail_report(lug_pos, max_tilt_deg, issues);
    }

    let cg = moment * (1.0 / total_mass_kg);
    let mut inertia = InertiaTensor::default();
    for part in parts {
        let r = part.cg - cg;
        let m = part.mass_kg;
        inertia.ixx +=
            r.y.mul_add(r.y, r.z * r.z)
                .mul_add(m, part.local_inertia.ixx);
        inertia.iyy +=
            r.x.mul_add(r.x, r.z * r.z)
                .mul_add(m, part.local_inertia.iyy);
        inertia.izz +=
            r.x.mul_add(r.x, r.y * r.y)
                .mul_add(m, part.local_inertia.izz);
        inertia.ixy += (-(m * r.x)).mul_add(r.y, part.local_inertia.ixy);
        inertia.ixz += (-(m * r.x)).mul_add(r.z, part.local_inertia.ixz);
        inertia.iyz += (-(m * r.y)).mul_add(r.z, part.local_inertia.iyz);
    }

    let delta = lug_pos - cg;
    let lever_arm = delta.x.hypot(delta.y);
    let tilt_deg = lever_arm.atan2(delta.z).to_degrees();
    if delta.z <= 0.0 {
        push_unique(&mut issues, LiftingIssue::LugNotAboveCg);
    } else if tilt_deg > max_tilt_deg {
        push_unique(&mut issues, LiftingIssue::TiltExceeded);
    }

    LiftingReport {
        passed: issues.is_empty(),
        requires_lifting_lug: total_mass_kg > HEAVY_ASSEMBLY_KG,
        total_mass_kg,
        cg,
        inertia,
        lug_pos,
        tilt_deg,
        max_tilt_deg,
        lever_arm,
        issues,
    }
}

#[must_use]
pub fn prove_lifting_default(parts: &[MassPart], lug_pos: V3) -> LiftingReport {
    prove_lifting(parts, lug_pos, DEFAULT_MAX_TILT_DEG)
}
