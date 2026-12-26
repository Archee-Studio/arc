use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::ScanError;
use super::analyze::{clean_mm, mean_and_cv, uv_box};
use super::emit::{fmt_mm, sanitize_part_name};

const MIN_CIRCLE_POINTS: usize = 8;
const MIN_CIRCLE_RADIUS_MM: f64 = 0.25;
const MAX_CIRCLE_ASPECT: f64 = 1.15;
const MAX_CIRCLE_CV: f64 = 0.08;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CalibratedContourInput {
    pub outer_px: Vec<[f64; 2]>,
    pub inner_loops_px: Vec<Vec<[f64; 2]>>,
    pub px_per_mm: f64,
    pub thickness_mm: f64,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContourCircle {
    pub center_mm: [f64; 2],
    pub diameter_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContourSlot {
    pub points_mm: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CalibratedContourResult {
    pub name: String,
    pub width_mm: f64,
    pub height_mm: f64,
    pub thickness_mm: f64,
    pub outer_mm: Vec<[f64; 2]>,
    pub holes: Vec<ContourCircle>,
    pub cutouts: Vec<ContourSlot>,
    pub arcl: String,
}

pub fn calibrate_px_per_mm(
    marker_p0: [f64; 2],
    marker_p1: [f64; 2],
    known_mm: f64,
) -> Result<f64, ScanError> {
    if !(marker_p0[0].is_finite()
        && marker_p0[1].is_finite()
        && marker_p1[0].is_finite()
        && marker_p1[1].is_finite()
        && known_mm.is_finite())
    {
        return Err(ScanError::NonFiniteCoordinate);
    }
    if known_mm <= 0.0 {
        return Err(ScanError::InvalidFormat(
            "known calibration length must be positive".to_owned(),
        ));
    }
    let dist_px = (marker_p1[0] - marker_p0[0]).hypot(marker_p1[1] - marker_p0[1]);
    if dist_px <= 1e-9 {
        return Err(ScanError::InvalidFormat(
            "calibration markers must be distinct points".to_owned(),
        ));
    }
    Ok(dist_px / known_mm)
}

fn point_to_segment_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1e-18 {
        return (p[0] - a[0]).hypot(p[1] - a[1]);
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len_sq).clamp(0.0, 1.0);
    let proj_x = a[0] + t * dx;
    let proj_y = a[1] + t * dy;
    (p[0] - proj_x).hypot(p[1] - proj_y)
}

fn rdp_open(points: &[[f64; 2]], epsilon: f64, out: &mut Vec<[f64; 2]>) {
    if points.len() <= 2 {
        out.extend_from_slice(points);
        return;
    }
    let Some(&first) = points.first() else {
        return;
    };
    let Some(&last) = points.last() else {
        return;
    };
    let mut best_idx = 0_usize;
    let mut best_dist = -1.0_f64;
    for (idx, &pt) in points
        .iter()
        .enumerate()
        .take(points.len().saturating_sub(1))
        .skip(1)
    {
        let dist = point_to_segment_dist(pt, first, last);
        if dist > best_dist {
            best_dist = dist;
            best_idx = idx;
        }
    }
    if best_dist > epsilon && best_idx > 0 && best_idx + 1 < points.len() {
        let left = points.get(..=best_idx).unwrap_or(&[]);
        let right = points.get(best_idx..).unwrap_or(&[]);
        let mut left_out = Vec::new();
        rdp_open(left, epsilon, &mut left_out);
        let _removed = left_out.pop();
        out.extend(left_out);
        rdp_open(right, epsilon, out);
    } else {
        out.push(first);
        out.push(last);
    }
}

fn strip_closing_duplicate(points: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut pts = points.to_vec();
    while pts.len() > 1 {
        let (Some(&first), Some(&last)) = (pts.first(), pts.last()) else {
            break;
        };
        if (first[0] - last[0]).hypot(first[1] - last[1]) <= 1e-6 {
            let _popped = pts.pop();
        } else {
            break;
        }
    }
    pts
}

#[must_use]
pub fn simplify_loop(points: &[[f64; 2]], epsilon: f64) -> Vec<[f64; 2]> {
    let clean = strip_closing_duplicate(points);
    if clean.len() <= 3 || epsilon <= 0.0 || !epsilon.is_finite() {
        return clean;
    }
    let Some(&anchor) = clean.first() else {
        return Vec::new();
    };
    let mut far_idx = 0_usize;
    let mut far_dist = -1.0_f64;
    for (idx, &pt) in clean.iter().enumerate().skip(1) {
        let d = (pt[0] - anchor[0]).hypot(pt[1] - anchor[1]);
        if d > far_dist {
            far_dist = d;
            far_idx = idx;
        }
    }
    if far_idx == 0 {
        return clean;
    }
    let mut first_half = clean.get(..=far_idx).unwrap_or(&[]).to_vec();
    let mut second_half = clean.get(far_idx..).unwrap_or(&[]).to_vec();
    second_half.push(anchor);
    let mut out_a = Vec::new();
    let mut out_b = Vec::new();
    rdp_open(&first_half, epsilon, &mut out_a);
    rdp_open(&second_half, epsilon, &mut out_b);
    first_half.clear();
    let _pop_a = out_a.pop();
    let _pop_b = out_b.pop();
    let mut merged = out_a;
    merged.extend(out_b);
    if merged.len() < 3 { clean } else { merged }
}

fn check_finite_loop(points: &[[f64; 2]]) -> Result<(), ScanError> {
    for &p in points {
        if !(p[0].is_finite() && p[1].is_finite()) {
            return Err(ScanError::NonFiniteCoordinate);
        }
    }
    Ok(())
}

fn classify_circle(points_mm: &[[f64; 2]]) -> Option<ContourCircle> {
    let clean = strip_closing_duplicate(points_mm);
    if clean.len() < MIN_CIRCLE_POINTS {
        return None;
    }
    let (lo, hi) = uv_box(&clean)?;
    let du = hi[0] - lo[0];
    let dv = hi[1] - lo[1];
    if du < 2.0 * MIN_CIRCLE_RADIUS_MM || dv < 2.0 * MIN_CIRCLE_RADIUS_MM {
        return None;
    }
    let aspect = du.max(dv) / du.min(dv);
    if aspect > MAX_CIRCLE_ASPECT {
        return None;
    }
    let cx = 0.5 * (lo[0] + hi[0]);
    let cy = 0.5 * (lo[1] + hi[1]);
    let radii: Vec<f64> = clean.iter().map(|p| (p[0] - cx).hypot(p[1] - cy)).collect();
    let (mean_r, cv) = mean_and_cv(&radii);
    if cv <= MAX_CIRCLE_CV && mean_r >= MIN_CIRCLE_RADIUS_MM {
        Some(ContourCircle {
            center_mm: [clean_mm(cx), clean_mm(cy)],
            diameter_mm: clean_mm(2.0 * mean_r),
        })
    } else {
        None
    }
}

fn polygon_area_signed(points: &[[f64; 2]]) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0_f64;
    for idx in 0..points.len() {
        let next = (idx + 1) % points.len();
        let (Some(&a), Some(&b)) = (points.get(idx), points.get(next)) else {
            continue;
        };
        sum += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * sum
}

fn emit_point_list(out: &mut String, indent: &str, points: &[[f64; 2]]) {
    let _w = writeln!(out, "{indent}outline = [");
    for (idx, p) in points.iter().enumerate() {
        let comma = if idx + 1 < points.len() { "," } else { "" };
        let _w = writeln!(out, "{indent}  [{}, {}]{comma}", fmt_mm(p[0]), fmt_mm(p[1]));
    }
    let _w = writeln!(out, "{indent}]");
}

fn emit_contour_arcl(
    name: &str,
    width_mm: f64,
    height_mm: f64,
    thickness_mm: f64,
    outer_mm: &[[f64; 2]],
    holes: &[ContourCircle],
    cutouts: &[ContourSlot],
) -> String {
    let mut out = String::new();
    let _w = writeln!(out, "arc {}\n", arc_syntax::VERSION);
    if !holes.is_empty() {
        let _w = writeln!(out, "use std/hole\n");
    }
    let _w = writeln!(out, "part {name} {{");
    let _w = writeln!(out, "  in width = {}", fmt_mm(width_mm));
    let _w = writeln!(out, "  in height = {}", fmt_mm(height_mm));
    let _w = writeln!(out, "  in thickness = {}", fmt_mm(thickness_mm));
    for (idx, hole) in holes.iter().enumerate() {
        let n = idx + 1;
        let _w = writeln!(out, "  in hole{n}_d = {}", fmt_mm(hole.diameter_mm));
    }
    let _w = writeln!(out);
    let _w = writeln!(out, "  body = extrude {{");
    let _w = writeln!(out, "    length = thickness");
    emit_point_list(&mut out, "    ", outer_mm);
    let _w = writeln!(out, "  }}");
    for (idx, hole) in holes.iter().enumerate() {
        let n = idx + 1;
        let _w = writeln!(out);
        let _w = writeln!(
            out,
            "  hole{n} = hole {{ d = hole{n}_d, depth = thickness }}"
        );
        let mut fields = Vec::new();
        if hole.center_mm[0].abs() >= 1e-4 {
            fields.push(format!("at = {}", fmt_mm(hole.center_mm[0])));
        }
        if hole.center_mm[1].abs() >= 1e-4 {
            fields.push(format!("across = {}", fmt_mm(hole.center_mm[1])));
        }
        if fields.is_empty() {
            let _w = writeln!(out, "  join hole{n} in body.end");
        } else {
            let _w = writeln!(
                out,
                "  join hole{n} in body.end {{ {} }}",
                fields.join(", ")
            );
        }
    }
    for (idx, cutout) in cutouts.iter().enumerate() {
        let n = idx + 1;
        let _w = writeln!(out);
        let _w = writeln!(out, "  cutout{n} = extrude {{");
        let _w = writeln!(out, "    cut = true");
        let _w = writeln!(out, "    length = thickness");
        emit_point_list(&mut out, "    ", &cutout.points_mm);
        let _w = writeln!(out, "  }}");
        let _w = writeln!(out, "  join cutout{n} on body");
    }
    let _w = writeln!(out, "}}");
    out
}

pub fn lift_calibrated_contour(
    input: &CalibratedContourInput,
) -> Result<CalibratedContourResult, ScanError> {
    if !(input.px_per_mm.is_finite() && input.thickness_mm.is_finite()) {
        return Err(ScanError::NonFiniteCoordinate);
    }
    if input.px_per_mm <= 0.0 {
        return Err(ScanError::InvalidFormat(
            "px_per_mm must be positive".to_owned(),
        ));
    }
    if input.thickness_mm <= 0.0 {
        return Err(ScanError::InvalidFormat(
            "thickness_mm must be positive".to_owned(),
        ));
    }
    if input.outer_px.len() < 3 {
        return Err(ScanError::InvalidFormat(
            "outer contour requires at least 3 points".to_owned(),
        ));
    }
    check_finite_loop(&input.outer_px)?;
    let scale = 1.0 / input.px_per_mm;
    let raw_outer: Vec<[f64; 2]> = input
        .outer_px
        .iter()
        .map(|p| [p[0] * scale, p[1] * scale])
        .collect();
    let (lo, hi) = uv_box(&raw_outer).ok_or(ScanError::EmptyMesh)?;
    let width_mm = clean_mm(hi[0] - lo[0]);
    let height_mm = clean_mm(hi[1] - lo[1]);
    if width_mm <= 1e-4 || height_mm <= 1e-4 {
        return Err(ScanError::InvalidFormat(
            "outer contour has degenerate bounds".to_owned(),
        ));
    }
    let cx = 0.5 * (lo[0] + hi[0]);
    let cy = 0.5 * (lo[1] + hi[1]);
    let centered_outer: Vec<[f64; 2]> = raw_outer.iter().map(|p| [p[0] - cx, p[1] - cy]).collect();
    let epsilon = (0.15_f64).max(0.002 * width_mm.max(height_mm));
    let mut outer_mm: Vec<[f64; 2]> = simplify_loop(&centered_outer, epsilon)
        .into_iter()
        .map(|p| [clean_mm(p[0]), clean_mm(p[1])])
        .collect();
    if polygon_area_signed(&outer_mm) < 0.0 {
        outer_mm.reverse();
    }
    let mut holes = Vec::new();
    let mut cutouts = Vec::new();
    for inner_px in &input.inner_loops_px {
        if inner_px.len() < 3 {
            continue;
        }
        check_finite_loop(inner_px)?;
        let centered_inner: Vec<[f64; 2]> = inner_px
            .iter()
            .map(|p| [p[0] * scale - cx, p[1] * scale - cy])
            .collect();
        if let Some(circle) = classify_circle(&centered_inner) {
            holes.push(circle);
        } else {
            let mut simplified: Vec<[f64; 2]> = simplify_loop(&centered_inner, epsilon)
                .into_iter()
                .map(|p| [clean_mm(p[0]), clean_mm(p[1])])
                .collect();
            if simplified.len() >= 3 {
                if polygon_area_signed(&simplified) < 0.0 {
                    simplified.reverse();
                }
                cutouts.push(ContourSlot {
                    points_mm: simplified,
                });
            }
        }
    }
    holes.sort_by(|a, b| {
        a.center_mm[0]
            .total_cmp(&b.center_mm[0])
            .then_with(|| a.center_mm[1].total_cmp(&b.center_mm[1]))
            .then_with(|| a.diameter_mm.total_cmp(&b.diameter_mm))
    });
    let thickness_mm = clean_mm(input.thickness_mm);
    let name = sanitize_part_name(&input.name);
    let arcl = emit_contour_arcl(
        &name,
        width_mm,
        height_mm,
        thickness_mm,
        &outer_mm,
        &holes,
        &cutouts,
    );
    Ok(CalibratedContourResult {
        name,
        width_mm,
        height_mm,
        thickness_mm,
        outer_mm,
        holes,
        cutouts,
        arcl,
    })
}
