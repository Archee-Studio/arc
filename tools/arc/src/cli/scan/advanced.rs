use std::fmt::Write as _;
use std::path::Path;

use arc_scan::{
    AxialThreadFit, DetectedFillet, FaiReport, IcpOpts, IcpReport, InferredTolerance,
    LidarEnvelopeResult, RadialPeriodicFit, ScanAxis, ScanCloud, ScanFormat, ScanKind, ScanOpts,
    ScanResult, SheetMetalScan, SliceExport, SymmetryReport, Triangle, detect_axial_thread,
    detect_edge_fillets, detect_radial_periodic, export_slice, infer_scan_tolerances,
    inspect_scan_against_nominal, lift_point_cloud_envelope, lift_scan_bytes, lift_scan_file,
    lift_sheet_metal_scan, merge_registered_scans, parse_scan_file, reconstruct_symmetric_mesh,
};
use serde::Serialize;
use serde_json::Value;

use super::format::{load_mesh_tris, parse_axis};
use crate::Outcome;
use crate::body::form::forms;
use crate::folder::find;

#[derive(Clone, Copy)]
pub(super) enum OutputFormat {
    Text,
    Json,
}

#[derive(Serialize)]
struct IcpOutput {
    target: String,
    sources: Vec<String>,
    input_scans: usize,
    merged_triangles: usize,
    registrations: Vec<IcpReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    out: Option<String>,
}

#[derive(Serialize)]
struct RepairSymOutput {
    file: String,
    tol_mm: f64,
    input_triangles: usize,
    repaired_triangles: usize,
    symmetry: SymmetryReport,
    #[serde(skip_serializing_if = "Option::is_none")]
    out: Option<String>,
    arcl: String,
}

#[derive(Serialize)]
struct IntentReport {
    file: String,
    kind: ScanKind,
    fillets: Vec<DetectedFillet>,
    radial_periodic: Option<RadialPeriodicFit>,
    axial_thread: Option<AxialThreadFit>,
    sheet_metal: Option<SheetMetalScan>,
    tolerances: Vec<InferredTolerance>,
}

#[expect(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "binary STL stores IEEE-754 f32 coordinates"
)]
fn f64_to_f32_le(value: f64) -> [u8; 4] {
    (value as f32).to_le_bytes()
}

pub(super) fn encode_binary_stl(tris: &[Triangle]) -> Result<Vec<u8>, String> {
    let count = u32::try_from(tris.len())
        .map_err(|_err| format!("too many triangles for binary STL: {}\n", tris.len()))?;
    let mut bytes = Vec::with_capacity(84 + tris.len().saturating_mul(50));
    bytes.extend_from_slice(&[0_u8; 80]);
    bytes.extend_from_slice(&count.to_le_bytes());
    for tri in tris {
        for c in tri.normal {
            bytes.extend_from_slice(&f64_to_f32_le(c));
        }
        for pt in tri.v {
            for c in pt {
                bytes.extend_from_slice(&f64_to_f32_le(c));
            }
        }
        bytes.extend_from_slice(&0_u16.to_le_bytes());
    }
    Ok(bytes)
}

fn file_stem_str(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("scan_part")
        .to_owned()
}

fn lift_nominal_source(path: &str, opts: &ScanOpts) -> Result<ScanResult, String> {
    let is_arcl = Path::new(path)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("arcl"));
    if is_arcl {
        let (design, bodies) = find::sheet_with(path, None, None)?;
        let built = forms(&design, &bodies).map_err(|fault| {
            format!(
                "{}: {}\n    fix: {}\n",
                fault.path, fault.message, fault.fix
            )
        })?;
        let skins = built.skins(&bodies).map_err(|err| format!("{err}\n"))?;
        let stl_bytes = arc_mesh::stl(&skins);
        lift_scan_bytes(&stl_bytes, ScanFormat::Stl, opts).map_err(|err| format!("{path}: {err}\n"))
    } else {
        lift_scan_file(Path::new(path), opts).map_err(|err| format!("{path}: {err}\n"))
    }
}

