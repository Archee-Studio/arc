use std::path::Path;

use arc_model::{
    StepBounds, StepClash, StepFaceKind, StepRef, clash_step_bodies, parse_step, step_to_markdown,
};
use arc_solid::{Body, Box3, Leaf, Outline, Pose, Shape, V3};
use arc_syntax::Lines as _;
use serde::Serialize;

use super::{BoundRow, Output, View, ascii, mating, render_bounds_text, round1};
use crate::Outcome;
use crate::folder::find;

#[derive(Clone, Debug, Serialize)]
struct StepFaceCounts {
    total: usize,
    planes: usize,
    cylinders: usize,
}

#[derive(Clone, Debug, Serialize)]
struct StepCylinderSummary {
    name: String,
    origin_mm: [f64; 3],
    axis: [f64; 3],
    radius_mm: f64,
    diameter_mm: f64,
}

#[derive(Clone, Debug, Serialize)]
struct StepBodySummary {
    name: String,
    x_mm: [f64; 2],
    y_mm: [f64; 2],
    z_mm: [f64; 2],
    size_mm: [f64; 3],
    bbox_volume_mm3: f64,
}

#[derive(Clone, Debug, Serialize)]
struct StepSummary {
    file: String,
    format: &'static str,
    schema: String,
    byte_len: u64,
    unit_scale_mm: f64,
    products: Vec<String>,
    solids: Vec<String>,
    bounds_min_mm: [f64; 3],
    bounds_max_mm: [f64; 3],
    size_mm: [f64; 3],
    bbox_volume_mm3: f64,
    triangles: usize,
    face_counts: StepFaceCounts,
    cylinders: Vec<StepCylinderSummary>,
    body_bounds: Vec<StepBodySummary>,
}

#[derive(Clone, Debug, Serialize)]
struct ClashReport {
    source: String,
    target: String,
    allowance_mm: f64,
    clash_count: usize,
    clashes: Vec<StepClash>,
}

pub(in crate::cli) fn is_step(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("step") || ext.eq_ignore_ascii_case("stp"))
}

fn round3(v: f64) -> f64 {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { 0.0 } else { r }
}

fn bbox_volume(b: StepBounds) -> f64 {
    let size = b.size();
    round1((size[0] * size[1] * size[2]).max(0.0))
}

fn step_box3(b: StepBounds) -> Box3 {
    Box3 {
        low: V3::new(b.min[0], b.min[1], b.min[2]),
        high: V3::new(b.max[0], b.max[1], b.max[2]),
    }
}

fn step_items(step: &StepRef) -> Vec<(String, Box3, Option<String>)> {
    step.body_bounds
        .iter()
        .map(|(name, bounds)| (name.clone(), step_box3(*bounds), None))
        .collect()
}

fn step_bound_rows(step: &StepRef) -> Vec<BoundRow> {
    step.body_bounds
        .iter()
        .map(|(name, b)| {
            let size = b.size();
            BoundRow {
                name: name.clone(),
                path: name.clone(),
                x_mm: [round1(b.min[0]), round1(b.max[0])],
                y_mm: [round1(b.min[1]), round1(b.max[1])],
                z_mm: [round1(b.min[2]), round1(b.max[2])],
                size_mm: [round1(size[0]), round1(size[1]), round1(size[2])],
                host: None,
                mass_kg: None,
            }
        })
        .collect()
}

fn step_bounds_body(name: &str, b: StepBounds) -> Body {
    let outline = Outline::polygon(&[
        (b.min[1], b.min[2]),
        (b.max[1], b.min[2]),
        (b.max[1], b.max[2]),
        (b.min[1], b.max[2]),
    ]);
    let length = (b.max[0] - b.min[0]).max(0.0);
    let shape = Shape::Extrude { outline, length };
    let pose = Pose::shift(V3::new(b.min[0], 0.0, 0.0));
    Body {
        path: name.to_owned(),
        leaves: vec![Leaf::new(name, shape, pose)],
    }
}

fn slug_of(path: &str) -> String {
    let stem = Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("step");
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    slug.trim_end_matches('-').to_owned()
}

fn load(path: &str) -> Result<(StepRef, u64), String> {
    let bytes = std::fs::read(path).map_err(|err| format!("failed to read {path}: {err}\n"))?;
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let parsed = parse_step(&bytes).map_err(|err| format!("failed to parse {path}: {err}\n"))?;
    Ok((parsed, byte_len))
}

