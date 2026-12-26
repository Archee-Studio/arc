use serde::{Deserialize, Serialize};

pub const BALL_LIFE_EXPONENT: f64 = 3.0;
pub const ROLLER_LIFE_EXPONENT: f64 = 10.0 / 3.0;
pub const STEEL_ALPHA_PER_K: f64 = 12e-6;
pub const MAX_DUAL_FIXED_EXPANSION_MM: f64 = 0.05;
pub const MAX_DUAL_FIXED_SPAN_MM: f64 = 300.0;
pub const MAX_DUAL_FIXED_DELTA_T_K: f64 = 15.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BearingKind {
    Ball,
    Roller,
}

impl BearingKind {
    #[must_use]
    pub const fn life_exponent(self) -> f64 {
        match self {
            Self::Ball => BALL_LIFE_EXPONENT,
            Self::Roller => ROLLER_LIFE_EXPONENT,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BearingArrangement {
    FixedFloating,
    BackToBackO,
    FaceToFaceX,
    DualFixed,
    Tandem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaperOrientation {
    NotTapered,
    MatchedO,
    MatchedX,
    Mismatched,
    SingleUnopposed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BearingLifeSpec {
    pub kind: BearingKind,
    pub dynamic_rating_c_n: f64,
    pub static_rating_c0_n: f64,
    pub radial_load_fr_n: f64,
    pub axial_load_fa_n: f64,
    pub x_factor: f64,
    pub y_factor: f64,
    pub x0_factor: f64,
    pub y0_factor: f64,
    pub speed_rpm: f64,
    pub required_hours: f64,
    pub min_s0: f64,
    pub arrangement: BearingArrangement,
    pub taper_orientation: TaperOrientation,
    pub span_mm: f64,
    pub delta_t_k: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BearingIssue {
    InvalidInput(String),
    InsufficientLife,
    InsufficientStaticSafety,
    DualFixedThermalBind,
    UnsupportedTandemArrangement,
    TaperOrientationMismatch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BearingProofReport {
    pub passed: bool,
    pub equivalent_dynamic_load_n: f64,
    pub equivalent_static_load_n: f64,
    pub life_exponent: f64,
    pub l10_million_revs: f64,
    pub l10h_hours: f64,
    pub required_hours: f64,
    pub static_safety_s0: f64,
    pub min_s0: f64,
    pub thermal_expansion_mm: f64,
    pub issues: Vec<BearingIssue>,
    pub reason: Option<String>,
}

impl BearingProofReport {
    fn has_invalid_input(&self) -> bool {
        self.issues
            .iter()
            .any(|issue| matches!(issue, BearingIssue::InvalidInput(_)))
    }

    #[must_use]
    pub fn life_ok(&self) -> bool {
        !self.has_invalid_input() && !self.issues.contains(&BearingIssue::InsufficientLife)
    }

    #[must_use]
    pub fn static_ok(&self) -> bool {
        !self.has_invalid_input()
            && !self
                .issues
                .contains(&BearingIssue::InsufficientStaticSafety)
    }

    #[must_use]
    pub fn arrangement_valid(&self) -> bool {
        !self.has_invalid_input()
            && !self.issues.iter().any(|issue| {
                matches!(
                    issue,
                    BearingIssue::DualFixedThermalBind
                        | BearingIssue::UnsupportedTandemArrangement
                        | BearingIssue::TaperOrientationMismatch
                )
            })
    }
}

fn invalid_report(spec: &BearingLifeSpec, message: &'static str) -> BearingProofReport {
    BearingProofReport {
        passed: false,
        equivalent_dynamic_load_n: 0.0,
        equivalent_static_load_n: 0.0,
        life_exponent: spec.kind.life_exponent(),
        l10_million_revs: 0.0,
        l10h_hours: 0.0,
        required_hours: spec.required_hours,
        static_safety_s0: 0.0,
        min_s0: spec.min_s0,
        thermal_expansion_mm: 0.0,
        issues: vec![BearingIssue::InvalidInput(message.to_owned())],
        reason: Some(message.to_owned()),
    }
}

fn validate_spec(spec: &BearingLifeSpec) -> Result<(), &'static str> {
    let values = [
        spec.dynamic_rating_c_n,
        spec.static_rating_c0_n,
        spec.radial_load_fr_n,
        spec.axial_load_fa_n,
        spec.x_factor,
        spec.y_factor,
        spec.x0_factor,
        spec.y0_factor,
        spec.speed_rpm,
        spec.required_hours,
        spec.min_s0,
        spec.span_mm,
        spec.delta_t_k,
    ];
    if values.iter().any(|v| !v.is_finite()) {
        return Err("rolling support proof inputs must be finite");
    }
    if spec.dynamic_rating_c_n <= 0.0 || spec.static_rating_c0_n <= 0.0 {
        return Err("dynamic and static support ratings must be positive");
    }
    if spec.speed_rpm <= 0.0 {
        return Err("support speed_rpm must be positive");
    }
    if spec.radial_load_fr_n < 0.0 || spec.axial_load_fa_n < 0.0 {
        return Err("support loads must be non-negative");
    }
    if spec.x_factor < 0.0 || spec.y_factor < 0.0 || spec.x0_factor < 0.0 || spec.y0_factor < 0.0 {
        return Err("support load factors must be non-negative");
    }
    if spec.required_hours < 0.0 || spec.min_s0 < 0.0 || spec.span_mm < 0.0 {
        return Err("required_hours, min_s0, and span_mm must be non-negative");
    }
    Ok(())
}

fn check_arrangement(
    arrangement: BearingArrangement,
    taper: TaperOrientation,
    span_mm: f64,
    delta_t_k: f64,
    thermal_expansion_mm: f64,
    issues: &mut Vec<BearingIssue>,
    reasons: &mut Vec<String>,
) -> bool {
    let mut valid = true;
    match arrangement {
        BearingArrangement::FixedFloating => {
            if matches!(
                taper,
                TaperOrientation::Mismatched | TaperOrientation::SingleUnopposed
            ) {
                issues.push(BearingIssue::TaperOrientationMismatch);
                reasons.push("fixed-floating pair has invalid taper orientation".to_owned());
                valid = false;
            }
        }
        BearingArrangement::BackToBackO => {
            if !matches!(
                taper,
                TaperOrientation::NotTapered | TaperOrientation::MatchedO
            ) {
                issues.push(BearingIssue::TaperOrientationMismatch);
                reasons.push(
                    "back-to-back O arrangement requires matched O or non-tapered bearings"
                        .to_owned(),
                );
                valid = false;
            }
        }
        BearingArrangement::FaceToFaceX => {
            if !matches!(
                taper,
                TaperOrientation::NotTapered | TaperOrientation::MatchedX
            ) {
                issues.push(BearingIssue::TaperOrientationMismatch);
                reasons.push(
                    "face-to-face X arrangement requires matched X or non-tapered bearings"
                        .to_owned(),
                );
                valid = false;
            }
        }
        BearingArrangement::DualFixed => {
            let warm_long_span =
                span_mm >= MAX_DUAL_FIXED_SPAN_MM && delta_t_k.abs() >= MAX_DUAL_FIXED_DELTA_T_K;
            if thermal_expansion_mm > MAX_DUAL_FIXED_EXPANSION_MM || warm_long_span {
                issues.push(BearingIssue::DualFixedThermalBind);
                reasons.push(format!(
                    "dual-fixed arrangement binds thermally: expansion {thermal_expansion_mm:.4} mm over {span_mm:.1} mm at dT {delta_t_k:.1} K"
                ));
                valid = false;
            }
            if matches!(
                taper,
                TaperOrientation::Mismatched | TaperOrientation::SingleUnopposed
            ) {
                issues.push(BearingIssue::TaperOrientationMismatch);
                reasons.push("dual-fixed pair has invalid taper orientation".to_owned());
                valid = false;
            }
        }
        BearingArrangement::Tandem => {
            issues.push(BearingIssue::UnsupportedTandemArrangement);
            reasons.push("tandem pair does not locate spindle bidirectionally".to_owned());
            valid = false;
        }
    }
    valid
}

#[must_use]
pub fn prove_support_life(spec: &BearingLifeSpec) -> BearingProofReport {
    if let Err(message) = validate_spec(spec) {
        return invalid_report(spec, message);
    }

    let life_exponent = spec.kind.life_exponent();
    let eq_dyn = spec.x_factor * spec.radial_load_fr_n + spec.y_factor * spec.axial_load_fa_n;
    let eq_stat = (spec.x0_factor * spec.radial_load_fr_n + spec.y0_factor * spec.axial_load_fa_n)
        .max(spec.radial_load_fr_n);

    let l10_million_revs = if eq_dyn > 0.0 {
        (spec.dynamic_rating_c_n / eq_dyn).powf(life_exponent)
    } else {
        f64::INFINITY
    };
    let l10h_hours = if l10_million_revs.is_infinite() {
        f64::INFINITY
    } else {
        (1e6 / (60.0 * spec.speed_rpm)) * l10_million_revs
    };
    let static_safety_s0 = if eq_stat > 0.0 {
        spec.static_rating_c0_n / eq_stat
    } else {
        f64::INFINITY
    };
    let thermal_expansion_mm = STEEL_ALPHA_PER_K * spec.span_mm * spec.delta_t_k.abs();

    let mut issues = Vec::new();
    let mut reasons = Vec::new();

    let life_ok = !l10h_hours.is_nan() && l10h_hours >= spec.required_hours;
    if !life_ok {
        issues.push(BearingIssue::InsufficientLife);
        reasons.push(format!(
            "L10h {l10h_hours:.1} h < required {:.1} h",
            spec.required_hours
        ));
    }

    let static_ok = !static_safety_s0.is_nan() && static_safety_s0 >= spec.min_s0;
    if !static_ok {
        issues.push(BearingIssue::InsufficientStaticSafety);
        reasons.push(format!(
            "static safety S0 {static_safety_s0:.2} < min {:.2}",
            spec.min_s0
        ));
    }

    let arrangement_valid = check_arrangement(
        spec.arrangement,
        spec.taper_orientation,
        spec.span_mm,
        spec.delta_t_k,
        thermal_expansion_mm,
        &mut issues,
        &mut reasons,
    );

    let passed = life_ok && static_ok && arrangement_valid;
    let reason = if reasons.is_empty() {
        None
    } else {
        Some(reasons.join("; "))
    };

    BearingProofReport {
        passed,
        equivalent_dynamic_load_n: eq_dyn,
        equivalent_static_load_n: eq_stat,
        life_exponent,
        l10_million_revs,
        l10h_hours,
        required_hours: spec.required_hours,
        static_safety_s0,
        min_s0: spec.min_s0,
        thermal_expansion_mm,
        issues,
        reason,
    }
}
