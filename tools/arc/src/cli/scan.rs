mod advanced;
mod format;
mod mesh_ops;

use std::path::Path;

use arc_scan::{
    CaliperSpec, ScanOpts, check_mesh_health, compute_deviation, lift_scan_file, probe_holes,
    probe_planes, probe_ray, probe_slice,
};
use clap::{Args as Group, Subcommand};
use serde_json::Value;

use crate::Outcome;
use advanced::{
    OutputFormat, run_fai, run_icp, run_intent, run_lidar, run_repair_sym, run_slice_dxf,
};
use format::{
    ProbePayload, format_diff_text, format_health_text, format_probe_text, load_mesh_tris,
    parse_axis, parse_ray_spec, parse_slice_spec,
};

#[derive(Group)]
pub(super) struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    #[command(about = "Reverse-engineer an STL, OBJ, PLY, or XYZ scan into parametric .arcl")]
    Lift {
        #[arg(value_name = "FILE", help = "Path to .stl, .obj, .ply, or .xyz scan")]
        file: String,
        #[arg(long, help = "Auto-align tilted scans onto principal axes using PCA")]
        align: bool,
        #[arg(
            long,
            value_name = "MM",
            help = "Uniformly scale mesh so measured span matches MM"
        )]
        caliper: Option<f64>,
        #[arg(long, value_name = "AXIS", help = "Optional caliper axis: x, y, or z")]
        caliper_axis: Option<String>,
        #[arg(
            long,
            value_name = "MM",
            default_value_t = 0.25,
            help = "Nominal dimension snapping tolerance in mm"
        )]
        snap_tol: f64,
        #[arg(
            short,
            long,
            value_name = "FILE",
            help = "Write reconstructed .arcl to FILE"
        )]
        out: Option<String>,
        #[arg(long, help = "Print ScanResult as JSON")]
        json: bool,
    },
    #[command(about = "Interrogate a scan mesh with ScanRuler slices, rays, planes, and holes")]
    Probe {
        #[arg(value_name = "FILE", help = "Path to .stl, .obj, or .ply scan mesh")]
        file: String,
        #[arg(
            long,
            value_name = "AXIS=MM",
            help = "Cross-section slice probe (e.g. z=10)"
        )]
        slice: Option<String>,
        #[arg(
            long,
            value_name = "OX,OY,OZ:DX,DY,DZ",
            help = "Ray intersection probe (e.g. 0,0,0:0,0,1)"
        )]
        ray: Option<String>,
        #[arg(long, help = "Detect dominant planar faces and dihedral angles")]
        planes: bool,
        #[arg(long, help = "Detect circular holes, pairwise distances, and patterns")]
        holes: bool,
        #[arg(long, help = "Print probe report as JSON")]
        json: bool,
    },
    #[command(about = "Compute signed deviation field and SVG heatmap between a scan and .arcl")]
    Diff {
        #[arg(value_name = "SCAN", help = "Path to .stl, .obj, or .ply scan mesh")]
        scan_file: String,
        #[arg(value_name = "DESIGN", help = "Path to reconstructed .arcl design")]
        design_file: String,
        #[arg(
            long,
            value_name = "MM",
            default_value_t = 0.25,
            help = "Pass/fail tolerance in mm"
        )]
        tol: f64,
        #[arg(
            long,
            value_name = "FILE",
            help = "Write SVG deviation heatmap to FILE"
        )]
        svg: Option<String>,
        #[arg(long, help = "Print DeviationReport as JSON")]
        json: bool,
    },
    #[command(about = "Check scan mesh watertightness, boundary edges, and connected shells")]
    Health {
        #[arg(value_name = "FILE", help = "Path to .stl, .obj, or .ply scan mesh")]
        file: String,
        #[arg(long, help = "Print MeshHealth as JSON")]
        json: bool,
    },
    #[command(about = "Register and merge multiple scan meshes via ICP")]
    Icp {
        #[arg(value_name = "TARGET", help = "Reference target scan mesh")]
        target: String,
        #[arg(
            value_name = "SOURCES",
            required = true,
            help = "Source scan meshes to align"
        )]
        sources: Vec<String>,
        #[arg(
            short,
            long,
            value_name = "FILE",
            help = "Write merged .stl or lifted .arcl"
        )]
        out: Option<String>,
        #[arg(long, help = "Print ICP merge report as JSON")]
        json: bool,
    },
    #[command(about = "Detect mirror/rotational symmetry, patch missing faces, and lift to .arcl")]
    RepairSym {
        #[arg(value_name = "SCAN", help = "Path to .stl, .obj, or .ply scan mesh")]
        file: String,
        #[arg(
            long,
            value_name = "MM",
            default_value_t = 0.5,
            help = "Symmetry tolerance in mm"
        )]
        tol: f64,
        #[arg(
            short,
            long,
            value_name = "FILE",
            help = "Write repaired .arcl to FILE"
        )]
        out: Option<String>,
        #[arg(long, help = "Print symmetry repair report as JSON")]
        json: bool,
    },
    #[command(about = "Recover fillets, periodic teeth, threads, sheet bends, and tolerances")]
    Intent {
        #[arg(value_name = "SCAN", help = "Path to .stl, .obj, or .ply scan mesh")]
        file: String,
        #[arg(long, help = "Print intent report as JSON")]
        json: bool,
    },
    #[command(about = "Export a planar cross-section slice as DXF and/or SVG")]
    SliceDxf {
        #[arg(value_name = "SCAN", help = "Path to .stl, .obj, or .ply scan mesh")]
        file: String,
        #[arg(
            long,
            value_name = "AXIS",
            default_value = "z",
            help = "Slice axis: x, y, or z"
        )]
        axis: String,
        #[arg(long, value_name = "MM", help = "Slice coordinate along AXIS in mm")]
        at: f64,
        #[arg(long, value_name = "FILE", help = "Write 2D DXF slice to FILE")]
        dxf: Option<String>,
        #[arg(long, value_name = "FILE", help = "Write 2D SVG slice to FILE")]
        svg: Option<String>,
        #[arg(long, help = "Print slice export report as JSON")]
        json: bool,
    },
    #[command(
        about = "Run First Article Inspection comparing a scan against a nominal scan or .arcl"
    )]
    Fai {
        #[arg(value_name = "SCAN", help = "Path to measured scan file")]
        scan: String,
        #[arg(value_name = "NOMINAL", help = "Path to nominal scan or .arcl design")]
        nominal: String,
        #[arg(
            long,
            value_name = "MM",
            default_value_t = 0.25,
            help = "Tolerance band in mm"
        )]
        tol: f64,
        #[arg(
            short,
            long,
            value_name = "FILE",
            help = "Write FAI markdown report to FILE"
        )]
        out: Option<String>,
        #[arg(long, help = "Print FAI report as JSON")]
        json: bool,
    },
    #[command(about = "Downsample and lift an XYZ or PLY LiDAR point cloud into an envelope .arcl")]
    Lidar {
        #[arg(value_name = "FILE", help = "Path to an .xyz or point-cloud .ply file")]
        file: String,
        #[arg(
            long,
            value_name = "MM",
            default_value_t = 20.0,
            help = "Voxel grid size in mm"
        )]
        voxel: f64,
        #[arg(
            short,
            long,
            value_name = "FILE",
            help = "Write envelope .arcl to FILE"
        )]
        out: Option<String>,
        #[arg(long, help = "Print LidarEnvelopeResult as JSON")]
        json: bool,
    },
    #[command(about = "Preprocess a scan mesh with voxel clustering, smoothing, and hole filling")]
    Clean {
        #[arg(value_name = "SCAN", help = "Path to .stl, .obj, or .ply scan mesh")]
        file: String,
        #[arg(
            long,
            value_name = "MM",
            default_value_t = 0.5,
            help = "Voxel size in mm"
        )]
        voxel: f64,
        #[arg(
            long,
            value_name = "N",
            default_value_t = 2,
            help = "Taubin smoothing iterations"
        )]
        smooth: usize,
        #[arg(long, help = "Fill open boundary loops")]
        fill_holes: bool,
        #[arg(
            short,
            long,
            value_name = "FILE",
            help = "Write cleaned binary STL to FILE"
        )]
        out: Option<String>,
        #[arg(long, help = "Print MeshPreprocessReport as JSON")]
        json: bool,
    },
    #[command(about = "Segment a multi-part scan into components, mates, and assembly .arcl")]
    Segment {
        #[arg(
            value_name = "SCAN",
            help = "Path to .stl, .obj, or .ply multi-part scan mesh"
        )]
        file: String,
        #[arg(
            long,
            value_name = "MM",
            default_value_t = 0.5,
            help = "Contact tolerance in mm"
        )]
        tol: f64,
        #[arg(
            short,
            long,
            value_name = "FILE",
            help = "Write multi-part .arcl to FILE"
        )]
        out: Option<String>,
        #[arg(long, help = "Print AssemblyScanResult as JSON")]
        json: bool,
    },
    #[command(about = "Lift a freeform scan mesh into cross-section loft stations and .arcl")]
    Loft {
        #[arg(value_name = "SCAN", help = "Path to .stl, .obj, or .ply scan mesh")]
        file: String,
        #[arg(
            long,
            value_name = "N",
            default_value_t = 8,
            help = "Number of loft stations"
        )]
        stations: usize,
        #[arg(
            long,
            value_name = "MM",
            default_value_t = 0.25,
            help = "Simplification tolerance in mm"
        )]
        tol: f64,
        #[arg(short, long, value_name = "FILE", help = "Write loft .arcl to FILE")]
        out: Option<String>,
        #[arg(long, help = "Print LoftLiftReport as JSON")]
        json: bool,
    },
    #[command(about = "Extract Datum A/B/C planes, alignment transform, and .arcl PMI callouts")]
    Datum {
        #[arg(value_name = "SCAN", help = "Path to .stl, .obj, or .ply scan mesh")]
        file: String,
        #[arg(long, help = "Print DatumFrame as JSON")]
        json: bool,
    },
}

