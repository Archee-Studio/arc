use std::fmt::Write as _;

use arc_scan::{
    AssemblyScanResult, DatumFrame, LoftLiftReport, MeshPreprocessReport, PreprocessOptions,
    ScanMesh, extract_datum_frame, lift_freeform_loft, preprocess_scan_mesh, segment_assembly_scan,
};
use serde::Serialize;
use serde_json::Value;

use super::advanced::{OutputFormat, encode_binary_stl};
use super::format::load_mesh_tris;
use crate::Outcome;

#[derive(Serialize)]
struct CleanOutput {
    file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    out: Option<String>,
    report: MeshPreprocessReport,
}

pub(super) struct CleanRequest<'a> {
    pub(super) file: &'a str,
    pub(super) voxel: f64,
    pub(super) smooth: usize,
    pub(super) fill_holes: bool,
    pub(super) out: Option<&'a str>,
    pub(super) json: bool,
}

pub(super) fn run_clean(req: &CleanRequest<'_>) -> Outcome {
    let tris = load_mesh_tris(req.file)?;
    let opts = PreprocessOptions {
        voxel_mm: req.voxel,
        smooth_iters: req.smooth,
        fill_holes: req.fill_holes,
        ..PreprocessOptions::default()
    };
    let (cleaned, report) = preprocess_scan_mesh(&tris, &opts);
    if let Some(dest) = req.out {
        let stl_bytes = encode_binary_stl(&cleaned)?;
        arc_syntax::keep(dest, &stl_bytes)
            .map_err(|err| format!("{dest} cannot be written: {err}\n"))?;
    }
    let payload = CleanOutput {
        file: req.file.to_owned(),
        out: req.out.map(str::to_owned),
        report,
    };
    if req.json {
        let encoded = serde_json::to_string_pretty(&payload).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{encoded}\n"), true));
    }
    let mut text = format!(
        "clean ({}): {} -> {} tris, degenerate={}, noise_components={}, holes_filled={}, watertight={}\n",
        req.file,
        report.input_tris,
        report.output_tris,
        report.removed_degenerate,
        report.removed_noise_components,
        report.holes_filled,
        report.watertight_after
    );
    if let Some(dest) = req.out {
        let _w = writeln!(text, "out: {dest}");
    }
    Ok((text, true))
}

pub(super) fn run_segment(file: &str, tol: f64, out: Option<&str>, fmt: OutputFormat) -> Outcome {
    let tris = load_mesh_tris(file)?;
    let result: AssemblyScanResult = segment_assembly_scan(&tris, tol);
    if let Some(dest) = out {
        arc_syntax::keep(dest, result.assembly_arcl.as_bytes())
            .map_err(|err| format!("{dest} cannot be written: {err}\n"))?;
    }
    if matches!(fmt, OutputFormat::Json) {
        let encoded = serde_json::to_string_pretty(&result).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{encoded}\n"), true));
    }
    let mut text = format!(
        "segment ({file}): {} parts, {} mates\n",
        result.parts.len(),
        result.mates.len()
    );
    for part in &result.parts {
        let _w = writeln!(
            text,
            "  part {}: {} ({} tris, centroid=({:.2}, {:.2}, {:.2}))",
            part.id + 1,
            part.name,
            part.tris,
            part.centroid[0],
            part.centroid[1],
            part.centroid[2]
        );
    }
    if let Some(dest) = out {
        let _w = writeln!(text, "out: {dest}");
    }
    Ok((text, true))
}

pub(super) fn run_loft(
    file: &str,
    stations: usize,
    tol: f64,
    out: Option<&str>,
    fmt: OutputFormat,
) -> Outcome {
    let tris = load_mesh_tris(file)?;
    let mesh = ScanMesh::new(tris);
    let report: LoftLiftReport = lift_freeform_loft(&mesh, stations, tol);
    if let Some(dest) = out {
        arc_syntax::keep(dest, report.arcl.as_bytes())
            .map_err(|err| format!("{dest} cannot be written: {err}\n"))?;
    }
    if matches!(fmt, OutputFormat::Json) {
        let encoded = serde_json::to_string_pretty(&report).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{encoded}\n"), true));
    }
    let axis_name = match report.axis {
        0 => "x",
        1 => "y",
        _ => "z",
    };
    let mut text = format!(
        "loft ({file}): axis={axis_name}, {} stations, rms={:.3} mm, max={:.3} mm\n",
        report.stations.len(),
        report.rms_error_mm,
        report.max_error_mm
    );
    if let Some(dest) = out {
        let _w = writeln!(text, "out: {dest}");
    }
    Ok((text, true))
}

