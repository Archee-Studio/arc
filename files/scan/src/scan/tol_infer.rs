use arc_design::fit_limits;
use serde::{Deserialize, Serialize};

use super::{ScanFeature, ScanResult};

const ISO_2768_MK: &[(f64, f64)] = &[
    (3.0, 0.1),
    (6.0, 0.1),
    (30.0, 0.2),
    (120.0, 0.3),
    (400.0, 0.5),
    (1000.0, 0.8),
    (2000.0, 1.2),
];

const ISO_273_MEDIUM: &[(f64, &str)] = &[
    (3.4, "M3"),
    (4.5, "M4"),
    (5.5, "M5"),
    (6.6, "M6"),
    (9.0, "M8"),
    (11.0, "M10"),
    (13.5, "M12"),
    (15.5, "M14"),
    (17.5, "M16"),
    (20.0, "M18"),
    (22.0, "M20"),
    (24.0, "M22"),
    (26.0, "M24"),
    (30.0, "M27"),
    (33.0, "M30"),
    (36.0, "M33"),
    (39.0, "M36"),
    (45.0, "M42"),
    (52.0, "M48"),
];

const PRECISION_RMS_MAX_MM: f64 = 0.25;
const PRECISION_MAX_ERR_MM: f64 = 0.50;
const LOW_NOISE_RMS_MM: f64 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureRole {
    ExternalJournal,
    InternalBore,
    ClearanceHole,
    StructuralSpan,
    MountingPitch,
}

impl FeatureRole {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ExternalJournal => "external_journal",
            Self::InternalBore => "internal_bore",
            Self::ClearanceHole => "clearance_hole",
            Self::StructuralSpan => "structural_span",
            Self::MountingPitch => "mounting_pitch",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InferredTolerance {
    pub feature_name: String,
    pub nominal_mm: f64,
    pub role: FeatureRole,
    pub iso_code: String,
    pub lower_mm: f64,
    pub upper_mm: f64,
    pub standard: String,
    pub rationale: String,
}

#[must_use]
pub(super) fn iso2768_mk_tol_mm(nominal_mm: f64) -> f64 {
    let size = nominal_mm.abs();
    if !size.is_finite() {
        return 1.2;
    }
    ISO_2768_MK
        .iter()
        .find(|&&(limit, _)| size <= limit)
        .map_or(1.2, |&(_, tol)| tol)
}

fn match_iso273_medium(diameter_mm: f64) -> Option<(&'static str, f64)> {
    ISO_273_MEDIUM
        .iter()
        .copied()
        .map(|(std_d, label)| (label, std_d, (diameter_mm - std_d).abs()))
        .filter(|&(_, _, diff)| diff <= 0.6)
        .min_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(label, std_d, _)| (label, std_d))
}

fn general_tol(
    feature_name: String,
    nominal_mm: f64,
    role: FeatureRole,
    rationale: String,
) -> InferredTolerance {
    let tol = iso2768_mk_tol_mm(nominal_mm);
    InferredTolerance {
        feature_name,
        nominal_mm,
        role,
        iso_code: "ISO 2768-mK".to_owned(),
        lower_mm: -tol,
        upper_mm: tol,
        standard: "ISO 2768-mK".to_owned(),
        rationale,
    }
}

fn iso286_tol(
    feature_name: String,
    nominal_mm: f64,
    role: FeatureRole,
    class: &str,
    standard: &str,
    rationale: String,
) -> InferredTolerance {
    if let Some(limits) = fit_limits(nominal_mm, class) {
        InferredTolerance {
            feature_name,
            nominal_mm,
            role,
            iso_code: class.to_owned(),
            lower_mm: limits.lower_mm,
            upper_mm: limits.upper_mm,
            standard: standard.to_owned(),
            rationale,
        }
    } else {
        general_tol(
            feature_name,
            nominal_mm,
            role,
            format!("{rationale}; nominal outside ISO 286 <= 500 mm table, using ISO 2768-mK"),
        )
    }
}

