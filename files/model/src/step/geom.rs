use std::fmt::Write as _;

use arc_mesh::glb;
use arc_solid::{Body, Box3, V3};

use super::{StepBounds, StepClash, StepFaceKind, StepRef, StepSurfaceKind};

#[must_use]
pub fn check_step_bounds(points: &[V3]) -> Option<StepBounds> {
    let first = *points.first()?;
    let mut min = [first.x, first.y, first.z];
    let mut max = min;
    for p in points.iter().skip(1) {
        min[0] = min[0].min(p.x);
        min[1] = min[1].min(p.y);
        min[2] = min[2].min(p.z);
        max[0] = max[0].max(p.x);
        max[1] = max[1].max(p.y);
        max[2] = max[2].max(p.z);
    }
    Some(StepBounds { min, max })
}

#[must_use]
pub fn transform_bounds(bounds: StepBounds, scale: f64, shift: [f64; 3]) -> StepBounds {
    let s = if scale.is_finite() && scale >= 0.0 {
        scale
    } else {
        1.0
    };
    StepBounds {
        min: [
            bounds.min[0].mul_add(s, shift[0]),
            bounds.min[1].mul_add(s, shift[1]),
            bounds.min[2].mul_add(s, shift[2]),
        ],
        max: [
            bounds.max[0].mul_add(s, shift[0]),
            bounds.max[1].mul_add(s, shift[1]),
            bounds.max[2].mul_add(s, shift[2]),
        ],
    }
}

fn box3_to_step(b: Box3) -> StepBounds {
    StepBounds {
        min: [b.low.x, b.low.y, b.low.z],
        max: [b.high.x, b.high.y, b.high.z],
    }
}

fn intersection_bounds(a: StepBounds, b: StepBounds) -> ([f64; 3], [f64; 3]) {
    (
        [
            a.min[0].max(b.min[0]),
            a.min[1].max(b.min[1]),
            a.min[2].max(b.min[2]),
        ],
        [
            a.max[0].min(b.max[0]),
            a.max[1].min(b.max[1]),
            a.max[2].min(b.max[2]),
        ],
    )
}

#[must_use]
pub fn clash_with_bodies(step: &StepRef, bodies: &[Body], allowance: f64) -> Vec<StepClash> {
    let mut clashes = Vec::new();
    for body in bodies {
        let leaf_boxes: Vec<StepBounds> = body
            .leaves
            .iter()
            .filter(|leaf| !leaf.cut)
            .map(|leaf| box3_to_step(leaf.bounds))
            .collect();
        for (name, ref_box) in &step.body_bounds {
            for lb in &leaf_boxes {
                if ref_box.overlaps(*lb, allowance) {
                    let (overlap_min, overlap_max) = intersection_bounds(*ref_box, *lb);
                    clashes.push(StepClash {
                        step_part: name.clone(),
                        body_path: body.path.clone(),
                        overlap_min,
                        overlap_max,
                    });
                    break;
                }
            }
        }
    }
    clashes
}

#[must_use]
pub fn preview_glb(step: &StepRef) -> Vec<u8> {
    let label = step
        .products
        .first()
        .or_else(|| step.solids.first())
        .cloned()
        .unwrap_or_else(|| "step-ref".to_owned());
    glb(&[(label, step.skin.clone())])
}

