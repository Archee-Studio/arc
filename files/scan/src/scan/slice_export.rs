use std::collections::VecDeque;
use std::f64::consts::TAU;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::analyze::{Seg2, clean_mm, mean_and_cv, slice_mesh, uv_box};
use super::{ScanAxis, ScanError, Triangle};

const MIN_CIRCLE_VERTICES: usize = 10;
const MIN_CIRCLE_RADIUS_MM: f64 = 0.1;
const MAX_CIRCLE_ASPECT: f64 = 1.06;
const MAX_CIRCLE_CV: f64 = 0.025;
const MAX_CIRCLE_GAP: f64 = TAU / 3.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SliceContour {
    pub points: Vec<[f64; 2]>,
    pub closed: bool,
    pub is_circle: Option<([f64; 2], f64)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SliceExport {
    pub axis: ScanAxis,
    pub coord_mm: f64,
    pub contours: Vec<SliceContour>,
    pub dxf: String,
    pub svg: String,
}

fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn find_next_seg(
    segs: &[Seg2],
    used: &[bool],
    target: [f64; 2],
    tol: f64,
) -> Option<(usize, [f64; 2])> {
    let mut best: Option<(usize, [f64; 2], f64)> = None;
    for (idx, seg) in segs.iter().enumerate() {
        if used.get(idx).copied().unwrap_or(true) {
            continue;
        }
        let da = dist2(target, seg.a);
        let db = dist2(target, seg.b);
        let (d, other) = if da <= db { (da, seg.b) } else { (db, seg.a) };
        if d <= tol && best.is_none_or(|(_, _, bd)| d < bd) {
            best = Some((idx, other, d));
        }
    }
    best.map(|(idx, other, _)| (idx, other))
}

fn chain_segments(segs: &[Seg2]) -> Vec<(Vec<[f64; 2]>, bool)> {
    if segs.is_empty() {
        return Vec::new();
    }
    let all_pts: Vec<[f64; 2]> = segs.iter().flat_map(|s| [s.a, s.b]).collect();
    let span = uv_box(&all_pts).map_or(1.0, |(lo, hi)| (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1.0));
    let tol = (1e-3_f64).max(1e-4 * span);
    let mut used = vec![false; segs.len()];
    let mut chains = Vec::new();
    for start in 0..segs.len() {
        if used.get(start).copied().unwrap_or(true) {
            continue;
        }
        let Some(&seed) = segs.get(start) else {
            continue;
        };
        if let Some(flag) = used.get_mut(start) {
            *flag = true;
        }
        let mut ring = VecDeque::new();
        ring.push_back(seed.a);
        ring.push_back(seed.b);
        while let Some(&tail) = ring.back() {
            let Some((next_idx, next_pt)) = find_next_seg(segs, &used, tail, tol) else {
                break;
            };
            if let Some(flag) = used.get_mut(next_idx) {
                *flag = true;
            }
            if dist2(next_pt, tail) > 1e-9 {
                ring.push_back(next_pt);
            }
        }
        while let Some(&head) = ring.front() {
            let Some((prev_idx, prev_pt)) = find_next_seg(segs, &used, head, tol) else {
                break;
            };
            if let Some(flag) = used.get_mut(prev_idx) {
                *flag = true;
            }
            if dist2(prev_pt, head) > 1e-9 {
                ring.push_front(prev_pt);
            }
        }
        let closed = ring.len() >= 4
            && ring
                .front()
                .zip(ring.back())
                .is_some_and(|(&a, &b)| dist2(a, b) <= tol);
        if closed {
            let _dup = ring.pop_back();
        }
        let pts: Vec<[f64; 2]> = ring.into_iter().collect();
        if pts.len() >= 2 {
            chains.push((pts, closed));
        }
    }
    chains
}

fn detect_circle(points: &[[f64; 2]]) -> Option<([f64; 2], f64)> {
    if points.len() < MIN_CIRCLE_VERTICES {
        return None;
    }
    let (lo, hi) = uv_box(points)?;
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
    let radii: Vec<f64> = points.iter().map(|p| dist2(*p, [cx, cy])).collect();
    let (mean_r, cv) = mean_and_cv(&radii);
    if mean_r < MIN_CIRCLE_RADIUS_MM || cv > MAX_CIRCLE_CV {
        return None;
    }
    let mut angles: Vec<f64> = points
        .iter()
        .map(|p| (p[1] - cy).atan2(p[0] - cx).rem_euclid(TAU))
        .collect();
    angles.sort_by(f64::total_cmp);
    let mut max_gap = 0.0_f64;
    for idx in 0..angles.len() {
        let next = (idx + 1) % angles.len();
        let (Some(&a), Some(&b)) = (angles.get(idx), angles.get(next)) else {
            continue;
        };
        let gap = if next == 0 { (TAU - a) + b } else { b - a };
        max_gap = max_gap.max(gap);
    }
    if max_gap > MAX_CIRCLE_GAP {
        return None;
    }
    Some(([clean_mm(cx), clean_mm(cy)], clean_mm(mean_r)))
}

fn contour_sort_key(contour: &SliceContour) -> (f64, f64, f64) {
    if let Some((c, r)) = contour.is_circle {
        return (-(r * r * std::f64::consts::PI), c[0], c[1]);
    }
    let (lo, hi) = uv_box(&contour.points).unwrap_or(([0.0, 0.0], [0.0, 0.0]));
    let box_area = (hi[0] - lo[0]) * (hi[1] - lo[1]);
    (-box_area, 0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1]))
}

