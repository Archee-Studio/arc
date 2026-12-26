use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GearPairSpec {
    pub module_mm: f64,
    pub z1: u32,
    pub z2: u32,
    pub helix_angle_deg: f64,
    pub pressure_angle_deg: f64,
    pub profile_shift_1: f64,
    pub profile_shift_2: f64,
    pub face_width_mm: f64,
    pub center_distance_mm: f64,
    pub center_distance_tol_mm: f64,
    pub pinion_torque_nm: f64,
    pub load_factor: f64,
    pub e1_mpa: f64,
    pub nu1: f64,
    pub e2_mpa: f64,
    pub nu2: f64,
    pub allowable_contact_mpa: f64,
    pub allowable_bending_mpa: f64,
    pub y_f_override: Option<f64>,
    pub y_s_override: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CenterDistanceCheck {
    pub passed: bool,
    pub theoretical_mm: f64,
    pub actual_mm: f64,
    pub error_mm: f64,
    pub tol_mm: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UndercutCheck {
    pub passed: bool,
    pub z1_min: f64,
    pub z2_min: f64,
    pub z1_actual: u32,
    pub z2_actual: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContactStressCheck {
    pub passed: bool,
    pub sigma_h_mpa: f64,
    pub allowable_mpa: f64,
    pub z_h: f64,
    pub z_e: f64,
    pub z_eps: f64,
    pub z_beta: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BendingStressCheck {
    pub passed: bool,
    pub sigma_f1_mpa: f64,
    pub sigma_f2_mpa: f64,
    pub allowable_mpa: f64,
    pub y_f1: f64,
    pub y_f2: f64,
    pub y_s: f64,
    pub y_beta: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GearProofReport {
    pub passed: bool,
    pub center_distance: CenterDistanceCheck,
    pub undercut: UndercutCheck,
    pub contact: ContactStressCheck,
    pub bending: BendingStressCheck,
    pub d1_mm: f64,
    pub d2_mm: f64,
    pub tangential_force_n: f64,
    pub eps_alpha: f64,
    pub eps_beta: f64,
    pub reason: Option<String>,
}

fn fail_report(spec: &GearPairSpec, reason: String) -> GearProofReport {
    GearProofReport {
        passed: false,
        center_distance: CenterDistanceCheck {
            passed: false,
            theoretical_mm: 0.0,
            actual_mm: spec.center_distance_mm,
            error_mm: f64::NAN,
            tol_mm: spec.center_distance_tol_mm,
        },
        undercut: UndercutCheck {
            passed: false,
            z1_min: 0.0,
            z2_min: 0.0,
            z1_actual: spec.z1,
            z2_actual: spec.z2,
        },
        contact: ContactStressCheck {
            passed: false,
            sigma_h_mpa: f64::NAN,
            allowable_mpa: spec.allowable_contact_mpa,
            z_h: 0.0,
            z_e: 0.0,
            z_eps: 0.0,
            z_beta: 0.0,
        },
        bending: BendingStressCheck {
            passed: false,
            sigma_f1_mpa: f64::NAN,
            sigma_f2_mpa: f64::NAN,
            allowable_mpa: spec.allowable_bending_mpa,
            y_f1: 0.0,
            y_f2: 0.0,
            y_s: 0.0,
            y_beta: 0.0,
        },
        d1_mm: 0.0,
        d2_mm: 0.0,
        tangential_force_n: 0.0,
        eps_alpha: 0.0,
        eps_beta: 0.0,
        reason: Some(reason),
    }
}

fn validate_spec(spec: &GearPairSpec) -> Option<&'static str> {
    if spec.z1 == 0 || spec.z2 == 0 {
        return Some("tooth counts z1 and z2 must be positive integers");
    }
    let finite_vals = [
        spec.module_mm,
        spec.helix_angle_deg,
        spec.pressure_angle_deg,
        spec.profile_shift_1,
        spec.profile_shift_2,
        spec.face_width_mm,
        spec.center_distance_mm,
        spec.center_distance_tol_mm,
        spec.pinion_torque_nm,
        spec.load_factor,
        spec.e1_mpa,
        spec.nu1,
        spec.e2_mpa,
        spec.nu2,
        spec.allowable_contact_mpa,
        spec.allowable_bending_mpa,
    ];
    if finite_vals.iter().any(|v| !v.is_finite()) {
        return Some("meshed pair spec contains non-finite value");
    }
    if spec.module_mm <= 0.0 || spec.face_width_mm <= 0.0 || spec.center_distance_mm <= 0.0 {
        return Some("module, face width, and center distance must be positive");
    }
    if spec.center_distance_tol_mm < 0.0 || spec.pinion_torque_nm < 0.0 {
        return Some("center distance tolerance and torque must be non-negative");
    }
    if spec.helix_angle_deg.abs() >= 60.0 {
        return Some("helix angle magnitude must be less than 60 degrees");
    }
    if spec.pressure_angle_deg <= 5.0 || spec.pressure_angle_deg >= 45.0 {
        return Some("normal pressure angle must lie in (5, 45) degrees");
    }
    if spec.load_factor <= 0.0
        || spec.e1_mpa <= 0.0
        || spec.e2_mpa <= 0.0
        || spec.nu1 < 0.0
        || spec.nu1 >= 0.5
        || spec.nu2 < 0.0
        || spec.nu2 >= 0.5
    {
        return Some("invalid elastic or load factor parameters");
    }
    if spec.allowable_contact_mpa <= 0.0 || spec.allowable_bending_mpa <= 0.0 {
        return Some("allowable contact and bending stresses must be positive");
    }
    if let Some(yf) = spec.y_f_override
        && (!yf.is_finite() || yf <= 0.0)
    {
        return Some("y_f_override must be finite and positive");
    }
    if let Some(ys) = spec.y_s_override
        && (!ys.is_finite() || ys <= 0.0)
    {
        return Some("y_s_override must be finite and positive");
    }
    None
}

fn undercut_min_teeth(alpha_n_deg: f64, alpha_n_rad: f64, cos_beta: f64, shift: f64) -> f64 {
    let base = if (alpha_n_deg - 20.0).abs() < 1e-6 {
        17.0
    } else {
        let sin_a = alpha_n_rad.sin();
        2.0 / (sin_a * sin_a)
    };
    (base * (1.0 - shift) * cos_beta * cos_beta * cos_beta).max(0.0)
}

fn lewis_form_factor(z_virtual: f64, alpha_n_deg: f64) -> f64 {
    let (c0, c1) = if alpha_n_deg >= 22.5 {
        (0.544, 3.30)
    } else {
        (0.484, 2.87)
    };
    let y = (c0 - c1 / z_virtual.max(1.0)).max(0.1);
    1.0 / y
}

fn transverse_contact_ratio(
    spec: &GearPairSpec,
    d1: f64,
    d2: f64,
    m_t: f64,
    a_theo: f64,
    alpha_t: f64,
) -> Option<f64> {
    let cos_at = alpha_t.cos();
    let sin_at = alpha_t.sin();
    let db1 = d1 * cos_at;
    let db2 = d2 * cos_at;
    let da1 = d1 + 2.0 * spec.module_mm * (1.0 + spec.profile_shift_1);
    let da2 = d2 + 2.0 * spec.module_mm * (1.0 + spec.profile_shift_2);
    let s1 = (da1 * da1 - db1 * db1).max(0.0).sqrt();
    let s2 = (da2 * da2 - db2 * db2).max(0.0).sqrt();
    let denom = 2.0 * PI * m_t * cos_at;
    let raw = (s1 + s2 - 2.0 * a_theo * sin_at) / denom;
    (raw.is_finite() && raw > 0.0).then_some(raw)
}

#[must_use]
pub fn prove_mesh_pair(spec: &GearPairSpec) -> GearProofReport {
    if let Some(msg) = validate_spec(spec) {
        return fail_report(spec, msg.to_owned());
    }

    let z1_f = f64::from(spec.z1);
    let z2_f = f64::from(spec.z2);
    let beta = spec.helix_angle_deg.abs().to_radians();
    let cos_b = beta.cos();
    let sin_b = beta.sin();
    let alpha_n = spec.pressure_angle_deg.to_radians();
    let alpha_t = (alpha_n.tan() / cos_b).atan();
    let beta_b = (beta.tan() * alpha_t.cos()).atan();

    let m_n = spec.module_mm;
    let m_t = m_n / cos_b;
    let d1 = m_t * z1_f;
    let d2 = m_t * z2_f;
    let a_theo = m_n * (z1_f + z2_f) / (2.0 * cos_b);
    let a_err = (spec.center_distance_mm - a_theo).abs();
    let cd_ok = a_err.is_finite() && a_err <= spec.center_distance_tol_mm;

    let z1_min = undercut_min_teeth(
        spec.pressure_angle_deg,
        alpha_n,
        cos_b,
        spec.profile_shift_1,
    );
    let z2_min = undercut_min_teeth(
        spec.pressure_angle_deg,
        alpha_n,
        cos_b,
        spec.profile_shift_2,
    );
    let uc_ok = z1_f >= z1_min && z2_f >= z2_min;

    let Some(eps_alpha) = transverse_contact_ratio(spec, d1, d2, m_t, a_theo, alpha_t) else {
        return fail_report(
            spec,
            "transverse contact ratio must be positive and finite".to_owned(),
        );
    };
    let eps_beta = spec.face_width_mm * sin_b / (PI * m_n);

    let z_h = (2.0 * beta_b.cos() / (alpha_t.cos() * alpha_t.sin())).sqrt();
    let compliance =
        (1.0 - spec.nu1 * spec.nu1) / spec.e1_mpa + (1.0 - spec.nu2 * spec.nu2) / spec.e2_mpa;
    let z_e = (1.0 / (PI * compliance)).sqrt();
    let z_eps = if eps_beta < 1.0 {
        let term = ((4.0 - eps_alpha) / 3.0).max(0.1) * (1.0 - eps_beta) + eps_beta / eps_alpha;
        term.max(0.1).sqrt()
    } else {
        (1.0 / eps_alpha).sqrt()
    };
    let z_beta = cos_b.sqrt();

    let f_t = 2.0 * spec.pinion_torque_nm * 1000.0 / d1;
    let u = z2_f.max(z1_f) / z1_f.min(z2_f);
    let d_small = d1.min(d2);
    let sigma_h = z_h
        * z_e
        * z_eps
        * z_beta
        * (spec.load_factor * f_t / (spec.face_width_mm * d_small) * (u + 1.0) / u).sqrt();
    let contact_ok = sigma_h.is_finite() && sigma_h <= spec.allowable_contact_mpa;

    let cos_b3 = cos_b * cos_b * cos_b;
    let zv1 = z1_f / cos_b3;
    let zv2 = z2_f / cos_b3;
    let y_f1 = spec
        .y_f_override
        .unwrap_or_else(|| lewis_form_factor(zv1, spec.pressure_angle_deg));
    let y_f2 = spec
        .y_f_override
        .unwrap_or_else(|| lewis_form_factor(zv2, spec.pressure_angle_deg));
    let y_s = spec.y_s_override.unwrap_or(1.5);
    let eps_b_eff = eps_beta.min(1.0);
    let beta_eff = spec.helix_angle_deg.abs().min(30.0);
    let y_beta = (1.0 - eps_b_eff * beta_eff / 120.0).max(0.75);

    let base_bend = spec.load_factor * f_t / (spec.face_width_mm * m_n);
    let sigma_f1 = base_bend * y_f1 * y_s * y_beta;
    let sigma_f2 = base_bend * y_f2 * y_s * y_beta;
    let bend_ok = sigma_f1.is_finite()
        && sigma_f2.is_finite()
        && sigma_f1 <= spec.allowable_bending_mpa
        && sigma_f2 <= spec.allowable_bending_mpa;

    let passed = cd_ok && uc_ok && contact_ok && bend_ok;
    let mut failures = Vec::new();
    if !cd_ok {
        failures.push(format!(
            "center distance error {a_err:.4} mm > tol {:.4} mm",
            spec.center_distance_tol_mm
        ));
    }
    if !uc_ok {
        failures.push(format!(
            "undercut limit violated (z1={} vs {z1_min:.2}, z2={} vs {z2_min:.2})",
            spec.z1, spec.z2
        ));
    }
    if !contact_ok {
        failures.push(format!(
            "contact stress {sigma_h:.2} MPa > allowable {:.2} MPa",
            spec.allowable_contact_mpa
        ));
    }
    if !bend_ok {
        failures.push(format!(
            "bending stress max({sigma_f1:.2}, {sigma_f2:.2}) MPa > allowable {:.2} MPa",
            spec.allowable_bending_mpa
        ));
    }
    let reason = if failures.is_empty() {
        None
    } else {
        Some(failures.join("; "))
    };

    GearProofReport {
        passed,
        center_distance: CenterDistanceCheck {
            passed: cd_ok,
            theoretical_mm: a_theo,
            actual_mm: spec.center_distance_mm,
            error_mm: a_err,
            tol_mm: spec.center_distance_tol_mm,
        },
        undercut: UndercutCheck {
            passed: uc_ok,
            z1_min,
            z2_min,
            z1_actual: spec.z1,
            z2_actual: spec.z2,
        },
        contact: ContactStressCheck {
            passed: contact_ok,
            sigma_h_mpa: sigma_h,
            allowable_mpa: spec.allowable_contact_mpa,
            z_h,
            z_e,
            z_eps,
            z_beta,
        },
        bending: BendingStressCheck {
            passed: bend_ok,
            sigma_f1_mpa: sigma_f1,
            sigma_f2_mpa: sigma_f2,
            allowable_mpa: spec.allowable_bending_mpa,
            y_f1,
            y_f2,
            y_s,
            y_beta,
        },
        d1_mm: d1,
        d2_mm: d2,
        tangential_force_n: f_t,
        eps_alpha,
        eps_beta,
        reason,
    }
}