struct LiftRequest<'a> {
    file: &'a str,
    align: bool,
    caliper: Option<f64>,
    caliper_axis: Option<&'a str>,
    snap_tol: f64,
    out: Option<&'a str>,
    json: bool,
}

fn run_lift(req: &LiftRequest<'_>) -> Outcome {
    let caliper_scale = match req.caliper {
        Some(measured_mm) => {
            let axis = match req.caliper_axis {
                Some(raw) => Some(parse_axis(raw)?),
                None => None,
            };
            Some(CaliperSpec { axis, measured_mm })
        }
        None => None,
    };
    let opts = ScanOpts {
        part_name: None,
        auto_align: req.align,
        denoise: true,
        caliper_scale,
        snap_tol_mm: req.snap_tol,
    };
    let found = lift_scan_file(Path::new(req.file), &opts)
        .map_err(|err| format!("{}: {err}\n", req.file))?;
    if let Some(target) = req.out {
        arc_syntax::keep(target, found.arcl.as_bytes())
            .map_err(|err| format!("{target} cannot be written: {err}\n"))?;
    }
    if req.json {
        let encoded = serde_json::to_string_pretty(&found).map_err(|err| format!("{err}\n"))?;
        return Ok((format!("{encoded}\n"), true));
    }
    let summary = found.summary();
    match req.out {
        Some(target) => Ok((format!("{target}\n{summary}"), true)),
        None => Ok((format!("{summary}\n{}", found.arcl), true)),
    }
}