fn fmt_num(v: f64) -> String {
    let clean = if v.abs() < 1e-6 { 0.0 } else { v };
    format!("{clean:.4}")
}

fn render_dxf(contours: &[SliceContour]) -> String {
    let mut out = String::new();
    let _w = writeln!(out, "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC");
    let _w = writeln!(out, "0\nSECTION\n2\nENTITIES");
    for contour in contours {
        if let Some((center, radius)) = contour.is_circle {
            let _w = writeln!(
                out,
                "0\nCIRCLE\n8\nSLICE\n10\n{}\n20\n{}\n30\n0.0\n40\n{}",
                fmt_num(center[0]),
                fmt_num(center[1]),
                fmt_num(radius)
            );
        } else {
            let flag = if contour.closed { 1 } else { 0 };
            let _w = writeln!(
                out,
                "0\nLWPOLYLINE\n8\nSLICE\n90\n{}\n70\n{flag}",
                contour.points.len()
            );
            for p in &contour.points {
                let _w = writeln!(out, "10\n{}\n20\n{}", fmt_num(p[0]), fmt_num(p[1]));
            }
        }
    }
    let _w = writeln!(out, "0\nENDSEC\n0\nEOF");
    out
}

fn render_svg(contours: &[SliceContour]) -> String {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for contour in contours {
        if let Some((c, r)) = contour.is_circle {
            lo[0] = lo[0].min(c[0] - r);
            lo[1] = lo[1].min(c[1] - r);
            hi[0] = hi[0].max(c[0] + r);
            hi[1] = hi[1].max(c[1] + r);
        } else {
            for p in &contour.points {
                lo[0] = lo[0].min(p[0]);
                lo[1] = lo[1].min(p[1]);
                hi[0] = hi[0].max(p[0]);
                hi[1] = hi[1].max(p[1]);
            }
        }
    }
    if !(lo[0].is_finite() && hi[0].is_finite()) {
        lo = [0.0, 0.0];
        hi = [10.0, 10.0];
    }
    let w = (hi[0] - lo[0]).max(1.0);
    let h = (hi[1] - lo[1]).max(1.0);
    let pad = 0.05 * w.max(h);
    let stroke = (0.005 * w.max(h)).max(0.05);
    let mut out = String::new();
    let _w = writeln!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\">",
        fmt_num(lo[0] - pad),
        fmt_num(lo[1] - pad),
        fmt_num(w + 2.0 * pad),
        fmt_num(h + 2.0 * pad)
    );
    for contour in contours {
        if let Some((center, radius)) = contour.is_circle {
            let _w = writeln!(
                out,
                "  <circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"none\" stroke=\"#111\" stroke-width=\"{}\" />",
                fmt_num(center[0]),
                fmt_num(center[1]),
                fmt_num(radius),
                fmt_num(stroke)
            );
        } else {
            let tag = if contour.closed {
                "polygon"
            } else {
                "polyline"
            };
            let pts: Vec<String> = contour
                .points
                .iter()
                .map(|p| format!("{},{}", fmt_num(p[0]), fmt_num(p[1])))
                .collect();
            let _w = writeln!(
                out,
                "  <{tag} points=\"{}\" fill=\"none\" stroke=\"#111\" stroke-width=\"{}\" />",
                pts.join(" "),
                fmt_num(stroke)
            );
        }
    }
    let _w = writeln!(out, "</svg>");
    out
}

pub fn export_slice(
    triangles: &[Triangle],
    axis: ScanAxis,
    coord_mm: f64,
) -> Result<SliceExport, ScanError> {
    if triangles.is_empty() {
        return Err(ScanError::EmptyMesh);
    }
    if !coord_mm.is_finite() {
        return Err(ScanError::NonFiniteCoordinate);
    }
    for tri in triangles {
        for p in tri.v {
            if !(p[0].is_finite() && p[1].is_finite() && p[2].is_finite()) {
                return Err(ScanError::NonFiniteCoordinate);
            }
        }
    }
    let segs = slice_mesh(triangles, axis, coord_mm);
    let chains = chain_segments(&segs);
    let mut contours: Vec<SliceContour> = chains
        .into_iter()
        .map(|(points, closed)| {
            let is_circle = if closed { detect_circle(&points) } else { None };
            let rounded: Vec<[f64; 2]> = points
                .into_iter()
                .map(|p| [clean_mm(p[0]), clean_mm(p[1])])
                .collect();
            SliceContour {
                points: rounded,
                closed,
                is_circle,
            }
        })
        .collect();
    contours.sort_by(|a, b| {
        let ka = contour_sort_key(a);
        let kb = contour_sort_key(b);
        ka.0.total_cmp(&kb.0)
            .then_with(|| ka.1.total_cmp(&kb.1))
            .then_with(|| ka.2.total_cmp(&kb.2))
    });
    let dxf = render_dxf(&contours);
    let svg = render_svg(&contours);
    Ok(SliceExport {
        axis,
        coord_mm: clean_mm(coord_mm),
        contours,
        dxf,
        svg,
    })
}