#[must_use]
pub fn project_silhouette_svg(step: &StepRef) -> String {
    let size = step.bounds.size();
    let w = size[0].max(1.0);
    let d = size[1].max(1.0);
    let h = size[2].max(1.0);
    let pad = (w.max(d).max(h)) * 0.12;
    let total_w = w + pad * 3.0 + d;
    let total_h = h + pad * 3.0 + d;

    let mut paths = String::new();
    let push_panel = |out: &mut String, ox: f64, oy: f64, map: fn([f64; 3]) -> [f64; 2]| {
        if step.faces.is_empty() {
            for tri in &step.skin.faces {
                let Some(a) = step.skin.points.get(tri[0]) else {
                    continue;
                };
                let Some(b) = step.skin.points.get(tri[1]) else {
                    continue;
                };
                let Some(c) = step.skin.points.get(tri[2]) else {
                    continue;
                };
                let (pa, pb, pc) = (
                    map([a.x, a.y, a.z]),
                    map([b.x, b.y, b.z]),
                    map([c.x, c.y, c.z]),
                );
                let _w = write!(
                    out,
                    "M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} Z ",
                    ox + pa[0],
                    oy + pa[1],
                    ox + pb[0],
                    oy + pb[1],
                    ox + pc[0],
                    oy + pc[1]
                );
            }
            return;
        }
        for face in &step.faces {
            let Some(first) = face.points.first().copied() else {
                continue;
            };
            let p0 = map(first);
            let _w = write!(out, "M {:.2} {:.2}", ox + p0[0], oy + p0[1]);
            for pt in face.points.iter().skip(1) {
                let p = map(*pt);
                let _w = write!(out, " L {:.2} {:.2}", ox + p[0], oy + p[1]);
            }
            if face.points.len() >= 3 {
                out.push_str(" Z");
            }
            out.push(' ');
        }
    };

    let mut xy = String::new();
    push_panel(&mut xy, 0.0, 0.0, |p| [p[0], p[1]]);
    let mut xz = String::new();
    push_panel(&mut xz, 0.0, 0.0, |p| [p[0], -p[2]]);
    let mut yz = String::new();
    push_panel(&mut yz, 0.0, 0.0, |p| [p[1], -p[2]]);

    let min = step.bounds.min;
    let max = step.bounds.max;
    let top_tx = pad - min[0];
    let top_ty = pad - min[1];
    let front_tx = pad - min[0];
    let front_ty = pad * 2.0 + d + max[2];
    let side_tx = pad * 2.0 + w - min[1];
    let side_ty = pad * 2.0 + d + max[2];

    let _w = write!(
        paths,
        "<g transform=\"translate({top_tx:.2},{top_ty:.2})\"><path d=\"{xy}\" fill=\"none\" stroke=\"#1b39d0\" stroke-width=\"0.6\"/></g>"
    );
    let _w = write!(
        paths,
        "<g transform=\"translate({front_tx:.2},{front_ty:.2})\"><path d=\"{xz}\" fill=\"none\" stroke=\"#131b26\" stroke-width=\"0.6\"/></g>"
    );
    let _w = write!(
        paths,
        "<g transform=\"translate({side_tx:.2},{side_ty:.2})\"><path d=\"{yz}\" fill=\"none\" stroke=\"#445160\" stroke-width=\"0.6\"/></g>"
    );

    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {total_w:.2} {total_h:.2}\"><rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>{paths}</svg>"
    )
}