fn best_radial_periodic(tris: &[Triangle]) -> Option<RadialPeriodicFit> {
    [ScanAxis::Z, ScanAxis::X, ScanAxis::Y]
        .into_iter()
        .filter_map(|axis| detect_radial_periodic(tris, axis))
        .max_by(|a, b| a.confidence.total_cmp(&b.confidence))
}

fn best_axial_thread(tris: &[Triangle]) -> Option<AxialThreadFit> {
    [ScanAxis::Z, ScanAxis::X, ScanAxis::Y]
        .into_iter()
        .filter_map(|axis| detect_axial_thread(tris, axis))
        .max_by(|a, b| a.confidence.total_cmp(&b.confidence))
}

pub(super) fn run_icp(
    target: &str,
    sources: &[String],
    out: Option<&str>,
    fmt: OutputFormat,
) -> Outcome {
    let mut scans = Vec::with_capacity(1 + sources.len());
    scans.push(load_mesh_tris(target)?);
    for src in sources {
        scans.push(load_mesh_tris(src)?);
    }
    let (merged, registrations) = merge_registered_scans(&scans, &IcpOpts::default())
        .map_err(|err| format!("icp: {err}\n"))?;
    if let Some(dest) = out {
        let is_arcl = Path::new(dest)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("arcl"));
        let stl_bytes = encode_binary_stl(&merged)?;
        if is_arcl {
            let lifted = lift_scan_bytes(&stl_bytes, ScanFormat::Stl, &ScanOpts::default())
                .map_err(|err| format!("icp lift: {err}\n"))?;
            arc_syntax::keep(dest, lifted.arcl.as_bytes())
                .map_err(|err| format!("{dest} cannot be written: {err}\n"))?;
        } else {
            arc_syntax::keep(dest, &stl_bytes)
                .map_err(|err| format!("{dest} cannot be written: {err}\n"))?;
        }
    }
    let payload = IcpOutput {
        target: target.to_owned(),
        sources: sources.to_vec(),
        input_scans: scans.len(),
        merged_triangles: merged.len(),
        registrations,
        out: out.map(str::to_owned),
    };
    if matches!(fmt, OutputFormat::Json) {
        let encoded = serde_json::to_string_pretty(&payload).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{encoded}\n"), true));
    }
    let mut text = format!(
        "icp: merged {} scans into {} triangles\n",
        payload.input_scans, payload.merged_triangles
    );
    for (idx, reg) in payload.registrations.iter().enumerate() {
        let _w = writeln!(
            text,
            "  scan {}: rms={:.4} mm, inliers={:.1}%, converged={} ({} iters)",
            idx + 2,
            reg.rms_error_mm,
            reg.inlier_ratio * 100.0,
            reg.converged,
            reg.iterations
        );
    }
    if let Some(dest) = out {
        let _w = writeln!(text, "out: {dest}");
    }
    Ok((text, true))
}

pub(super) fn run_repair_sym(
    file: &str,
    tol: f64,
    out: Option<&str>,
    fmt: OutputFormat,
) -> Outcome {
    let tris = load_mesh_tris(file)?;
    let (repaired, symmetry) = reconstruct_symmetric_mesh(&tris, tol);
    let stl_bytes = encode_binary_stl(&repaired)?;
    let opts = ScanOpts {
        part_name: Some(file_stem_str(file)),
        ..ScanOpts::default()
    };
    let lifted = lift_scan_bytes(&stl_bytes, ScanFormat::Stl, &opts)
        .map_err(|err| format!("{file}: {err}\n"))?;
    if let Some(dest) = out {
        arc_syntax::keep(dest, lifted.arcl.as_bytes())
            .map_err(|err| format!("{dest} cannot be written: {err}\n"))?;
    }
    let payload = RepairSymOutput {
        file: file.to_owned(),
        tol_mm: tol,
        input_triangles: tris.len(),
        repaired_triangles: repaired.len(),
        symmetry,
        out: out.map(str::to_owned),
        arcl: lifted.arcl,
    };
    if matches!(fmt, OutputFormat::Json) {
        let encoded = serde_json::to_string_pretty(&payload).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{encoded}\n"), true));
    }
    let mut text = format!(
        "repair-sym ({file}): {} -> {} triangles, score={:.3}, added={}, damage_zones={}\n",
        payload.input_triangles,
        payload.repaired_triangles,
        payload.symmetry.symmetry_score,
        payload.symmetry.repaired_triangles,
        payload.symmetry.damage_zones.len()
    );
    if let Some(dest) = out {
        let _w = writeln!(text, "out: {dest}");
    }
    Ok((text, true))
}