fn infer_turned(scan: &ScanResult, out: &mut Vec<InferredTolerance>) {
    let steps: Vec<(usize, f64, f64, Option<f64>)> = scan
        .features
        .iter()
        .filter_map(|f| match *f {
            ScanFeature::TurnedStep {
                index,
                diameter_mm,
                length_mm,
                bore_diameter_mm,
            } => Some((index, diameter_mm, length_mm, bore_diameter_mm)),
            _ => None,
        })
        .collect();
    let max_d = steps.iter().map(|s| s.1).fold(0.0_f64, f64::max);
    let step_count = steps.len();
    let precise =
        scan.rms_error_mm <= PRECISION_RMS_MAX_MM && scan.max_error_mm <= PRECISION_MAX_ERR_MM;
    let low_noise = scan.rms_error_mm <= LOW_NOISE_RMS_MM;

    for (pos, &(index, diameter_mm, length_mm, bore_diameter_mm)) in steps.iter().enumerate() {
        let od_name = format!("step_{index}_od");
        if precise {
            let is_end = pos == 0 || pos + 1 == step_count;
            let is_primary_seat = step_count > 1 && (diameter_mm - max_d).abs() <= 0.1;
            let (class, why) = if low_noise && is_primary_seat {
                (
                    "k6",
                    format!(
                        "primary cylindrical seat with low scan residual (rms {:.3} mm)",
                        scan.rms_error_mm
                    ),
                )
            } else if low_noise && step_count > 1 && is_end && diameter_mm < max_d {
                (
                    "g6",
                    format!(
                        "end cylindrical journal with low scan residual (rms {:.3} mm), close running clearance",
                        scan.rms_error_mm
                    ),
                )
            } else {
                (
                    "h6",
                    format!(
                        "precision cylindrical datum journal (rms {:.3} mm)",
                        scan.rms_error_mm
                    ),
                )
            };
            out.push(iso286_tol(
                od_name,
                diameter_mm,
                FeatureRole::ExternalJournal,
                class,
                "ISO 286-1",
                why,
            ));
        } else {
            out.push(general_tol(
                od_name,
                diameter_mm,
                FeatureRole::ExternalJournal,
                format!(
                    "scan fit residual elevated (rms {:.3} mm, max {:.3} mm), assigned ISO 2768-mK",
                    scan.rms_error_mm, scan.max_error_mm
                ),
            ));
        }

        out.push(general_tol(
            format!("step_{index}_length"),
            length_mm,
            FeatureRole::StructuralSpan,
            "axial non-mating step span under general tolerance class".to_owned(),
        ));

        if let Some(bore_d) = bore_diameter_mm {
            let bore_name = format!("step_{index}_bore");
            if precise {
                out.push(iso286_tol(
                    bore_name,
                    bore_d,
                    FeatureRole::InternalBore,
                    "H7",
                    "ISO 286-1",
                    format!(
                        "precision internal cylindrical bore (rms {:.3} mm), standard H7 datum hole",
                        scan.rms_error_mm
                    ),
                ));
            } else {
                out.push(general_tol(
                    bore_name,
                    bore_d,
                    FeatureRole::InternalBore,
                    format!(
                        "internal bore with elevated scan residual (rms {:.3} mm), assigned ISO 2768-mK",
                        scan.rms_error_mm
                    ),
                ));
            }
        }
    }
}

fn infer_prismatic(scan: &ScanResult, out: &mut Vec<InferredTolerance>) {
    let mut holes: Vec<(usize, f64, f64, f64)> = Vec::new();
    for feat in &scan.features {
        match *feat {
            ScanFeature::PrismaticBlock {
                width_mm,
                height_mm,
                depth_mm,
            } => {
                for (name, val) in [
                    ("block_width", width_mm),
                    ("block_height", height_mm),
                    ("block_depth", depth_mm),
                ] {
                    out.push(general_tol(
                        name.to_owned(),
                        val,
                        FeatureRole::StructuralSpan,
                        "non-mating outer block envelope under ISO 2768-mK".to_owned(),
                    ));
                }
            }
            ScanFeature::ThroughHole {
                index,
                x_mm,
                y_mm,
                diameter_mm,
            } => holes.push((index, x_mm, y_mm, diameter_mm)),
            ScanFeature::TurnedStep { .. } => {}
        }
    }
    holes.sort_by_key(|h| h.0);
    for &(index, _, _, diameter_mm) in &holes {
        let why = if let Some((size_label, std_d)) = match_iso273_medium(diameter_mm) {
            format!(
                "matches ISO 273 medium clearance hole for {size_label} ({std_d:.1} mm nominal)"
            )
        } else {
            "through-hole clearance class per ISO 273 medium series".to_owned()
        };
        out.push(iso286_tol(
            format!("hole_{index}_diameter"),
            diameter_mm,
            FeatureRole::ClearanceHole,
            "H12",
            "ISO 273 medium / ISO 286-1",
            why,
        ));
    }
    for pair in holes.windows(2) {
        if let (Some(&(i1, x1, y1, _)), Some(&(i2, x2, y2, _))) = (pair.first(), pair.get(1)) {
            let pitch = (x2 - x1).hypot(y2 - y1);
            if pitch > 1e-4 {
                out.push(general_tol(
                    format!("pitch_hole_{i1}_to_{i2}"),
                    (pitch * 100.0).round() / 100.0,
                    FeatureRole::MountingPitch,
                    "hole-to-hole mounting center distance under ISO 2768-mK".to_owned(),
                ));
            }
        }
    }
}

#[must_use]
pub fn infer_scan_tolerances(scan: &ScanResult) -> Vec<InferredTolerance> {
    let mut out = Vec::new();
    match scan.kind {
        super::ScanKind::Turned => infer_turned(scan, &mut out),
        super::ScanKind::Prismatic => infer_prismatic(scan, &mut out),
    }
    out
}
