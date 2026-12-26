use std::f64::consts::TAU;

use super::prismatic::detect_through_holes;
use super::residual::{prismatic_residuals, turned_residuals};
use super::turned::{RawStep, build_turned_steps};
use super::{ScanAxis, ScanBounds, ScanError, ScanHole, ScanKind, ScanStep, Triangle};

const EVAL_STATIONS: usize = 15;
const EVAL_BINS: usize = 24;
pub(super) const MIN_SPAN_MM: f64 = 1e-4;

#[derive(Clone, Copy, Debug)]
pub(super) struct Seg2 {
    pub(super) a: [f64; 2],
    pub(super) b: [f64; 2],
}

#[derive(Clone, Debug)]
pub(super) struct Analysis {
    pub(super) bounds: ScanBounds,
    pub(super) centroid: [f64; 3],
    pub(super) axis: ScanAxis,
    pub(super) kind: ScanKind,
    pub(super) steps: Vec<ScanStep>,
    pub(super) raw_steps: Vec<RawStep>,
    pub(super) width_mm: Option<f64>,
    pub(super) height_mm: Option<f64>,
    pub(super) depth_mm: Option<f64>,
    pub(super) holes: Vec<ScanHole>,
    pub(super) rms_error_mm: f64,
    pub(super) max_error_mm: f64,
}

pub(super) fn clean_mm(v: f64) -> f64 {
    let rounded = (v * 100.0).round() / 100.0;
    if rounded.abs() < 1e-9 { 0.0 } else { rounded }
}

pub(super) fn project(p: [f64; 3], axis: ScanAxis) -> (f64, [f64; 2]) {
    match axis {
        ScanAxis::X => (p[0], [p[1], p[2]]),
        ScanAxis::Y => (p[1], [p[2], p[0]]),
        ScanAxis::Z => (p[2], [p[0], p[1]]),
    }
}

pub(super) fn axis_range(bounds: &ScanBounds, axis: ScanAxis) -> (f64, f64) {
    match axis {
        ScanAxis::X => (bounds.min[0], bounds.max[0]),
        ScanAxis::Y => (bounds.min[1], bounds.max[1]),
        ScanAxis::Z => (bounds.min[2], bounds.max[2]),
    }
}

pub(super) fn transverse_extents(bounds: &ScanBounds, axis: ScanAxis) -> ([f64; 2], [f64; 2]) {
    match axis {
        ScanAxis::X => (
            [bounds.min[1], bounds.min[2]],
            [bounds.max[1], bounds.max[2]],
        ),
        ScanAxis::Y => (
            [bounds.min[2], bounds.min[0]],
            [bounds.max[2], bounds.max[0]],
        ),
        ScanAxis::Z => (
            [bounds.min[0], bounds.min[1]],
            [bounds.max[0], bounds.max[1]],
        ),
    }
}

fn bounds_and_centroid(triangles: &[Triangle]) -> Result<(ScanBounds, [f64; 3]), ScanError> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut sum = [0.0_f64; 3];
    let mut weight = 0.0_f64;
    for tri in triangles {
        for p in tri.v {
            for k in 0..3 {
                if let (Some(lo), Some(hi), Some(&val)) = (min.get_mut(k), max.get_mut(k), p.get(k))
                {
                    *lo = lo.min(val);
                    *hi = hi.max(val);
                }
            }
        }
        let e1 = [
            tri.v[1][0] - tri.v[0][0],
            tri.v[1][1] - tri.v[0][1],
            tri.v[1][2] - tri.v[0][2],
        ];
        let e2 = [
            tri.v[2][0] - tri.v[0][0],
            tri.v[2][1] - tri.v[0][1],
            tri.v[2][2] - tri.v[0][2],
        ];
        let cx = e1[1] * e2[2] - e1[2] * e2[1];
        let cy = e1[2] * e2[0] - e1[0] * e2[2];
        let cz = e1[0] * e2[1] - e1[1] * e2[0];
        let area = 0.5 * (cx * cx + cy * cy + cz * cz).sqrt();
        let w = if area > 1e-12 { area } else { 1.0 };
        let mid = [
            (tri.v[0][0] + tri.v[1][0] + tri.v[2][0]) / 3.0,
            (tri.v[0][1] + tri.v[1][1] + tri.v[2][1]) / 3.0,
            (tri.v[0][2] + tri.v[1][2] + tri.v[2][2]) / 3.0,
        ];
        sum[0] += mid[0] * w;
        sum[1] += mid[1] * w;
        sum[2] += mid[2] * w;
        weight += w;
    }
    if !(min[0].is_finite() && max[0].is_finite()) || weight <= 0.0 {
        return Err(ScanError::EmptyMesh);
    }
    let centroid = [sum[0] / weight, sum[1] / weight, sum[2] / weight];
    Ok((ScanBounds { min, max }, centroid))
}

