mod align;
mod analyze;
mod cloud;
mod contour2d;
#[cfg(test)]
#[path = "scan/contour_lidar.test.rs"]
mod contour_lidar_tests;
mod datum;
mod deviation;
mod emit;
mod fai;
#[cfg(test)]
#[path = "scan/fai_tol.test.rs"]
mod fai_tol_tests;
mod fillet;
mod fillet_math;
mod formats;
mod health;
mod icp;
#[cfg(test)]
#[path = "scan/icp_sym.test.rs"]
mod icp_sym_tests;
mod intent;
#[cfg(test)]
#[path = "scan/intent_deep.test.rs"]
mod intent_deep_tests;
mod lidar_bridge;
mod loft;
#[cfg(test)]
#[path = "scan/loft_datum.test.rs"]
mod loft_datum_tests;
mod parse;
mod periodic;
mod ply;
mod preprocess;
#[cfg(test)]
#[path = "scan/preprocess_seg.test.rs"]
mod preprocess_seg_tests;
mod prismatic;
mod residual;
mod ruler;
mod segment;
mod sheet_scan;
mod slice_export;
mod symmetry;
#[cfg(test)]
#[path = "scan.test.rs"]
mod tests;
#[cfg(test)]
#[path = "scan_v2.test.rs"]
mod tests_v2;
mod tol_infer;
mod turned;

pub use contour2d::{
    CalibratedContourInput, CalibratedContourResult, ContourCircle, ContourSlot,
    calibrate_px_per_mm, lift_calibrated_contour, simplify_loop,
};
pub use datum::{DatumFrame, DatumPlane, extract_datum_frame};
pub use fai::{
    FaiFeatureSpec, FaiReport, FaiRow, FaiVerdict, inspect_features, inspect_scan_against_nominal,
};
pub use fillet::{DetectedFillet, detect_edge_fillets};
pub use lidar_bridge::{
    LidarBox, LidarEnvelopeResult, LidarPlane, LidarPlaneRole, lift_point_cloud_envelope,
    voxel_downsample,
};
pub use loft::{LoftLiftReport, LoftStation, ScanMesh, lift_freeform_loft};
pub use periodic::{
    AxialThreadFit, RadialPeriodicFit, detect_axial_thread, detect_radial_periodic,
};
pub use preprocess::{MeshPreprocessReport, PreprocessOptions, preprocess_scan_mesh};
pub use segment::{
    AssemblyScanResult, MatingPair, MatingRelation, SegmentedPart, segment_assembly_scan,
};
pub use sheet_scan::{SheetBendScan, SheetMetalScan, lift_sheet_metal_scan};
pub use slice_export::{SliceContour, SliceExport, export_slice};
pub use tol_infer::{FeatureRole, InferredTolerance, infer_scan_tolerances};

use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use align::{AlignmentInfo, CaliperSpec, PreprocessReport};
pub use deviation::{DeviationReport, compute_deviation};
pub use formats::{ScanCloud, ScanFormat, parse_scan_bytes, parse_scan_file};
pub use health::{MeshHealth, check_mesh_health, split_shells};
pub use icp::{IcpOpts, IcpReport, RigidTransform, merge_registered_scans, register_scans};
pub use intent::{ChamferEnd, CounterboreSpec, EndChamfer, NominalSnap, PatternSpec};
pub use ruler::{
    DetectedPlane, HolePairDistance, HoleReport, RayHit, SliceCircleFit, SliceReport, probe_holes,
    probe_planes, probe_ray, probe_slice,
};
pub use symmetry::{DamageZone, SymmetryKind, SymmetryReport, reconstruct_symmetric_mesh};