fn summarize(path: &str, step: &StepRef, byte_len: u64) -> StepSummary {
    let size = step.bounds.size();
    let mut planes = 0_usize;
    let mut cylinders = Vec::new();
    for face in &step.faces {
        match face.kind {
            StepFaceKind::Plane { .. } => planes += 1,
            StepFaceKind::Cylinder {
                axis,
                radius,
                diameter,
            } => cylinders.push(StepCylinderSummary {
                name: face.name.clone(),
                origin_mm: [
                    round3(face.origin[0]),
                    round3(face.origin[1]),
                    round3(face.origin[2]),
                ],
                axis: [round3(axis[0]), round3(axis[1]), round3(axis[2])],
                radius_mm: round3(radius),
                diameter_mm: round3(diameter),
            }),
        }
    }
    let body_bounds = step
        .body_bounds
        .iter()
        .map(|(name, b)| {
            let s = b.size();
            StepBodySummary {
                name: name.clone(),
                x_mm: [round1(b.min[0]), round1(b.max[0])],
                y_mm: [round1(b.min[1]), round1(b.max[1])],
                z_mm: [round1(b.min[2]), round1(b.max[2])],
                size_mm: [round1(s[0]), round1(s[1]), round1(s[2])],
                bbox_volume_mm3: bbox_volume(*b),
            }
        })
        .collect();
    StepSummary {
        file: path.to_owned(),
        format: "step",
        schema: step.schema.clone(),
        byte_len,
        unit_scale_mm: round3(step.unit_scale_mm),
        products: step.products.clone(),
        solids: step.solids.clone(),
        bounds_min_mm: [
            round3(step.bounds.min[0]),
            round3(step.bounds.min[1]),
            round3(step.bounds.min[2]),
        ],
        bounds_max_mm: [
            round3(step.bounds.max[0]),
            round3(step.bounds.max[1]),
            round3(step.bounds.max[2]),
        ],
        size_mm: [round3(size[0]), round3(size[1]), round3(size[2])],
        bbox_volume_mm3: bbox_volume(step.bounds),
        triangles: step.skin.faces.len(),
        face_counts: StepFaceCounts {
            total: step.faces.len(),
            planes,
            cylinders: cylinders.len(),
        },
        cylinders,
        body_bounds,
    }
}

fn render_summary_text(summary: &StepSummary) -> String {
    let mut out = String::new();
    out.line(format_args!(
        "step: {} (schema {}, unit scale {:.3} mm)",
        summary.file, summary.schema, summary.unit_scale_mm
    ));
    out.line(format_args!(
        "solids: {} | products: {} | triangles: {}",
        summary.solids.len(),
        summary.products.len(),
        summary.triangles
    ));
    out.line(format_args!(
        "bounds: X [{:.3}..{:.3}] Y [{:.3}..{:.3}] Z [{:.3}..{:.3}] mm",
        summary.bounds_min_mm[0],
        summary.bounds_max_mm[0],
        summary.bounds_min_mm[1],
        summary.bounds_max_mm[1],
        summary.bounds_min_mm[2],
        summary.bounds_max_mm[2]
    ));
    out.line(format_args!(
        "extents: {:.3} x {:.3} x {:.3} mm (bbox volume {:.1} mm^3)",
        summary.size_mm[0], summary.size_mm[1], summary.size_mm[2], summary.bbox_volume_mm3
    ));
    out.line(format_args!(
        "faces: {} total ({} planes, {} cylinders)",
        summary.face_counts.total, summary.face_counts.planes, summary.face_counts.cylinders
    ));
    if !summary.products.is_empty() {
        out.line(format_args!(
            "product names: {}",
            summary.products.join(", ")
        ));
    }
    for cyl in summary.cylinders.iter().take(12) {
        out.line(format_args!(
            "  cylinder {}: dia {:.3} mm at [{:.2}, {:.2}, {:.2}] axis [{:.3}, {:.3}, {:.3}]",
            cyl.name,
            cyl.diameter_mm,
            cyl.origin_mm[0],
            cyl.origin_mm[1],
            cyl.origin_mm[2],
            cyl.axis[0],
            cyl.axis[1],
            cyl.axis[2]
        ));
    }
    if summary.cylinders.len() > 12 {
        out.line(format_args!(
            "  ... and {} more cylinders",
            summary.cylinders.len() - 12
        ));
    }
    if summary.body_bounds.len() > 1 {
        out.line(format_args!("body bounds:"));
        for b in &summary.body_bounds {
            out.line(format_args!(
                "  {} | [{:.1}..{:.1}] | [{:.1}..{:.1}] | [{:.1}..{:.1}] | {:.1}x{:.1}x{:.1} mm",
                b.name,
                b.x_mm[0],
                b.x_mm[1],
                b.y_mm[0],
                b.y_mm[1],
                b.z_mm[0],
                b.z_mm[1],
                b.size_mm[0],
                b.size_mm[1],
                b.size_mm[2]
            ));
        }
    }
    out
}