#[must_use]
pub fn to_markdown(step: &StepRef, filename: &str, slug: &str, byte_len: u64) -> String {
    let size = step.bounds.size();
    let mut md = String::with_capacity(1024);
    let _w = writeln!(md, "# {filename}\n");
    let _w = writeln!(md, "- slug: `{slug}`");
    let _w = writeln!(md, "- kind: `step`");
    let _w = writeln!(md, "- schema: `{}`", step.schema);
    let _w = writeln!(md, "- byte_len: `{byte_len}`");
    let _w = writeln!(md, "- unit_scale_mm: `{:.3}`", step.unit_scale_mm);
    let _w = writeln!(md, "- solids: `{}`", step.solids.len());
    let _w = writeln!(md, "- faces: `{}`", step.faces.len());
    let _w = writeln!(md, "- surfaces: `{}`", step.surfaces.len());
    let _w = writeln!(md, "- triangles: `{}`", step.skin.faces.len());
    if !step.header.originating_system.is_empty() {
        let _w = writeln!(
            md,
            "- originating_system: `{}`",
            step.header.originating_system
        );
    }
    let _w = writeln!(md, "\n## Envelope (mm)\n");
    let _w = writeln!(
        md,
        "- min: `[{:.3}, {:.3}, {:.3}]`",
        step.bounds.min[0], step.bounds.min[1], step.bounds.min[2]
    );
    let _w = writeln!(
        md,
        "- max: `[{:.3}, {:.3}, {:.3}]`",
        step.bounds.max[0], step.bounds.max[1], step.bounds.max[2]
    );
    let _w = writeln!(
        md,
        "- size: `{:.3} x {:.3} x {:.3} mm`",
        size[0], size[1], size[2]
    );
    if !step.products.is_empty() {
        let _w = writeln!(md, "\n## Products\n");
        for product in &step.products {
            let _w = writeln!(md, "- `{product}`");
        }
    }
    if !step.faces.is_empty() {
        let _w = writeln!(md, "\n## Mounting Faces\n");
        for face in step.faces.iter().take(24) {
            match face.kind {
                StepFaceKind::Plane { normal } => {
                    let _w = writeln!(
                        md,
                        "- `{}` (plane): origin `[{:.2}, {:.2}, {:.2}]`, normal `[{:.3}, {:.3}, {:.3}]`",
                        face.name,
                        face.origin[0],
                        face.origin[1],
                        face.origin[2],
                        normal[0],
                        normal[1],
                        normal[2]
                    );
                }
                StepFaceKind::Cylinder { axis, diameter, .. } => {
                    let _w = writeln!(
                        md,
                        "- `{}` (cylinder): origin `[{:.2}, {:.2}, {:.2}]`, axis `[{:.3}, {:.3}, {:.3}]`, diameter `{diameter:.3} mm`",
                        face.name,
                        face.origin[0],
                        face.origin[1],
                        face.origin[2],
                        axis[0],
                        axis[1],
                        axis[2]
                    );
                }
            }
        }
    }
    let curved: Vec<_> = step
        .surfaces
        .iter()
        .filter(|s| {
            matches!(
                s.kind,
                StepSurfaceKind::Cone { .. }
                    | StepSurfaceKind::Sphere { .. }
                    | StepSurfaceKind::Torus { .. }
            )
        })
        .take(24)
        .collect();
    if !curved.is_empty() {
        let _w = writeln!(md, "\n## Analytical Surfaces\n");
        for surf in curved {
            match surf.kind {
                StepSurfaceKind::Cone {
                    axis,
                    radius,
                    semi_angle_rad,
                } => {
                    let _w = writeln!(
                        md,
                        "- `{}` (cone): origin `[{:.2}, {:.2}, {:.2}]`, axis `[{:.3}, {:.3}, {:.3}]`, radius `{radius:.3} mm`, semi_angle `{:.2} deg`",
                        surf.name,
                        surf.origin[0],
                        surf.origin[1],
                        surf.origin[2],
                        axis[0],
                        axis[1],
                        axis[2],
                        semi_angle_rad.to_degrees()
                    );
                }
                StepSurfaceKind::Sphere { radius } => {
                    let _w = writeln!(
                        md,
                        "- `{}` (sphere): origin `[{:.2}, {:.2}, {:.2}]`, radius `{radius:.3} mm`",
                        surf.name, surf.origin[0], surf.origin[1], surf.origin[2]
                    );
                }
                StepSurfaceKind::Torus {
                    axis,
                    major_radius,
                    minor_radius,
                } => {
                    let _w = writeln!(
                        md,
                        "- `{}` (torus): origin `[{:.2}, {:.2}, {:.2}]`, axis `[{:.3}, {:.3}, {:.3}]`, major `{major_radius:.3} mm`, minor `{minor_radius:.3} mm`",
                        surf.name,
                        surf.origin[0],
                        surf.origin[1],
                        surf.origin[2],
                        axis[0],
                        axis[1],
                        axis[2]
                    );
                }
                StepSurfaceKind::Plane { .. } | StepSurfaceKind::Cylinder { .. } => {}
            }
        }
    }
    md
}