pub(super) fn run_datum(file: &str, fmt: OutputFormat) -> Outcome {
    let tris = load_mesh_tris(file)?;
    let mesh = ScanMesh::new(tris);
    let frame: DatumFrame = extract_datum_frame(&mesh);
    if matches!(fmt, OutputFormat::Json) {
        let encoded = serde_json::to_string_pretty(&frame).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{encoded}\n"), true));
    }
    let mut text = format!("datum ({file}):\n");
    for plane in [frame.primary_a, frame.secondary_b, frame.tertiary_c] {
        let _w = writeln!(
            text,
            "  Datum {}: normal=({:.4}, {:.4}, {:.4}), origin=({:.2}, {:.2}, {:.2}), flatness={:.3} mm, area={:.2} mm^2",
            plane.label,
            plane.normal[0],
            plane.normal[1],
            plane.normal[2],
            plane.origin[0],
            plane.origin[1],
            plane.origin[2],
            plane.flatness_mm,
            plane.area_mm2
        );
    }
    let _w = writeln!(text, "alignment 4x4:");
    for row in frame.transform_4x4 {
        let _w = writeln!(
            text,
            "  [{:>8.4}, {:>8.4}, {:>8.4}, {:>8.3}]",
            row[0], row[1], row[2], row[3]
        );
    }
    let _w = writeln!(text, "\n{}", frame.pmi_arcl);
    Ok((text, true))
}

pub(in crate::cli) fn mcp_clean(args: &Value) -> Result<Outcome, String> {
    let Some(file) = args.get("file").and_then(Value::as_str) else {
        return Err("missing required parameter `file`".to_owned());
    };
    let smooth = args
        .get("smooth")
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(2);
    let req = CleanRequest {
        file,
        voxel: args.get("voxel").and_then(Value::as_f64).unwrap_or(0.5),
        smooth,
        fill_holes: args
            .get("fill_holes")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        out: args.get("out").and_then(Value::as_str),
        json: args.get("json").and_then(Value::as_bool).unwrap_or(true),
    };
    Ok(run_clean(&req))
}

pub(in crate::cli) fn mcp_segment(args: &Value) -> Result<Outcome, String> {
    let Some(file) = args.get("file").and_then(Value::as_str) else {
        return Err("missing required parameter `file`".to_owned());
    };
    let tol = args.get("tol").and_then(Value::as_f64).unwrap_or(0.5);
    let out = args.get("out").and_then(Value::as_str);
    let json = args.get("json").and_then(Value::as_bool).unwrap_or(true);
    let fmt = if json {
        OutputFormat::Json
    } else {
        OutputFormat::Text
    };
    Ok(run_segment(file, tol, out, fmt))
}

pub(in crate::cli) fn mcp_loft(args: &Value) -> Result<Outcome, String> {
    let Some(file) = args.get("file").and_then(Value::as_str) else {
        return Err("missing required parameter `file`".to_owned());
    };
    let stations = args
        .get("stations")
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(8);
    let tol = args.get("tol").and_then(Value::as_f64).unwrap_or(0.25);
    let out = args.get("out").and_then(Value::as_str);
    let json = args.get("json").and_then(Value::as_bool).unwrap_or(true);
    let fmt = if json {
        OutputFormat::Json
    } else {
        OutputFormat::Text
    };
    Ok(run_loft(file, stations, tol, out, fmt))
}

pub(in crate::cli) fn mcp_datum(args: &Value) -> Result<Outcome, String> {
    let Some(file) = args.get("file").and_then(Value::as_str) else {
        return Err("missing required parameter `file`".to_owned());
    };
    let json = args.get("json").and_then(Value::as_bool).unwrap_or(true);
    let fmt = if json {
        OutputFormat::Json
    } else {
        OutputFormat::Text
    };
    Ok(run_datum(file, fmt))
}