pub(super) fn run_intent(file: &str, fmt: OutputFormat) -> Outcome {
    let tris = load_mesh_tris(file)?;
    let stem = file_stem_str(file);
    let fillets = detect_edge_fillets(&tris);
    let radial_periodic = best_radial_periodic(&tris);
    let axial_thread = best_axial_thread(&tris);
    let sheet_metal = lift_sheet_metal_scan(&tris, Some(&stem));
    let scan_res = lift_scan_file(Path::new(file), &ScanOpts::default())
        .map_err(|err| format!("{file}: {err}\n"))?;
    let tolerances = infer_scan_tolerances(&scan_res);
    let payload = IntentReport {
        file: file.to_owned(),
        kind: scan_res.kind,
        fillets,
        radial_periodic,
        axial_thread,
        sheet_metal,
        tolerances,
    };
    if matches!(fmt, OutputFormat::Json) {
        let encoded = serde_json::to_string_pretty(&payload).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{encoded}\n"), true));
    }
    let mut text = format!(
        "intent ({file}): kind={}, fillets={}, tolerances={}\n",
        payload.kind.as_str(),
        payload.fillets.len(),
        payload.tolerances.len()
    );
    if let Some(rp) = &payload.radial_periodic {
        let _w = writeln!(
            text,
            "  radial periodic: {} teeth, module={:.2} mm, od={:.2} mm (conf={:.2})",
            rp.tooth_count, rp.module_mm, rp.outer_d_mm, rp.confidence
        );
    }
    if let Some(th) = &payload.axial_thread {
        let _w = writeln!(
            text,
            "  axial thread: {} (pitch={:.2} mm, major={:.2} mm, conf={:.2})",
            th.iso_designation, th.pitch_mm, th.major_d_mm, th.confidence
        );
    }
    if let Some(sm) = &payload.sheet_metal {
        let _w = writeln!(
            text,
            "  sheet metal: t={:.2} mm, {} bends, flat={:.2} mm",
            sm.thickness_mm,
            sm.bends.len(),
            sm.flat_length_mm
        );
    }
    Ok((text, true))
}

pub(super) fn run_slice_dxf(
    file: &str,
    axis_raw: &str,
    at: f64,
    dxf_out: Option<&str>,
    svg_out: Option<&str>,
    fmt: OutputFormat,
) -> Outcome {
    let axis = parse_axis(axis_raw)?;
    let tris = load_mesh_tris(file)?;
    let exported: SliceExport =
        export_slice(&tris, axis, at).map_err(|err| format!("{file}: {err}\n"))?;
    if let Some(path) = dxf_out {
        arc_syntax::keep(path, exported.dxf.as_bytes())
            .map_err(|err| format!("{path} cannot be written: {err}\n"))?;
    }
    if let Some(path) = svg_out {
        arc_syntax::keep(path, exported.svg.as_bytes())
            .map_err(|err| format!("{path} cannot be written: {err}\n"))?;
    }
    if matches!(fmt, OutputFormat::Json) {
        let encoded = serde_json::to_string_pretty(&exported).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{encoded}\n"), true));
    }
    let mut text = format!(
        "slice-dxf ({file}): {}={at:.2} mm, {} contours\n",
        axis.as_str(),
        exported.contours.len()
    );
    if let Some(path) = dxf_out {
        let _w = writeln!(text, "dxf: {path}");
    }
    if let Some(path) = svg_out {
        let _w = writeln!(text, "svg: {path}");
    }
    Ok((text, true))
}

