use serde::{Deserialize, Serialize};

pub const STEEL_ENGAGE_RATIO: f64 = 1.0;
pub const CAST_IRON_ENGAGE_RATIO: f64 = 1.5;
pub const ALUMINUM_ENGAGE_RATIO: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngageMaterial {
    Steel,
    CastIron,
    Aluminum,
}

impl EngageMaterial {
    #[must_use]
    pub const fn min_ratio(self) -> f64 {
        match self {
            Self::Steel => STEEL_ENGAGE_RATIO,
            Self::CastIron => CAST_IRON_ENGAGE_RATIO,
            Self::Aluminum => ALUMINUM_ENGAGE_RATIO,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyProofReport {
    pub passed: bool,
    pub crushing_stress_mpa: f64,
    pub allow_crush_mpa: f64,
    pub shear_stress_mpa: f64,
    pub allow_shear_mpa: f64,
    pub contact_height_mm: f64,
    pub crush_ok: bool,
    pub shear_ok: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoltIssue {
    InvalidInput(String),
    JointSeparation,
    ExceedsProofLoad,
    InsufficientThreadEngagement,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoltProofReport {
    pub passed: bool,
    pub residual_clamp_n: f64,
    pub fastener_load_n: f64,
    pub proof_load_n: f64,
    pub load_margin_n: f64,
    pub required_engage_mm: f64,
    pub thread_engage_mm: f64,
    pub engage_margin_mm: f64,
    pub issues: Vec<BoltIssue>,
    pub reason: Option<String>,
}

impl BoltProofReport {
    fn has_invalid_input(&self) -> bool {
        self.issues
            .iter()
            .any(|issue| matches!(issue, BoltIssue::InvalidInput(_)))
    }

    #[must_use]
    pub fn separation_ok(&self) -> bool {
        !self.has_invalid_input() && !self.issues.contains(&BoltIssue::JointSeparation)
    }

    #[must_use]
    pub fn proof_ok(&self) -> bool {
        !self.has_invalid_input() && !self.issues.contains(&BoltIssue::ExceedsProofLoad)
    }

    #[must_use]
    pub fn engagement_ok(&self) -> bool {
        !self.has_invalid_input()
            && !self
                .issues
                .contains(&BoltIssue::InsufficientThreadEngagement)
    }
}

fn key_fail(allow_crush_mpa: f64, allow_shear_mpa: f64, reason: &'static str) -> KeyProofReport {
    KeyProofReport {
        passed: false,
        crushing_stress_mpa: 0.0,
        allow_crush_mpa,
        shear_stress_mpa: 0.0,
        allow_shear_mpa,
        contact_height_mm: 0.0,
        crush_ok: false,
        shear_ok: false,
        reason: Some(reason.to_owned()),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KeyJointSpec {
    pub torque_nm: f64,
    pub d_mm: f64,
    pub b_mm: f64,
    pub h_mm: f64,
    pub t1_mm: f64,
    pub len_mm: f64,
    pub allow_crush_mpa: f64,
    pub allow_shear_mpa: f64,
}

#[must_use]
pub fn prove_key_joint(
    torque_nm: f64,
    d_mm: f64,
    b_mm: f64,
    h_mm: f64,
    len_mm: f64,
    allow_crush_mpa: f64,
    allow_shear_mpa: f64,
) -> KeyProofReport {
    prove_key_joint_with_depth(&KeyJointSpec {
        torque_nm,
        d_mm,
        b_mm,
        h_mm,
        t1_mm: 0.5 * h_mm,
        len_mm,
        allow_crush_mpa,
        allow_shear_mpa,
    })
}

#[must_use]
pub fn prove_key_joint_with_depth(spec: &KeyJointSpec) -> KeyProofReport {
    let KeyJointSpec {
        torque_nm,
        d_mm,
        b_mm,
        h_mm,
        t1_mm,
        len_mm,
        allow_crush_mpa,
        allow_shear_mpa,
    } = *spec;
    let inputs = [
        torque_nm,
        d_mm,
        b_mm,
        h_mm,
        t1_mm,
        len_mm,
        allow_crush_mpa,
        allow_shear_mpa,
    ];
    if inputs.iter().any(|v| !v.is_finite()) {
        return key_fail(
            allow_crush_mpa,
            allow_shear_mpa,
            "key joint inputs must be finite",
        );
    }
    if d_mm <= 0.0 || b_mm <= 0.0 || h_mm <= 0.0 || len_mm <= 0.0 {
        return key_fail(
            allow_crush_mpa,
            allow_shear_mpa,
            "key dimensions d_mm, b_mm, h_mm, and len_mm must be positive",
        );
    }
    if t1_mm <= 0.0 || t1_mm >= h_mm {
        return key_fail(
            allow_crush_mpa,
            allow_shear_mpa,
            "slot depth t1_mm must satisfy 0 < t1_mm < h_mm",
        );
    }
    if torque_nm < 0.0 || allow_crush_mpa <= 0.0 || allow_shear_mpa <= 0.0 {
        return key_fail(
            allow_crush_mpa,
            allow_shear_mpa,
            "torque_nm must be non-negative and allowable stresses positive",
        );
    }

    let contact_height_mm = t1_mm.min(h_mm - t1_mm);
    let two_torque_nmm = 2.0 * torque_nm * 1000.0;
    let crushing_stress_mpa = two_torque_nmm / (d_mm * len_mm * contact_height_mm);
    let shear_stress_mpa = two_torque_nmm / (d_mm * len_mm * b_mm);

    let crush_ok = crushing_stress_mpa.is_finite() && crushing_stress_mpa <= allow_crush_mpa;
    let shear_ok = shear_stress_mpa.is_finite() && shear_stress_mpa <= allow_shear_mpa;

    let mut reasons = Vec::new();
    if !crush_ok {
        reasons.push(format!(
            "crushing stress {crushing_stress_mpa:.2} MPa > allowable {allow_crush_mpa:.2} MPa"
        ));
    }
    if !shear_ok {
        reasons.push(format!(
            "shear stress {shear_stress_mpa:.2} MPa > allowable {allow_shear_mpa:.2} MPa"
        ));
    }

    let passed = crush_ok && shear_ok;
    let reason = if reasons.is_empty() {
        None
    } else {
        Some(reasons.join("; "))
    };

    KeyProofReport {
        passed,
        crushing_stress_mpa,
        allow_crush_mpa,
        shear_stress_mpa,
        allow_shear_mpa,
        contact_height_mm,
        crush_ok,
        shear_ok,
        reason,
    }
}

fn fastener_fail(
    proof_load_n: f64,
    thread_engage_mm: f64,
    reason: &'static str,
) -> BoltProofReport {
    BoltProofReport {
        passed: false,
        residual_clamp_n: 0.0,
        fastener_load_n: 0.0,
        proof_load_n,
        load_margin_n: 0.0,
        required_engage_mm: 0.0,
        thread_engage_mm,
        engage_margin_mm: 0.0,
        issues: vec![BoltIssue::InvalidInput(reason.to_owned())],
        reason: Some(reason.to_owned()),
    }
}

#[must_use]
pub fn prove_bolted_joint(
    preload_n: f64,
    sep_force_n: f64,
    joint_stiffness_c: f64,
    proof_load_n: f64,
    thread_engage_mm: f64,
    fastener_d_mm: f64,
    material_ratio: f64,
) -> BoltProofReport {
    let inputs = [
        preload_n,
        sep_force_n,
        joint_stiffness_c,
        proof_load_n,
        thread_engage_mm,
        fastener_d_mm,
        material_ratio,
    ];
    if inputs.iter().any(|v| !v.is_finite()) {
        return fastener_fail(
            proof_load_n,
            thread_engage_mm,
            "bolted joint inputs must be finite",
        );
    }
    if preload_n < 0.0 || sep_force_n < 0.0 || thread_engage_mm < 0.0 {
        return fastener_fail(
            proof_load_n,
            thread_engage_mm,
            "preload_n, sep_force_n, and thread_engage_mm must be non-negative",
        );
    }
    if !(0.0..=1.0).contains(&joint_stiffness_c) {
        return fastener_fail(
            proof_load_n,
            thread_engage_mm,
            "joint_stiffness_c must be within 0.0..=1.0",
        );
    }
    if proof_load_n <= 0.0 || fastener_d_mm <= 0.0 || material_ratio <= 0.0 {
        return fastener_fail(
            proof_load_n,
            thread_engage_mm,
            "proof_load_n, fastener_d_mm, and material_ratio must be positive",
        );
    }

    let fastener_load_n = preload_n + joint_stiffness_c * sep_force_n;
    let residual_clamp_n = preload_n - (1.0 - joint_stiffness_c) * sep_force_n;
    let load_margin_n = proof_load_n - fastener_load_n;
    let required_engage_mm = material_ratio * fastener_d_mm;
    let engage_margin_mm = thread_engage_mm - required_engage_mm;

    let separation_ok = residual_clamp_n.is_finite() && residual_clamp_n > 0.0;
    let proof_ok = fastener_load_n.is_finite() && fastener_load_n < proof_load_n;
    let engagement_ok = engage_margin_mm.is_finite() && thread_engage_mm >= required_engage_mm;

    let mut issues = Vec::new();
    let mut reasons = Vec::new();
    if !separation_ok {
        issues.push(BoltIssue::JointSeparation);
        reasons.push(format!(
            "joint separates: residual clamp {residual_clamp_n:.1} N <= 0 N"
        ));
    }
    if !proof_ok {
        issues.push(BoltIssue::ExceedsProofLoad);
        reasons.push(format!(
            "fastener load {fastener_load_n:.1} N >= proof load {proof_load_n:.1} N"
        ));
    }
    if !engagement_ok {
        issues.push(BoltIssue::InsufficientThreadEngagement);
        reasons.push(format!(
            "thread engagement {thread_engage_mm:.2} mm < required {required_engage_mm:.2} mm"
        ));
    }

    let passed = separation_ok && proof_ok && engagement_ok;
    let reason = if reasons.is_empty() {
        None
    } else {
        Some(reasons.join("; "))
    };

    BoltProofReport {
        passed,
        residual_clamp_n,
        fastener_load_n,
        proof_load_n,
        load_margin_n,
        required_engage_mm,
        thread_engage_mm,
        engage_margin_mm,
        issues,
        reason,
    }
}
