use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::{ScanFeature, ScanKind, ScanResult};

const WARN_USAGE_PCT: f64 = 80.0;
const EPS_MM: f64 = 1e-9;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaiFeatureSpec {
    pub balloon: u32,
    pub name: String,
    pub nominal_mm: f64,
    pub lower_tol_mm: f64,
    pub upper_tol_mm: f64,
    pub measured_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FaiVerdict {
    Pass,
    Warn,
    Fail,
}

impl FaiVerdict {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Warn => "WARN",
            Self::Fail => "FAIL",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaiRow {
    pub balloon: u32,
    pub name: String,
    pub nominal_mm: f64,
    pub measured_mm: f64,
    pub deviation_mm: f64,
    pub tol_band_mm: f64,
    pub usage_pct: f64,
    pub verdict: FaiVerdict,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaiReport {
    pub part_name: String,
    pub total_features: usize,
    pub passed: usize,
    pub warned: usize,
    pub failed: usize,
    pub overall_pass: bool,
    pub max_abs_dev_mm: f64,
    pub rms_dev_mm: f64,
    pub rows: Vec<FaiRow>,
    pub markdown: String,
}

fn round6(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let rounded = (value * 1_000_000.0).round() / 1_000_000.0;
    if rounded.abs() < 1e-12 { 0.0 } else { rounded }
}

fn round2(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let rounded = (value * 100.0).round() / 100.0;
    if rounded.abs() < 1e-9 { 0.0 } else { rounded }
}

fn evaluate_spec(spec: &FaiFeatureSpec) -> FaiRow {
    let finite_inputs = spec.nominal_mm.is_finite()
        && spec.measured_mm.is_finite()
        && spec.lower_tol_mm.is_finite()
        && spec.upper_tol_mm.is_finite();
    if !finite_inputs {
        return FaiRow {
            balloon: spec.balloon,
            name: spec.name.clone(),
            nominal_mm: 0.0,
            measured_mm: 0.0,
            deviation_mm: 0.0,
            tol_band_mm: 0.0,
            usage_pct: 100.0,
            verdict: FaiVerdict::Fail,
        };
    }
    let lo = spec.lower_tol_mm.min(spec.upper_tol_mm);
    let hi = spec.lower_tol_mm.max(spec.upper_tol_mm);
    let dev = spec.measured_mm - spec.nominal_mm;
    let band = hi - lo;
    let (usage_pct, verdict) = if band <= EPS_MM {
        if (dev - lo).abs() <= EPS_MM {
            (0.0, FaiVerdict::Pass)
        } else {
            (100.0, FaiVerdict::Fail)
        }
    } else {
        let mid = 0.5 * (lo + hi);
        let half = 0.5 * band;
        let pct = ((dev - mid).abs() / half) * 100.0;
        let outside = dev < lo - EPS_MM || dev > hi + EPS_MM;
        let verdict = if outside {
            FaiVerdict::Fail
        } else if pct >= WARN_USAGE_PCT - 1e-6 {
            FaiVerdict::Warn
        } else {
            FaiVerdict::Pass
        };
        (pct, verdict)
    };
    FaiRow {
        balloon: spec.balloon,
        name: spec.name.clone(),
        nominal_mm: round6(spec.nominal_mm),
        measured_mm: round6(spec.measured_mm),
        deviation_mm: round6(dev),
        tol_band_mm: round6(band),
        usage_pct: round2(usage_pct),
        verdict,
    }
}

fn render_markdown(report: &FaiReport) -> String {
    let mut out = String::new();
    let status = if report.overall_pass { "PASS" } else { "FAIL" };
    let _w = writeln!(
        out,
        "# First-Article Inspection (AS9102 Form 3): {}",
        report.part_name
    );
    let _w = writeln!(out);
    let _w = writeln!(
        out,
        "**Overall:** {status} | **Features:** {} | **Pass:** {} | **Warn:** {} | **Fail:** {} | **Max |Dev|:** {:.4} mm | **RMS Dev:** {:.4} mm",
        report.total_features,
        report.passed,
        report.warned,
        report.failed,
        report.max_abs_dev_mm,
        report.rms_dev_mm,
    );
    let _w = writeln!(out);
    let _w = writeln!(
        out,
        "| Balloon | Feature | Nominal (mm) | Measured (mm) | Dev (mm) | Tol Band (mm) | Band Used (%) | Verdict |"
    );
    let _w = writeln!(
        out,
        "| ---: | --- | ---: | ---: | ---: | ---: | ---: | :---: |"
    );
    for row in &report.rows {
        let _w = writeln!(
            out,
            "| {} | {} | {:.4} | {:.4} | {:+.4} | {:.4} | {:.1}% | {} |",
            row.balloon,
            row.name,
            row.nominal_mm,
            row.measured_mm,
            row.deviation_mm,
            row.tol_band_mm,
            row.usage_pct,
            row.verdict.as_str(),
        );
    }
    out
}

#[must_use]
pub fn inspect_features(part_name: &str, specs: &[FaiFeatureSpec]) -> FaiReport {
    let rows: Vec<FaiRow> = specs.iter().map(evaluate_spec).collect();
    let total_features = rows.len();
    let mut passed = 0_usize;
    let mut warned = 0_usize;
    let mut failed = 0_usize;
    let mut max_abs_dev = 0.0_f64;
    let mut sum_sq = 0.0_f64;
    for row in &rows {
        match row.verdict {
            FaiVerdict::Pass => passed += 1,
            FaiVerdict::Warn => warned += 1,
            FaiVerdict::Fail => failed += 1,
        }
        let abs_dev = row.deviation_mm.abs();
        if abs_dev > max_abs_dev {
            max_abs_dev = abs_dev;
        }
        sum_sq += row.deviation_mm * row.deviation_mm;
    }
    let rms_dev_mm = if total_features == 0 {
        0.0
    } else {
        let count_f = f64::from(u32::try_from(total_features).unwrap_or(u32::MAX));
        round6((sum_sq / count_f).sqrt())
    };
    let mut report = FaiReport {
        part_name: part_name.to_owned(),
        total_features,
        passed,
        warned,
        failed,
        overall_pass: failed == 0,
        max_abs_dev_mm: round6(max_abs_dev),
        rms_dev_mm,
        rows,
        markdown: String::new(),
    };
    report.markdown = render_markdown(&report);
    report
}

struct StepInfo {
    index: usize,
    diameter_mm: f64,
    length_mm: f64,
    bore_diameter_mm: Option<f64>,
}

struct BlockInfo {
    width_mm: f64,
    height_mm: f64,
    depth_mm: f64,
}

struct HoleInfo {
    index: usize,
    x_mm: f64,
    y_mm: f64,
    diameter_mm: f64,
}

fn push_spec(
    specs: &mut Vec<FaiFeatureSpec>,
    balloon: &mut u32,
    name: String,
    nominal_mm: f64,
    measured_mm: f64,
    tol_mm: f64,
) {
    specs.push(FaiFeatureSpec {
        balloon: *balloon,
        name,
        nominal_mm,
        lower_tol_mm: -tol_mm,
        upper_tol_mm: tol_mm,
        measured_mm,
    });
    *balloon = balloon.saturating_add(1);
}

fn collect_steps(scan: &ScanResult) -> Vec<StepInfo> {
    let mut steps = Vec::new();
    for feat in &scan.features {
        if let ScanFeature::TurnedStep {
            index,
            diameter_mm,
            length_mm,
            bore_diameter_mm,
        } = *feat
        {
            steps.push(StepInfo {
                index,
                diameter_mm,
                length_mm,
                bore_diameter_mm,
            });
        }
    }
    steps.sort_by_key(|s| s.index);
    steps
}

fn collect_block(scan: &ScanResult) -> Option<BlockInfo> {
    scan.features.iter().find_map(|feat| match *feat {
        ScanFeature::PrismaticBlock {
            width_mm,
            height_mm,
            depth_mm,
        } => Some(BlockInfo {
            width_mm,
            height_mm,
            depth_mm,
        }),
        _ => None,
    })
}

fn collect_holes(scan: &ScanResult) -> Vec<HoleInfo> {
    let mut holes = Vec::new();
    for feat in &scan.features {
        if let ScanFeature::ThroughHole {
            index,
            x_mm,
            y_mm,
            diameter_mm,
        } = *feat
        {
            holes.push(HoleInfo {
                index,
                x_mm,
                y_mm,
                diameter_mm,
            });
        }
    }
    holes.sort_by_key(|h| h.index);
    holes
}

fn compare_turned(
    scan: &ScanResult,
    nominal: &ScanResult,
    tol_mm: f64,
    specs: &mut Vec<FaiFeatureSpec>,
    balloon: &mut u32,
) {
    let nom_steps = collect_steps(nominal);
    let scan_steps = collect_steps(scan);
    let shared = nom_steps.len().min(scan_steps.len());
    for i in 0..shared {
        let (Some(nom), Some(meas)) = (nom_steps.get(i), scan_steps.get(i)) else {
            continue;
        };
        let n = nom.index;
        push_spec(
            specs,
            balloon,
            format!("step_{n}_od"),
            nom.diameter_mm,
            meas.diameter_mm,
            tol_mm,
        );
        push_spec(
            specs,
            balloon,
            format!("step_{n}_length"),
            nom.length_mm,
            meas.length_mm,
            tol_mm,
        );
        match (nom.bore_diameter_mm, meas.bore_diameter_mm) {
            (Some(nb), Some(mb)) => {
                push_spec(specs, balloon, format!("step_{n}_bore"), nb, mb, tol_mm);
            }
            (Some(nb), None) => {
                push_spec(specs, balloon, format!("step_{n}_bore"), nb, 0.0, tol_mm);
            }
            (None, Some(mb)) => {
                push_spec(specs, balloon, format!("step_{n}_bore"), 0.0, mb, tol_mm);
            }
            (None, None) => {}
        }
    }
    for nom in nom_steps.iter().skip(shared) {
        let n = nom.index;
        push_spec(
            specs,
            balloon,
            format!("step_{n}_od"),
            nom.diameter_mm,
            0.0,
            tol_mm,
        );
        push_spec(
            specs,
            balloon,
            format!("step_{n}_length"),
            nom.length_mm,
            0.0,
            tol_mm,
        );
        if let Some(nb) = nom.bore_diameter_mm {
            push_spec(specs, balloon, format!("step_{n}_bore"), nb, 0.0, tol_mm);
        }
    }
    for meas in scan_steps.iter().skip(shared) {
        let n = meas.index;
        push_spec(
            specs,
            balloon,
            format!("step_extra_{n}_od"),
            0.0,
            meas.diameter_mm,
            tol_mm,
        );
    }
}

fn compare_prismatic(
    scan: &ScanResult,
    nominal: &ScanResult,
    tol_mm: f64,
    specs: &mut Vec<FaiFeatureSpec>,
    balloon: &mut u32,
) {
    let nom_size = nominal.bounds.size();
    let scan_size = scan.bounds.size();
    let (nw, nh, nd) = match collect_block(nominal) {
        Some(b) => (b.width_mm, b.height_mm, b.depth_mm),
        None => (nom_size[0], nom_size[1], nom_size[2]),
    };
    let (mw, mh, md) = match collect_block(scan) {
        Some(b) => (b.width_mm, b.height_mm, b.depth_mm),
        None => (scan_size[0], scan_size[1], scan_size[2]),
    };
    push_spec(specs, balloon, "block_width".to_owned(), nw, mw, tol_mm);
    push_spec(specs, balloon, "block_height".to_owned(), nh, mh, tol_mm);
    push_spec(specs, balloon, "block_depth".to_owned(), nd, md, tol_mm);

    let nom_holes = collect_holes(nominal);
    let scan_holes = collect_holes(scan);
    let mut used = vec![false; scan_holes.len()];
    for nom in &nom_holes {
        let mut best: Option<(usize, f64)> = None;
        for (j, meas) in scan_holes.iter().enumerate() {
            if used.get(j).copied().unwrap_or(true) {
                continue;
            }
            let dist = (nom.x_mm - meas.x_mm).hypot(nom.y_mm - meas.y_mm);
            if best.is_none_or(|(_, best_d)| dist < best_d) {
                best = Some((j, dist));
            }
        }
        let n = nom.index;
        if let Some((j, _)) = best
            && let Some(meas) = scan_holes.get(j)
        {
            if let Some(flag) = used.get_mut(j) {
                *flag = true;
            }
            push_spec(
                specs,
                balloon,
                format!("hole_{n}_diameter"),
                nom.diameter_mm,
                meas.diameter_mm,
                tol_mm,
            );
            push_spec(
                specs,
                balloon,
                format!("hole_{n}_x"),
                nom.x_mm,
                meas.x_mm,
                tol_mm,
            );
            push_spec(
                specs,
                balloon,
                format!("hole_{n}_y"),
                nom.y_mm,
                meas.y_mm,
                tol_mm,
            );
        } else {
            push_spec(
                specs,
                balloon,
                format!("hole_{n}_diameter"),
                nom.diameter_mm,
                0.0,
                tol_mm,
            );
        }
    }
    for (j, meas) in scan_holes.iter().enumerate() {
        if !used.get(j).copied().unwrap_or(true) {
            push_spec(
                specs,
                balloon,
                format!("hole_extra_{}_diameter", meas.index),
                0.0,
                meas.diameter_mm,
                tol_mm,
            );
        }
    }
}

#[must_use]
pub fn inspect_scan_against_nominal(
    scan: &ScanResult,
    nominal: &ScanResult,
    default_tol_mm: f64,
) -> FaiReport {
    let tol_mm = if default_tol_mm.is_finite() {
        default_tol_mm.abs()
    } else {
        0.0
    };
    let mut specs = Vec::new();
    let mut balloon = 1_u32;
    match (scan.kind, nominal.kind) {
        (ScanKind::Turned, ScanKind::Turned) => {
            compare_turned(scan, nominal, tol_mm, &mut specs, &mut balloon);
        }
        (ScanKind::Prismatic, ScanKind::Prismatic) => {
            compare_prismatic(scan, nominal, tol_mm, &mut specs, &mut balloon);
        }
        _ => {
            let ns = nominal.bounds.size();
            let ms = scan.bounds.size();
            for (label, nom_v, meas_v) in [
                ("bounds_x", ns[0], ms[0]),
                ("bounds_y", ns[1], ms[1]),
                ("bounds_z", ns[2], ms[2]),
            ] {
                push_spec(
                    &mut specs,
                    &mut balloon,
                    label.to_owned(),
                    nom_v,
                    meas_v,
                    tol_mm,
                );
            }
        }
    }
    let part_name = format!("{}_fai", nominal.kind.as_str());
    inspect_features(&part_name, &specs)
}