fn render_clash_text(report: &ClashReport) -> String {
    if report.clashes.is_empty() {
        return format!(
            "clash: none ({} vs {}, allowance {:.3} mm)\n",
            report.source, report.target, report.allowance_mm
        );
    }
    let mut out = String::new();
    out.line(format_args!(
        "clash: {} hit(s) ({} vs {}, allowance {:.3} mm)",
        report.clash_count, report.source, report.target, report.allowance_mm
    ));
    for c in &report.clashes {
        let sx = (c.overlap_max[0] - c.overlap_min[0]).max(0.0);
        let sy = (c.overlap_max[1] - c.overlap_min[1]).max(0.0);
        let sz = (c.overlap_max[2] - c.overlap_min[2]).max(0.0);
        out.line(format_args!(
            "  {} <-> {}: overlap [{:.2}..{:.2}] x [{:.2}..{:.2}] x [{:.2}..{:.2}] mm ({:.2}x{:.2}x{:.2} mm)",
            c.step_part,
            c.body_path,
            c.overlap_min[0],
            c.overlap_max[0],
            c.overlap_min[1],
            c.overlap_max[1],
            c.overlap_min[2],
            c.overlap_max[2],
            sx,
            sy,
            sz
        ));
    }
    out
}

pub(super) fn run_clash(source: &str, target: &str, allowance_mm: f64, output: Output) -> Outcome {
    if !allowance_mm.is_finite() || allowance_mm < 0.0 {
        return Err("allowance must be a non-negative finite number\n".to_owned());
    }
    let clashes = match (is_step(source), is_step(target)) {
        (true, true) => {
            let (step_a, _) = load(source)?;
            let (step_b, _) = load(target)?;
            let other_bodies: Vec<Body> = step_b
                .body_bounds
                .iter()
                .map(|(name, bounds)| step_bounds_body(name, *bounds))
                .collect();
            clash_step_bodies(&step_a, &other_bodies, allowance_mm)
        }
        (true, false) => {
            let (step_a, _) = load(source)?;
            let (_, bodies) = find::build(target, None)?;
            clash_step_bodies(&step_a, &bodies, allowance_mm)
        }
        (false, true) => {
            let (_, bodies) = find::build(source, None)?;
            let (step_b, _) = load(target)?;
            clash_step_bodies(&step_b, &bodies, allowance_mm)
        }
        (false, false) => {
            return Err("--clash requires at least one .step or .stp file\n".to_owned());
        }
    };
    let report = ClashReport {
        source: source.to_owned(),
        target: target.to_owned(),
        allowance_mm: round3(allowance_mm),
        clash_count: clashes.len(),
        clashes,
    };
    let ok = report.clash_count == 0;
    let text = if output == Output::Json {
        let body = serde_json::to_string_pretty(&report).map_err(|err| format!("{err}\n"))?;
        format!("{body}\n")
    } else {
        render_clash_text(&report)
    };
    Ok((text, ok))
}

pub(super) fn run_markdown(path: &str) -> Outcome {
    let (step, byte_len) = load(path)?;
    let filename = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path);
    let slug = slug_of(path);
    let md = step_to_markdown(&step, filename, &slug, byte_len);
    Ok((md, true))
}

pub(super) fn run_summary(path: &str, output: Output) -> Outcome {
    let (step, byte_len) = load(path)?;
    let summary = summarize(path, &step, byte_len);
    let text = if output == Output::Json {
        let body = serde_json::to_string_pretty(&summary).map_err(|err| format!("{err}\n"))?;
        format!("{body}\n")
    } else {
        render_summary_text(&summary)
    };
    Ok((text, true))
}

pub(super) fn run_bounds(path: &str, output: Output) -> Outcome {
    let (step, _) = load(path)?;
    let rows = step_bound_rows(&step);
    let text = if output == Output::Json {
        let body = serde_json::to_string_pretty(&rows).map_err(|err| format!("{err}\n"))?;
        format!("{body}\n")
    } else {
        render_bounds_text(&rows)
    };
    Ok((text, true))
}

pub(super) fn run_ascii(path: &str, view: View, output: Output) -> Outcome {
    let (step, _) = load(path)?;
    let items = step_items(&step);
    ascii::render_items(&items, view, output)
}

pub(super) fn run_mating(path: &str, output: Output) -> Outcome {
    let (step, _) = load(path)?;
    let items = step_items(&step);
    mating::render_items(&items, output)
}