struct ProbeRequest<'a> {
    file: &'a str,
    slice: Option<&'a str>,
    ray: Option<&'a str>,
    planes: bool,
    holes: bool,
    json: bool,
}

fn run_probe(req: &ProbeRequest<'_>) -> Outcome {
    let tris = load_mesh_tris(req.file)?;
    let any_flag = req.slice.is_some() || req.ray.is_some() || req.planes || req.holes;
    let slice_report = match req.slice {
        Some(spec) => {
            let (axis, coord) = parse_slice_spec(spec)?;
            Some(probe_slice(&tris, axis, coord))
        }
        None => None,
    };
    let ray_report = match req.ray {
        Some(spec) => {
            let (origin, dir) = parse_ray_spec(spec)?;
            Some(probe_ray(&tris, origin, dir))
        }
        None => None,
    };
    let planes_report = (req.planes || !any_flag).then(|| probe_planes(&tris));
    let holes_report = (req.holes || !any_flag).then(|| probe_holes(&tris));
    let payload = ProbePayload {
        file: req.file.to_owned(),
        slice: slice_report,
        ray: ray_report,
        planes: planes_report,
        holes: holes_report,
    };
    if req.json {
        let encoded = serde_json::to_string_pretty(&payload).map_err(|err| format!("{err}\n"))?;
        Ok((format!("{encoded}\n"), true))
    } else {
        Ok((format_probe_text(&payload), true))
    }
}

pub(super) fn mcp_lift(args: &Value) -> Result<Outcome, String> {
    let Some(file) = args.get("file").and_then(Value::as_str) else {
        return Err("missing required parameter `file`".to_owned());
    };
    let req = LiftRequest {
        file,
        align: args.get("align").and_then(Value::as_bool).unwrap_or(false),
        caliper: args.get("caliper").and_then(Value::as_f64),
        caliper_axis: args.get("caliper_axis").and_then(Value::as_str),
        snap_tol: args.get("snap_tol").and_then(Value::as_f64).unwrap_or(0.25),
        out: args.get("out").and_then(Value::as_str),
        json: args.get("json").and_then(Value::as_bool).unwrap_or(true),
    };
    Ok(run_lift(&req))
}

pub(super) fn mcp_probe(args: &Value) -> Result<Outcome, String> {
    let Some(file) = args.get("file").and_then(Value::as_str) else {
        return Err("missing required parameter `file`".to_owned());
    };
    let req = ProbeRequest {
        file,
        slice: args.get("slice").and_then(Value::as_str),
        ray: args.get("ray").and_then(Value::as_str),
        planes: args.get("planes").and_then(Value::as_bool).unwrap_or(false),
        holes: args.get("holes").and_then(Value::as_bool).unwrap_or(false),
        json: args.get("json").and_then(Value::as_bool).unwrap_or(true),
    };
    Ok(run_probe(&req))
}