pub(super) fn slice_mesh(triangles: &[Triangle], axis: ScanAxis, plane: f64) -> Vec<Seg2> {
    let mut segs = Vec::new();
    for tri in triangles {
        let p0 = project(tri.v[0], axis);
        let p1 = project(tri.v[1], axis);
        let p2 = project(tri.v[2], axis);
        let pts = [p0, p1, p2];
        let edges = [(0_usize, 1_usize), (1, 2), (2, 0)];
        let mut hits: [[f64; 2]; 3] = [[0.0, 0.0]; 3];
        let mut count = 0_usize;
        for (ia, ib) in edges {
            let (Some(&(a0, uv0)), Some(&(a1, uv1))) = (pts.get(ia), pts.get(ib)) else {
                continue;
            };
            let d0 = a0 - plane;
            let d1 = a1 - plane;
            let crosses = (d0 <= 0.0 && d1 > 0.0) || (d1 <= 0.0 && d0 > 0.0);
            if !crosses {
                continue;
            }
            let denom = a1 - a0;
            if denom.abs() < 1e-12 {
                continue;
            }
            let t = (plane - a0) / denom;
            let hit = [
                uv0[0] + t * (uv1[0] - uv0[0]),
                uv0[1] + t * (uv1[1] - uv0[1]),
            ];
            if let Some(slot) = hits.get_mut(count) {
                *slot = hit;
                count += 1;
            }
        }
        if count >= 2 {
            let a = hits[0];
            let b = hits[1];
            if (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-9 {
                segs.push(Seg2 { a, b });
            }
        }
    }
    segs
}

pub(super) fn median(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    let mid = values.len() / 2;
    if values.len().is_multiple_of(2) {
        let a = values.get(mid.saturating_sub(1)).copied().unwrap_or(0.0);
        let b = values.get(mid).copied().unwrap_or(0.0);
        0.5 * (a + b)
    } else {
        values.get(mid).copied().unwrap_or(0.0)
    }
}

pub(super) fn percentile(values: &mut [f64], frac: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    let max_idx = values.len().saturating_sub(1);
    let max_f = f64::from(u32::try_from(max_idx).unwrap_or(u32::MAX));
    let target = (frac.clamp(0.0, 1.0) * max_f).round();
    let idx = usize::try_from(format!("{target:.0}").parse::<u32>().unwrap_or(0))
        .unwrap_or(0)
        .min(max_idx);
    values.get(idx).copied().unwrap_or(0.0)
}

fn seg_points(segs: &[Seg2]) -> Vec<[f64; 2]> {
    let mut pts = Vec::with_capacity(segs.len().saturating_mul(3));
    for s in segs {
        pts.push(s.a);
        pts.push(s.b);
        pts.push([0.5 * (s.a[0] + s.b[0]), 0.5 * (s.a[1] + s.b[1])]);
    }
    pts
}

pub(super) fn uv_box(pts: &[[f64; 2]]) -> Option<([f64; 2], [f64; 2])> {
    let first = pts.first()?;
    let mut lo = *first;
    let mut hi = *first;
    for p in pts {
        lo[0] = lo[0].min(p[0]);
        lo[1] = lo[1].min(p[1]);
        hi[0] = hi[0].max(p[0]);
        hi[1] = hi[1].max(p[1]);
    }
    Some((lo, hi))
}

pub(super) fn bin_index(angle: f64, bins: usize) -> usize {
    let norm = angle.rem_euclid(TAU) / TAU;
    let n_f = f64::from(u32::try_from(bins).unwrap_or(36));
    let scaled = (norm * n_f).floor();
    let raw = format!("{scaled:.0}").parse::<usize>().unwrap_or(0);
    raw.min(bins.saturating_sub(1))
}

pub(super) fn mean_and_cv(values: &[f64]) -> (f64, f64) {
    if values.is_empty() {
        return (0.0, 1.0);
    }
    let count = f64::from(u32::try_from(values.len()).unwrap_or(1));
    let mean = values.iter().sum::<f64>() / count;
    if mean.abs() < 1e-9 {
        return (0.0, 1.0);
    }
    let var = values
        .iter()
        .map(|v| {
            let d = *v - mean;
            d * d
        })
        .sum::<f64>()
        / count;
    (mean, var.sqrt() / mean)
}

#[derive(Clone, Copy, Debug)]
struct AxisTurnScore {
    axis: ScanAxis,
    span: f64,
    round_frac: f64,
    mean_cv: f64,
    qualifies: bool,
}

fn evaluate_turn_axis(
    triangles: &[Triangle],
    bounds: &ScanBounds,
    axis: ScanAxis,
) -> AxisTurnScore {
    let (a_min, a_max) = axis_range(bounds, axis);
    let span = a_max - a_min;
    if span < MIN_SPAN_MM {
        return AxisTurnScore {
            axis,
            span,
            round_frac: 0.0,
            mean_cv: 1.0,
            qualifies: false,
        };
    }
    let mut valid = 0_usize;
    let mut round = 0_usize;
    let mut cv_sum = 0.0_f64;
    let mut centers: Vec<[f64; 2]> = Vec::new();
    let mut max_r_seen = 0.0_f64;
    let n_f = f64::from(u32::try_from(EVAL_STATIONS).unwrap_or(15));
    for k in 0..EVAL_STATIONS {
        let frac = (f64::from(u32::try_from(k).unwrap_or(0)) + 0.5) / n_f;
        let z = a_min + frac * span;
        let segs = slice_mesh(triangles, axis, z);
        let pts = seg_points(&segs);
        let Some((lo, hi)) = uv_box(&pts) else {
            continue;
        };
        let du = hi[0] - lo[0];
        let dv = hi[1] - lo[1];
        if du < 1e-4 || dv < 1e-4 {
            continue;
        }
        let center = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])];
        let aspect = du.max(dv) / du.min(dv);
        let mut bin_max = vec![0.0_f64; EVAL_BINS];
        for p in &pts {
            let rx = p[0] - center[0];
            let ry = p[1] - center[1];
            let r = rx.hypot(ry);
            let idx = bin_index(ry.atan2(rx), EVAL_BINS);
            if let Some(slot) = bin_max.get_mut(idx) {
                *slot = slot.max(r);
            }
        }
        let filled: Vec<f64> = bin_max.into_iter().filter(|r| *r > 1e-4).collect();
        if filled.len() < (EVAL_BINS * 2) / 3 {
            continue;
        }
        let (mean_r, cv) = mean_and_cv(&filled);
        max_r_seen = max_r_seen.max(mean_r);
        centers.push(center);
        valid += 1;
        cv_sum += cv;
        if cv < 0.065 && aspect < 1.12 {
            round += 1;
        }
    }
    if valid == 0 || max_r_seen < 1e-4 {
        return AxisTurnScore {
            axis,
            span,
            round_frac: 0.0,
            mean_cv: 1.0,
            qualifies: false,
        };
    }
    let valid_f = f64::from(u32::try_from(valid).unwrap_or(1));
    let round_f = f64::from(u32::try_from(round).unwrap_or(0));
    let round_frac = round_f / valid_f;
    let mean_cv = cv_sum / valid_f;
    let mut us: Vec<f64> = centers.iter().map(|c| c[0]).collect();
    let mut vs: Vec<f64> = centers.iter().map(|c| c[1]).collect();
    let med_u = median(&mut us);
    let med_v = median(&mut vs);
    let max_drift = centers
        .iter()
        .map(|c| (c[0] - med_u).hypot(c[1] - med_v))
        .fold(0.0_f64, f64::max);
    let coaxial_drift = max_drift / max_r_seen;
    let qualifies = round_frac >= 0.70 && mean_cv < 0.065 && coaxial_drift < 0.08;
    AxisTurnScore {
        axis,
        span,
        round_frac,
        mean_cv,
        qualifies,
    }
}