use align::{PreprocessConfig, preprocess_cloud};
use intent::{
    SnapMode, detect_counterbores, detect_end_chamfers, detect_hole_patterns, snap_nominal,
};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Triangle {
    pub normal: [f64; 3],
    pub v: [[f64; 3]; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanAxis {
    X,
    Y,
    Z,
}

impl ScanAxis {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanKind {
    Turned,
    Prismatic,
}

impl ScanKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Turned => "turned",
            Self::Prismatic => "prismatic",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScanBounds {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl ScanBounds {
    #[must_use]
    pub fn size(self) -> [f64; 3] {
        [
            self.max[0] - self.min[0],
            self.max[1] - self.min[1],
            self.max[2] - self.min[2],
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScanStep {
    pub diameter_mm: f64,
    pub length_mm: f64,
    pub bore_diameter_mm: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScanHole {
    pub x_mm: f64,
    pub y_mm: f64,
    pub diameter_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ScanFeature {
    TurnedStep {
        index: usize,
        diameter_mm: f64,
        length_mm: f64,
        bore_diameter_mm: Option<f64>,
    },
    PrismaticBlock {
        width_mm: f64,
        height_mm: f64,
        depth_mm: f64,
    },
    ThroughHole {
        index: usize,
        x_mm: f64,
        y_mm: f64,
        diameter_mm: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScanOpts {
    pub part_name: Option<String>,
    pub auto_align: bool,
    pub denoise: bool,
    pub caliper_scale: Option<CaliperSpec>,
    pub snap_tol_mm: f64,
}

impl Default for ScanOpts {
    fn default() -> Self {
        Self {
            part_name: None,
            auto_align: false,
            denoise: true,
            caliper_scale: None,
            snap_tol_mm: 0.25,
        }
    }
}

const fn default_scale() -> f64 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScanResult {
    pub kind: ScanKind,
    pub axis: ScanAxis,
    pub bounds: ScanBounds,
    pub centroid: [f64; 3],
    pub triangle_count: usize,
    pub feature_count: usize,
    pub rms_error_mm: f64,
    pub max_error_mm: f64,
    pub features: Vec<ScanFeature>,
    pub arcl: String,
    #[serde(default)]
    pub format: ScanFormat,
    #[serde(default)]
    pub alignment: Option<AlignmentInfo>,
    #[serde(default = "default_scale")]
    pub scale_factor: f64,
    #[serde(default)]
    pub outliers_removed: usize,
    #[serde(default)]
    pub snaps: Vec<NominalSnap>,
    #[serde(default)]
    pub patterns: Vec<PatternSpec>,
    #[serde(default)]
    pub counterbores: Vec<CounterboreSpec>,
    #[serde(default)]
    pub chamfers: Vec<EndChamfer>,
}

impl ScanResult {
    #[must_use]
    pub fn summary(&self) -> String {
        let mut out = String::new();
        let size = self.bounds.size();
        let _w = writeln!(
            out,
            "scan: {} ({}) along {} axis ({} triangles, {} features)",
            self.kind.as_str(),
            self.format.as_str(),
            self.axis.as_str(),
            self.triangle_count,
            self.feature_count
        );
        let _w = writeln!(
            out,
            "bounds: {:.2} x {:.2} x {:.2} mm",
            size[0], size[1], size[2]
        );
        let _w = writeln!(
            out,
            "fit: rms {:.3} mm, max {:.3} mm",
            self.rms_error_mm, self.max_error_mm
        );
        if let Some(al) = self.alignment
            && al.applied
        {
            let _w = writeln!(out, "align: pca tilt {:.2} deg", al.tilt_deg);
        }
        if (self.scale_factor - 1.0).abs() > 1e-4 {
            let _w = writeln!(out, "caliper: scale {:.5}x", self.scale_factor);
        }
        if self.outliers_removed > 0 {
            let _w = writeln!(out, "denoise: removed {} outliers", self.outliers_removed);
        }
        if !self.snaps.is_empty() {
            let _w = writeln!(out, "intent: {} nominal snaps", self.snaps.len());
        }
        if !self.patterns.is_empty() {
            let _w = writeln!(out, "patterns: {} detected", self.patterns.len());
        }
        if !self.counterbores.is_empty() {
            let _w = writeln!(out, "counterbores: {} detected", self.counterbores.len());
        }
        if !self.chamfers.is_empty() {
            let _w = writeln!(out, "chamfers: {} detected", self.chamfers.len());
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ScanError {
    #[error("scan input is empty")]
    Empty,
    #[error("scan mesh contains no triangles or points")]
    EmptyMesh,
    #[error("scan mesh contains non-finite coordinates")]
    NonFiniteCoordinate,
    #[error("scan element count {count} exceeds limit {limit}")]
    TooManyTriangles { count: usize, limit: usize },
    #[error("invalid scan format: {0}")]
    InvalidFormat(String),
    #[error("cannot read scan file: {0}")]
    Io(String),
}

pub fn parse_stl_bytes(bytes: &[u8]) -> Result<Vec<Triangle>, ScanError> {
    parse::parse_stl(bytes)
}

fn apply_nominal_snapping(
    analysis: &mut analyze::Analysis,
    tol_mm: f64,
    snaps: &mut Vec<NominalSnap>,
) {
    if tol_mm <= 0.0 {
        return;
    }
    match analysis.kind {
        ScanKind::Turned => {
            for (idx, step) in analysis.steps.iter_mut().enumerate() {
                let n = idx + 1;
                step.diameter_mm = snap_nominal(
                    step.diameter_mm,
                    tol_mm,
                    SnapMode::GeneralDimension,
                    &format!("step{n}.diameter_mm"),
                    snaps,
                );
                step.length_mm = snap_nominal(
                    step.length_mm,
                    tol_mm,
                    SnapMode::GeneralDimension,
                    &format!("step{n}.length_mm"),
                    snaps,
                );
                if let Some(bore) = step.bore_diameter_mm {
                    step.bore_diameter_mm = Some(snap_nominal(
                        bore,
                        tol_mm,
                        SnapMode::HoleDiameter,
                        &format!("step{n}.bore_diameter_mm"),
                        snaps,
                    ));
                }
            }
        }
        ScanKind::Prismatic => {
            if let Some(w) = analysis.width_mm {
                analysis.width_mm = Some(snap_nominal(
                    w,
                    tol_mm,
                    SnapMode::GeneralDimension,
                    "width_mm",
                    snaps,
                ));
            }
            if let Some(h) = analysis.height_mm {
                analysis.height_mm = Some(snap_nominal(
                    h,
                    tol_mm,
                    SnapMode::GeneralDimension,
                    "height_mm",
                    snaps,
                ));
            }
            if let Some(d) = analysis.depth_mm {
                analysis.depth_mm = Some(snap_nominal(
                    d,
                    tol_mm,
                    SnapMode::GeneralDimension,
                    "depth_mm",
                    snaps,
                ));
            }
            for (idx, hole) in analysis.holes.iter_mut().enumerate() {
                let n = idx + 1;
                hole.diameter_mm = snap_nominal(
                    hole.diameter_mm,
                    tol_mm,
                    SnapMode::HoleDiameter,
                    &format!("hole{n}.diameter_mm"),
                    snaps,
                );
                hole.x_mm = snap_nominal(
                    hole.x_mm,
                    tol_mm,
                    SnapMode::GeneralDimension,
                    &format!("hole{n}.x_mm"),
                    snaps,
                );
                hole.y_mm = snap_nominal(
                    hole.y_mm,
                    tol_mm,
                    SnapMode::GeneralDimension,
                    &format!("hole{n}.y_mm"),
                    snaps,
                );
            }
        }
    }
}

fn snap_patterns(patterns: &mut [PatternSpec], tol_mm: f64, snaps: &mut Vec<NominalSnap>) {
    if tol_mm <= 0.0 {
        return;
    }
    for (idx, pat) in patterns.iter_mut().enumerate() {
        let n = idx + 1;
        match pat {
            PatternSpec::Circular {
                pcd_mm, hole_d_mm, ..
            } => {
                *pcd_mm = snap_nominal(
                    *pcd_mm,
                    tol_mm,
                    SnapMode::GeneralDimension,
                    &format!("pattern{n}.pcd_mm"),
                    snaps,
                );
                *hole_d_mm = snap_nominal(
                    *hole_d_mm,
                    tol_mm,
                    SnapMode::HoleDiameter,
                    &format!("pattern{n}.hole_d_mm"),
                    snaps,
                );
            }
            PatternSpec::Grid {
                dx_mm,
                dy_mm,
                hole_d_mm,
                ..
            } => {
                if *dx_mm > 0.0 {
                    *dx_mm = snap_nominal(
                        *dx_mm,
                        tol_mm,
                        SnapMode::GeneralDimension,
                        &format!("pattern{n}.dx_mm"),
                        snaps,
                    );
                }
                if *dy_mm > 0.0 {
                    *dy_mm = snap_nominal(
                        *dy_mm,
                        tol_mm,
                        SnapMode::GeneralDimension,
                        &format!("pattern{n}.dy_mm"),
                        snaps,
                    );
                }
                *hole_d_mm = snap_nominal(
                    *hole_d_mm,
                    tol_mm,
                    SnapMode::HoleDiameter,
                    &format!("pattern{n}.hole_d_mm"),
                    snaps,
                );
            }
        }
    }
}

pub fn lift_scan_bytes(
    bytes: &[u8],
    format: ScanFormat,
    opts: &ScanOpts,
) -> Result<ScanResult, ScanError> {
    let raw_cloud = parse_scan_bytes(bytes, format)?;
    let (cloud, pre) = preprocess_cloud(
        raw_cloud,
        PreprocessConfig {
            denoise: opts.denoise,
            auto_align: opts.auto_align,
            caliper: opts.caliper_scale,
        },
    );
    let triangle_count = cloud.triangle_count();
    let mut analysis = match &cloud {
        ScanCloud::Mesh(tris) => analyze::analyze_mesh(tris)?,
        ScanCloud::Points(pts) => cloud::analyze_points(pts)?,
    };
    let mut snaps = Vec::new();
    apply_nominal_snapping(&mut analysis, opts.snap_tol_mm, &mut snaps);
    let mut patterns = match analysis.kind {
        ScanKind::Prismatic => detect_hole_patterns(&analysis.holes, opts.snap_tol_mm.max(0.25)),
        ScanKind::Turned => Vec::new(),
    };
    snap_patterns(&mut patterns, opts.snap_tol_mm, &mut snaps);
    let mut counterbores = match (&cloud, analysis.kind) {
        (ScanCloud::Mesh(tris), ScanKind::Prismatic) => {
            detect_counterbores(tris, &analysis.bounds, analysis.axis, &analysis.holes)
        }
        _ => Vec::new(),
    };
    for (idx, cb) in counterbores.iter_mut().enumerate() {
        let n = idx + 1;
        cb.head_d_mm = snap_nominal(
            cb.head_d_mm,
            opts.snap_tol_mm,
            SnapMode::HoleDiameter,
            &format!("counterbore{n}.head_d_mm"),
            &mut snaps,
        );
        cb.head_depth_mm = snap_nominal(
            cb.head_depth_mm,
            opts.snap_tol_mm,
            SnapMode::GeneralDimension,
            &format!("counterbore{n}.head_depth_mm"),
            &mut snaps,
        );
    }
    let mut chamfers = match (&cloud, analysis.kind) {
        (ScanCloud::Mesh(tris), ScanKind::Turned) => {
            detect_end_chamfers(tris, &analysis.bounds, analysis.axis, &analysis.raw_steps)
        }
        _ => Vec::new(),
    };
    for (idx, ch) in chamfers.iter_mut().enumerate() {
        let n = idx + 1;
        ch.size_mm = snap_nominal(
            ch.size_mm,
            opts.snap_tol_mm,
            SnapMode::GeneralDimension,
            &format!("chamfer{n}.size_mm"),
            &mut snaps,
        );
    }
    let name = opts.part_name.as_deref().unwrap_or("scanned_part");
    let arcl = emit::emit_arcl(name, &analysis, &patterns, &counterbores, &chamfers);
    let mut features = Vec::new();
    match analysis.kind {
        ScanKind::Turned => {
            for (idx, step) in analysis.steps.iter().enumerate() {
                features.push(ScanFeature::TurnedStep {
                    index: idx + 1,
                    diameter_mm: step.diameter_mm,
                    length_mm: step.length_mm,
                    bore_diameter_mm: step.bore_diameter_mm,
                });
            }
        }
        ScanKind::Prismatic => {
            features.push(ScanFeature::PrismaticBlock {
                width_mm: analysis.width_mm.unwrap_or(0.0),
                height_mm: analysis.height_mm.unwrap_or(0.0),
                depth_mm: analysis.depth_mm.unwrap_or(0.0),
            });
            for (idx, hole) in analysis.holes.iter().enumerate() {
                features.push(ScanFeature::ThroughHole {
                    index: idx + 1,
                    x_mm: hole.x_mm,
                    y_mm: hole.y_mm,
                    diameter_mm: hole.diameter_mm,
                });
            }
        }
    }
    let feature_count = features.len();
    let alignment = opts.auto_align.then_some(pre.alignment);
    Ok(ScanResult {
        kind: analysis.kind,
        axis: analysis.axis,
        bounds: analysis.bounds,
        centroid: analysis.centroid,
        triangle_count,
        feature_count,
        rms_error_mm: analysis.rms_error_mm,
        max_error_mm: analysis.max_error_mm,
        features,
        arcl,
        format,
        alignment,
        scale_factor: pre.scale_factor,
        outliers_removed: pre.outliers_removed,
        snaps,
        patterns,
        counterbores,
        chamfers,
    })
}

pub fn lift_scan_file(path: &Path, opts: &ScanOpts) -> Result<ScanResult, ScanError> {
    let format = ScanFormat::from_path(path).ok_or_else(|| {
        ScanError::InvalidFormat(format!(
            "unsupported scan file extension for `{}` (expected .stl, .obj, .ply, or .xyz)",
            path.display()
        ))
    })?;
    let bytes = std::fs::read(path).map_err(|err| ScanError::Io(err.to_string()))?;
    let mut resolved = opts.clone();
    if resolved.part_name.is_none() {
        resolved.part_name = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned);
    }
    lift_scan_bytes(&bytes, format, &resolved)
}

pub fn lift_stl_bytes(bytes: &[u8], part_name: Option<&str>) -> Result<ScanResult, ScanError> {
    let opts = ScanOpts {
        part_name: part_name.map(str::to_owned),
        ..ScanOpts::default()
    };
    lift_scan_bytes(bytes, ScanFormat::Stl, &opts)
}

pub fn lift_stl_file(path: &Path) -> Result<ScanResult, ScanError> {
    lift_scan_file(path, &ScanOpts::default())
}