pub(super) use advanced::{mcp_fai, mcp_intent};
pub(super) use mesh_ops::{mcp_clean, mcp_datum, mcp_loft, mcp_segment};

pub(super) fn run(args: Args) -> Outcome {
    match args.action {
        Action::Lift {
            file,
            align,
            caliper,
            caliper_axis,
            snap_tol,
            out,
            json,
        } => run_lift(&LiftRequest {
            file: &file,
            align,
            caliper,
            caliper_axis: caliper_axis.as_deref(),
            snap_tol,
            out: out.as_deref(),
            json,
        }),
        Action::Probe {
            file,
            slice,
            ray,
            planes,
            holes,
            json,
        } => run_probe(&ProbeRequest {
            file: &file,
            slice: slice.as_deref(),
            ray: ray.as_deref(),
            planes,
            holes,
            json,
        }),
        Action::Diff {
            scan_file,
            design_file,
            tol,
            svg,
            json,
        } => {
            let tris = load_mesh_tris(&scan_file)?;
            let arcl = std::fs::read_to_string(&design_file)
                .map_err(|err| format!("{design_file}: {err}\n"))?;
            let report = compute_deviation(&tris, &arcl, tol)
                .map_err(|err| format!("{scan_file}: {err}\n"))?;
            if let Some(svg_path) = &svg {
                arc_syntax::keep(svg_path, report.deviation_svg.as_bytes())
                    .map_err(|err| format!("{svg_path} cannot be written: {err}\n"))?;
            }
            if json {
                let encoded =
                    serde_json::to_string_pretty(&report).map_err(|err| format!("{err}\n"))?;
                Ok((format!("{encoded}\n"), report.passed))
            } else {
                Ok((format_diff_text(&report, svg.as_deref()), report.passed))
            }
        }
        Action::Health { file, json } => {
            let tris = load_mesh_tris(&file)?;
            let health = check_mesh_health(&tris);
            if json {
                let encoded =
                    serde_json::to_string_pretty(&health).map_err(|err| format!("{err}\n"))?;
                Ok((format!("{encoded}\n"), health.watertight))
            } else {
                Ok((format_health_text(&file, &health), health.watertight))
            }
        }
        Action::Icp {
            target,
            sources,
            out,
            json,
        } => {
            let fmt = if json {
                OutputFormat::Json
            } else {
                OutputFormat::Text
            };
            run_icp(&target, &sources, out.as_deref(), fmt)
        }
        Action::RepairSym {
            file,
            tol,
            out,
            json,
        } => {
            let fmt = if json {
                OutputFormat::Json
            } else {
                OutputFormat::Text
            };
            run_repair_sym(&file, tol, out.as_deref(), fmt)
        }
        Action::Intent { file, json } => {
            let fmt = if json {
                OutputFormat::Json
            } else {
                OutputFormat::Text
            };
            run_intent(&file, fmt)
        }
        Action::SliceDxf {
            file,
            axis,
            at,
            dxf,
            svg,
            json,
        } => {
            let fmt = if json {
                OutputFormat::Json
            } else {
                OutputFormat::Text
            };
            run_slice_dxf(&file, &axis, at, dxf.as_deref(), svg.as_deref(), fmt)
        }
        Action::Fai {
            scan,
            nominal,
            tol,
            out,
            json,
        } => {
            let fmt = if json {
                OutputFormat::Json
            } else {
                OutputFormat::Text
            };
            run_fai(&scan, &nominal, tol, out.as_deref(), fmt)
        }
        Action::Lidar {
            file,
            voxel,
            out,
            json,
        } => {
            let fmt = if json {
                OutputFormat::Json
            } else {
                OutputFormat::Text
            };
            run_lidar(&file, voxel, out.as_deref(), fmt)
        }
        Action::Clean {
            file,
            voxel,
            smooth,
            fill_holes,
            out,
            json,
        } => mesh_ops::run_clean(&mesh_ops::CleanRequest {
            file: &file,
            voxel,
            smooth,
            fill_holes,
            out: out.as_deref(),
            json,
        }),
        Action::Segment {
            file,
            tol,
            out,
            json,
        } => {
            let fmt = if json {
                OutputFormat::Json
            } else {
                OutputFormat::Text
            };
            mesh_ops::run_segment(&file, tol, out.as_deref(), fmt)
        }
        Action::Loft {
            file,
            stations,
            tol,
            out,
            json,
        } => {
            let fmt = if json {
                OutputFormat::Json
            } else {
                OutputFormat::Text
            };
            mesh_ops::run_loft(&file, stations, tol, out.as_deref(), fmt)
        }
        Action::Datum { file, json } => {
            let fmt = if json {
                OutputFormat::Json
            } else {
                OutputFormat::Text
            };
            mesh_ops::run_datum(&file, fmt)
        }
    }
}