pub(super) fn analyze_mesh(triangles: &[Triangle]) -> Result<Analysis, ScanError> {
    let (bounds, centroid) = bounds_and_centroid(triangles)?;
    let axes = [ScanAxis::X, ScanAxis::Y, ScanAxis::Z];
    let scores: Vec<AxisTurnScore> = axes
        .iter()
        .map(|&ax| evaluate_turn_axis(triangles, &bounds, ax))
        .collect();
    let best_turned = scores
        .iter()
        .filter(|s| s.qualifies)
        .max_by(|a, b| {
            a.round_frac
                .total_cmp(&b.round_frac)
                .then_with(|| b.mean_cv.total_cmp(&a.mean_cv))
                .then_with(|| a.span.total_cmp(&b.span))
        })
        .copied();
    if let Some(chosen) = best_turned {
        let axis = chosen.axis;
        let (lo, hi) = transverse_extents(&bounds, axis);
        let center = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])];
        let raw_steps = build_turned_steps(triangles, &bounds, axis, center);
        let (rms_error_mm, max_error_mm) = turned_residuals(triangles, axis, center, &raw_steps);
        let steps: Vec<ScanStep> = raw_steps
            .iter()
            .map(|s| ScanStep {
                diameter_mm: clean_mm(2.0 * s.r_out),
                length_mm: clean_mm(s.z_end - s.z_start),
                bore_diameter_mm: s.r_in.map(|r| clean_mm(2.0 * r)),
            })
            .collect();
        return Ok(Analysis {
            bounds,
            centroid,
            axis,
            kind: ScanKind::Turned,
            steps,
            raw_steps,
            width_mm: None,
            height_mm: None,
            depth_mm: None,
            holes: Vec::new(),
            rms_error_mm: clean_mm(rms_error_mm),
            max_error_mm: clean_mm(max_error_mm),
        });
    }
    let mut hole_candidates: Vec<(ScanAxis, Vec<ScanHole>, f64)> = axes
        .iter()
        .map(|&ax| {
            let (a_min, a_max) = axis_range(&bounds, ax);
            (
                ax,
                detect_through_holes(triangles, &bounds, ax),
                a_max - a_min,
            )
        })
        .collect();
    hole_candidates.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| b.2.total_cmp(&a.2)));
    let (axis, holes) = match hole_candidates.into_iter().next() {
        Some((ax, h, _)) if !h.is_empty() => (ax, h),
        _ => {
            let dominant = axes
                .into_iter()
                .max_by(|&a, &b| {
                    let (a0, a1) = axis_range(&bounds, a);
                    let (b0, b1) = axis_range(&bounds, b);
                    (a1 - a0).total_cmp(&(b1 - b0))
                })
                .unwrap_or(ScanAxis::Z);
            (dominant, Vec::new())
        }
    };
    let (a_min, a_max) = axis_range(&bounds, axis);
    let (lo, hi) = transverse_extents(&bounds, axis);
    let width_mm = clean_mm(hi[0] - lo[0]);
    let height_mm = clean_mm(hi[1] - lo[1]);
    let depth_mm = clean_mm(a_max - a_min);
    let (rms_error_mm, max_error_mm) = prismatic_residuals(triangles, &bounds, axis, &holes);
    Ok(Analysis {
        bounds,
        centroid,
        axis,
        kind: ScanKind::Prismatic,
        steps: Vec::new(),
        raw_steps: Vec::new(),
        width_mm: Some(width_mm),
        height_mm: Some(height_mm),
        depth_mm: Some(depth_mm),
        holes,
        rms_error_mm: clean_mm(rms_error_mm),
        max_error_mm: clean_mm(max_error_mm),
    })
}