pub(super) fn run_fai(
    scan: &str,
    nominal: &str,
    tol: f64,
    out: Option<&str>,
    fmt: OutputFormat,
) -> Outcome {
    let opts = ScanOpts::default();
    let scan_res =
        lift_scan_file(Path::new(scan), &opts).map_err(|err| format!("{scan}: {err}\n"))?;
    let nominal_res = lift_nominal_source(nominal, &opts)?;
    let report: FaiReport = inspect_scan_against_nominal(&scan_res, &nominal_res, tol);
    if let Some(path) = out {
        arc_syntax::keep(path, report.markdown.as_bytes())
            .map_err(|err| format!("{path} cannot be written: {err}\n"))?;
    }
    if matches!(fmt, OutputFormat::Json) {
        let encoded = serde_json::to_string_pretty(&report).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{encoded}\n"), report.overall_pass));
    }
    let verdict = if report.overall_pass { "pass" } else { "fail" };
    let mut text = format!(
        "fai ({verdict}): {}/{} passed ({} warned, {} failed), max_dev={:.3} mm, rms={:.3} mm\n",
        report.passed,
        report.total_features,
        report.warned,
        report.failed,
        report.max_abs_dev_mm,
        report.rms_dev_mm
    );
    if let Some(path) = out {
        let _w = writeln!(text, "out: {path}");
    }
    Ok((text, report.overall_pass))
}

pub(super) fn run_lidar(file: &str, voxel: f64, out: Option<&str>, fmt: OutputFormat) -> Outcome {
    let stem = file_stem_str(file);
    let (_fmt, cloud) =
        parse_scan_file(Path::new(file)).map_err(|err| format!("{file}: {err}\n"))?;
    let pts: Vec<[f64; 3]> = match cloud {
        ScanCloud::Points(pts) => pts,
        ScanCloud::Mesh(tris) => tris.into_iter().flat_map(|t| t.v).collect(),
    };
    let result: LidarEnvelopeResult =
        lift_point_cloud_envelope(&pts, voxel, &stem).map_err(|err| format!("{file}: {err}\n"))?;
    if let Some(path) = out {
        arc_syntax::keep(path, result.arcl.as_bytes())
            .map_err(|err| format!("{path} cannot be written: {err}\n"))?;
    }
    if matches!(fmt, OutputFormat::Json) {
        let encoded = serde_json::to_string_pretty(&result).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{encoded}\n"), true));
    }
    let mut text = format!(
        "lidar ({file}): {} -> {} pts (voxel={:.1} mm), {} planes, {} members\n",
        result.input_points,
        result.downsampled_points,
        result.voxel_mm,
        result.planes.len(),
        result.members.len()
    );
    if let Some(path) = out {
        let _w = writeln!(text, "out: {path}");
    }
    Ok((text, true))
}

pub(in crate::cli) fn mcp_intent(args: &Value) -> Result<Outcome, String> {
    let Some(file) = args.get("file").and_then(Value::as_str) else {
        return Err("missing required parameter `file`".to_owned());
    };
    let json = args.get("json").and_then(Value::as_bool).unwrap_or(true);
    let fmt = if json {
        OutputFormat::Json
    } else {
        OutputFormat::Text
    };
    Ok(run_intent(file, fmt))
}

pub(in crate::cli) fn mcp_fai(args: &Value) -> Result<Outcome, String> {
    let Some(scan) = args.get("scan").and_then(Value::as_str) else {
        return Err("missing required parameter `scan`".to_owned());
    };
    let Some(nominal) = args.get("nominal").and_then(Value::as_str) else {
        return Err("missing required parameter `nominal`".to_owned());
    };
    let tol = args.get("tol").and_then(Value::as_f64).unwrap_or(0.25);
    let out = args.get("out").and_then(Value::as_str);
    let json = args.get("json").and_then(Value::as_bool).unwrap_or(true);
    let fmt = if json {
        OutputFormat::Json
    } else {
        OutputFormat::Text
    };
    Ok(run_fai(scan, nominal, tol, out, fmt))
}
