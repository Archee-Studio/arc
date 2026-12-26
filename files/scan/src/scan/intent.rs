use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use super::analyze::{axis_range, clean_mm, median, project, slice_mesh, transverse_extents};
use super::prismatic::detect_holes_at_plane;
use super::turned::RawStep;
use super::{ScanAxis, ScanBounds, ScanHole, Triangle};

const ISO_273_CLEARANCE_MM: [f64; 9] = [3.4, 4.5, 5.5, 6.6, 9.0, 11.0, 13.5, 17.5, 22.0];
const STANDARD_BORES_MM: [f64; 28] = [
    3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 15.0, 17.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0,
    55.0, 60.0, 65.0, 70.0, 75.0, 80.0, 85.0, 90.0, 100.0, 110.0, 120.0, 125.0,
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NominalSnap {
    pub label: String,
    pub snapped_from: f64,
    pub snapped_to: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PatternSpec {
    Circular {
        center_u: f64,
        center_v: f64,
        pcd_mm: f64,
        count: usize,
        hole_d_mm: f64,
        start_deg: f64,
    },
    Grid {
        origin_u: f64,
        origin_v: f64,
        nx: usize,
        ny: usize,
        dx_mm: f64,
        dy_mm: f64,
        hole_d_mm: f64,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CounterboreSpec {
    pub x_mm: f64,
    pub y_mm: f64,
    pub bore_d_mm: f64,
    pub head_d_mm: f64,
    pub head_depth_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChamferEnd {
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct EndChamfer {
    pub end: ChamferEnd,
    pub size_mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SnapMode {
    HoleDiameter,
    GeneralDimension,
}

pub(super) fn snap_nominal(
    raw: f64,
    tol_mm: f64,
    mode: SnapMode,
    label: &str,
    snaps: &mut Vec<NominalSnap>,
) -> f64 {
    if tol_mm <= 0.0 || !raw.is_finite() {
        return clean_mm(raw);
    }
    let mut best = raw;
    let mut best_err = f64::INFINITY;
    let mut best_priority = 0_u8;
    let mut consider = |candidate: f64, priority: u8| {
        let err = (raw - candidate).abs();
        if err <= tol_mm
            && (err + 1e-6 < best_err
                || ((err - best_err).abs() <= 0.04 && priority > best_priority))
        {
            best = candidate;
            best_err = err;
            best_priority = priority;
        }
    };
    if mode == SnapMode::HoleDiameter {
        for &c in &ISO_273_CLEARANCE_MM {
            consider(c, 4);
        }
        for &b in &STANDARD_BORES_MM {
            consider(b, 3);
        }
    }
    consider(raw.round(), 2);
    consider((raw * 2.0).round() * 0.5, 1);
    let snapped = clean_mm(best);
    let orig = clean_mm(raw);
    if (snapped - orig).abs() > 1e-4 {
        snaps.push(NominalSnap {
            label: label.to_owned(),
            snapped_from: orig,
            snapped_to: snapped,
        });
    }
    snapped
}

pub(super) fn fit_circle_kasa(pts: &[[f64; 2]]) -> Option<(f64, f64, f64)> {
    if pts.len() < 3 {
        return None;
    }
    let n = f64::from(u32::try_from(pts.len()).ok()?);
    let mut sx = 0.0;
    let mut sy = 0.0;
    for p in pts {
        sx += p[0];
        sy += p[1];
    }
    let mx = sx / n;
    let my = sy / n;
    let mut suu = 0.0;
    let mut suv = 0.0;
    let mut svv = 0.0;
    let mut suuu = 0.0;
    let mut svvv = 0.0;
    let mut suvv = 0.0;
    let mut svuu = 0.0;
    for p in pts {
        let u = p[0] - mx;
        let v = p[1] - my;
        suu += u * u;
        suv += u * v;
        svv += v * v;
        suuu += u * u * u;
        svvv += v * v * v;
        suvv += u * v * v;
        svuu += v * u * u;
    }
    let det = suu * svv - suv * suv;
    if det.abs() < 1e-10 {
        return None;
    }
    let b1 = 0.5 * (suuu + suvv);
    let b2 = 0.5 * (svvv + svuu);
    let uc = (b1 * svv - b2 * suv) / det;
    let vc = (suu * b2 - suv * b1) / det;
    let cx = mx + uc;
    let cy = my + vc;
    let r_sq = uc * uc + vc * vc + (suu + svv) / n;
    if r_sq <= 0.0 || !r_sq.is_finite() {
        return None;
    }
    Some((cx, cy, r_sq.sqrt()))
}

fn try_circular_pattern(group: &[&ScanHole], tol_mm: f64) -> Option<PatternSpec> {
    if group.len() < 3 {
        return None;
    }
    let pts: Vec<[f64; 2]> = group.iter().map(|h| [h.x_mm, h.y_mm]).collect();
    let (cx, cy, r) = fit_circle_kasa(&pts)?;
    if r < 1.0 {
        return None;
    }
    let r_tol = (0.5_f64).max(0.04 * r).max(2.0 * tol_mm);
    if pts
        .iter()
        .any(|p| ((p[0] - cx).hypot(p[1] - cy) - r).abs() > r_tol)
    {
        return None;
    }
    let mut angles: Vec<f64> = pts
        .iter()
        .map(|p| (p[1] - cy).atan2(p[0] - cx).rem_euclid(TAU))
        .collect();
    angles.sort_by(f64::total_cmp);
    let count = angles.len();
    let count_f = f64::from(u32::try_from(count).ok()?);
    let expected_step = TAU / count_f;
    let ang_tol = (3.5_f64.to_radians()).max((r_tol / r).min(0.2));
    for i in 0..count {
        let a = angles.get(i).copied().unwrap_or(0.0);
        let b = if i + 1 < count {
            angles.get(i + 1).copied().unwrap_or(0.0)
        } else {
            angles.first().copied().unwrap_or(0.0) + TAU
        };
        let gap = b - a;
        if (gap - expected_step).abs() > ang_tol {
            return None;
        }
    }
    let mut diams: Vec<f64> = group.iter().map(|h| h.diameter_mm).collect();
    let hole_d = clean_mm(median(&mut diams));
    let start_deg = clean_mm(angles.first().copied().unwrap_or(0.0).to_degrees());
    let cu = if cx.abs() < 0.25 { 0.0 } else { clean_mm(cx) };
    let cv = if cy.abs() < 0.25 { 0.0 } else { clean_mm(cy) };
    Some(PatternSpec::Circular {
        center_u: cu,
        center_v: cv,
        pcd_mm: clean_mm(2.0 * r),
        count,
        hole_d_mm: hole_d,
        start_deg,
    })
}

fn cluster_1d(values: &[f64], tol: f64) -> Vec<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mut groups: Vec<Vec<f64>> = Vec::new();
    for val in sorted {
        let joins = groups
            .last()
            .and_then(|g| g.first())
            .is_some_and(|first| (val - *first).abs() <= tol);
        if joins {
            if let Some(last) = groups.last_mut() {
                last.push(val);
            }
        } else {
            groups.push(vec![val]);
        }
    }
    groups
        .into_iter()
        .map(|mut g| clean_mm(median(&mut g)))
        .collect()
}

fn uniform_step(coords: &[f64], tol: f64) -> Option<f64> {
    if coords.len() < 2 {
        return Some(0.0);
    }
    let mut diffs = Vec::with_capacity(coords.len().saturating_sub(1));
    for i in 1..coords.len() {
        let (Some(&a), Some(&b)) = (coords.get(i - 1), coords.get(i)) else {
            continue;
        };
        diffs.push(b - a);
    }
    let step = median(&mut diffs);
    if step < 0.5 {
        return None;
    }
    if diffs.iter().all(|&d| (d - step).abs() <= tol) {
        Some(clean_mm(step))
    } else {
        None
    }
}

fn try_grid_pattern(group: &[&ScanHole], tol_mm: f64) -> Option<PatternSpec> {
    if group.len() < 3 {
        return None;
    }
    let pos_tol = (0.5_f64).max(2.0 * tol_mm);
    let xs: Vec<f64> = group.iter().map(|h| h.x_mm).collect();
    let ys: Vec<f64> = group.iter().map(|h| h.y_mm).collect();
    let ux = cluster_1d(&xs, pos_tol);
    let uy = cluster_1d(&ys, pos_tol);
    if ux.len().saturating_mul(uy.len()) != group.len() {
        return None;
    }
    let dx = uniform_step(&ux, pos_tol)?;
    let dy = uniform_step(&uy, pos_tol)?;
    let mut diams: Vec<f64> = group.iter().map(|h| h.diameter_mm).collect();
    let hole_d = clean_mm(median(&mut diams));
    Some(PatternSpec::Grid {
        origin_u: ux.first().copied().unwrap_or(0.0),
        origin_v: uy.first().copied().unwrap_or(0.0),
        nx: ux.len(),
        ny: uy.len(),
        dx_mm: dx,
        dy_mm: dy,
        hole_d_mm: hole_d,
    })
}

pub(super) fn detect_hole_patterns(holes: &[ScanHole], tol_mm: f64) -> Vec<PatternSpec> {
    if holes.len() < 3 {
        return Vec::new();
    }
    let d_tol = (0.4_f64).max(2.0 * tol_mm);
    let mut used = vec![false; holes.len()];
    let mut patterns = Vec::new();
    for i in 0..holes.len() {
        if used.get(i).copied().unwrap_or(true) {
            continue;
        }
        let Some(base) = holes.get(i) else {
            continue;
        };
        let mut group: Vec<&ScanHole> = Vec::new();
        let mut idxs = Vec::new();
        for (j, h) in holes.iter().enumerate() {
            if !used.get(j).copied().unwrap_or(true)
                && (h.diameter_mm - base.diameter_mm).abs() <= d_tol
            {
                group.push(h);
                idxs.push(j);
            }
        }
        if group.len() < 3 {
            continue;
        }
        let found = try_grid_pattern(&group, tol_mm)
            .filter(|p| matches!(p, PatternSpec::Grid { nx, ny, .. } if *nx >= 2 && *ny >= 2))
            .or_else(|| try_circular_pattern(&group, tol_mm))
            .or_else(|| try_grid_pattern(&group, tol_mm));
        if let Some(pat) = found {
            for idx in idxs {
                if let Some(slot) = used.get_mut(idx) {
                    *slot = true;
                }
            }
            patterns.push(pat);
        }
    }
    patterns
}

pub(super) fn detect_counterbores(
    triangles: &[Triangle],
    bounds: &ScanBounds,
    axis: ScanAxis,
    holes: &[ScanHole],
) -> Vec<CounterboreSpec> {
    if holes.is_empty() {
        return Vec::new();
    }
    let (a_min, a_max) = axis_range(bounds, axis);
    let span = a_max - a_min;
    if span < 1.0 {
        return Vec::new();
    }
    let stations = 16_usize;
    let n_f = f64::from(u32::try_from(stations).unwrap_or(16));
    type StationHoles = (f64, Vec<(f64, f64, f64)>);
    let mut station_holes: Vec<StationHoles> = Vec::with_capacity(stations);
    for k in 0..stations {
        let frac = (f64::from(u32::try_from(k).unwrap_or(0)) + 0.5) / n_f;
        let z = a_min + frac * span;
        station_holes.push((z, detect_holes_at_plane(triangles, bounds, axis, z)));
    }
    let mut specs = Vec::new();
    for hole in holes {
        let r_bore = 0.5 * hole.diameter_mm;
        let center_tol = (0.75_f64).max(0.15 * r_bore);
        let mut wide_from_top = Vec::new();
        let mut wide_from_bot = Vec::new();
        for &(z, ref found) in &station_holes {
            let wider = found
                .iter()
                .filter(|&&(hx, hy, hr)| {
                    (hx - hole.x_mm).hypot(hy - hole.y_mm) <= center_tol && hr > r_bore + 0.5
                })
                .map(|&(_, _, hr)| hr)
                .fold(0.0_f64, f64::max);
            if wider > r_bore + 0.5 {
                if z > a_min + 0.5 * span {
                    wide_from_top.push((a_max - z, wider));
                } else {
                    wide_from_bot.push((z - a_min, wider));
                }
            }
        }
        let chosen = if wide_from_top.len() >= wide_from_bot.len() {
            &wide_from_top
        } else {
            &wide_from_bot
        };
        if chosen.is_empty() {
            continue;
        }
        let mut head_rs: Vec<f64> = chosen.iter().map(|&(_, r)| r).collect();
        let head_d = clean_mm(2.0 * median(&mut head_rs));
        let max_depth = chosen.iter().map(|&(d, _)| d).fold(0.0_f64, f64::max) + 0.5 * (span / n_f);
        let head_depth = clean_mm(max_depth.min(0.85 * span));
        if head_depth >= 0.5 && head_d > hole.diameter_mm + 0.8 {
            specs.push(CounterboreSpec {
                x_mm: hole.x_mm,
                y_mm: hole.y_mm,
                bore_d_mm: hole.diameter_mm,
                head_d_mm: head_d,
                head_depth_mm: head_depth,
            });
        }
    }
    specs
}

fn end_chamfer_size(
    triangles: &[Triangle],
    axis: ScanAxis,
    center: [f64; 2],
    z_end: f64,
    inward_sign: f64,
    r_step: f64,
    step_len: f64,
) -> Option<f64> {
    let max_c = (0.35 * r_step).min(0.45 * step_len);
    if max_c < 0.4 {
        return None;
    }
    let mut bevel_sizes = Vec::new();
    for tri in triangles {
        let p0 = project(tri.v[0], axis);
        let p1 = project(tri.v[1], axis);
        let p2 = project(tri.v[2], axis);
        let z_mid = (p0.0 + p1.0 + p2.0) / 3.0;
        let dist_in = (z_mid - z_end) * inward_sign;
        if dist_in < -0.05 || dist_in > max_c + 0.25 {
            continue;
        }
        let na = match axis {
            ScanAxis::X => tri.normal[0].abs(),
            ScanAxis::Y => tri.normal[1].abs(),
            ScanAxis::Z => tri.normal[2].abs(),
        };
        if !(0.45..=0.90).contains(&na) {
            continue;
        }
        let rs = [p0.1, p1.1, p2.1].map(|uv| (uv[0] - center[0]).hypot(uv[1] - center[1]));
        let r_lo = rs[0].min(rs[1]).min(rs[2]);
        let r_hi = rs[0].max(rs[1]).max(rs[2]);
        let dz = (p0.0.max(p1.0).max(p2.0) - p0.0.min(p1.0).min(p2.0)).abs();
        let dr = r_hi - r_lo;
        if dr >= 0.35 && dz >= 0.35 && (r_hi - r_step).abs() <= 0.6 && (dr - dz).abs() <= 0.45 * dz
        {
            bevel_sizes.push(0.5 * (dr + dz));
        }
    }
    if bevel_sizes.len() >= 8 {
        let c = clean_mm(median(&mut bevel_sizes));
        if c >= 0.35 && c <= max_c + 0.2 {
            return Some(c);
        }
    }
    let z_probe = z_end + inward_sign * 0.15;
    let segs = slice_mesh(triangles, axis, z_probe);
    if segs.is_empty() {
        return None;
    }
    let mut rs: Vec<f64> = segs
        .iter()
        .flat_map(|s| [s.a, s.b])
        .map(|uv| (uv[0] - center[0]).hypot(uv[1] - center[1]))
        .collect();
    let r_edge = median(&mut rs);
    let drop = r_step - r_edge;
    if drop >= 0.4 && drop <= max_c {
        let z_half = z_end + inward_sign * (0.5 * drop);
        let segs_half = slice_mesh(triangles, axis, z_half);
        if !segs_half.is_empty() {
            let mut rs_h: Vec<f64> = segs_half
                .iter()
                .flat_map(|s| [s.a, s.b])
                .map(|uv| (uv[0] - center[0]).hypot(uv[1] - center[1]))
                .collect();
            let r_half = median(&mut rs_h);
            let expected = r_edge + 0.5 * drop;
            if (r_half - expected).abs() <= (0.35_f64).max(0.25 * drop) {
                return Some(clean_mm(drop + 0.15));
            }
        }
    }
    None
}

pub(super) fn detect_end_chamfers(
    triangles: &[Triangle],
    bounds: &ScanBounds,
    axis: ScanAxis,
    steps: &[RawStep],
) -> Vec<EndChamfer> {
    let (lo, hi) = transverse_extents(bounds, axis);
    let center = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])];
    let mut out = Vec::new();
    if let Some(first) = steps.first()
        && let Some(size_mm) = end_chamfer_size(
            triangles,
            axis,
            center,
            first.z_start,
            1.0,
            first.r_out,
            first.z_end - first.z_start,
        )
    {
        out.push(EndChamfer {
            end: ChamferEnd::Start,
            size_mm,
        });
    }
    if let Some(last) = steps.last()
        && let Some(size_mm) = end_chamfer_size(
            triangles,
            axis,
            center,
            last.z_end,
            -1.0,
            last.r_out,
            last.z_end - last.z_start,
        )
    {
        out.push(EndChamfer {
            end: ChamferEnd::End,
            size_mm,
        });
    }
    out
}
