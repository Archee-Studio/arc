use super::analyze::{
    Seg2, axis_range, bin_index, mean_and_cv, median, percentile, project, slice_mesh,
    transverse_extents,
};
use super::{ScanAxis, ScanBounds, Triangle};

const TURN_STATIONS: usize = 96;
const ANGULAR_BINS: usize = 36;
const INNER_BINS: usize = 24;

#[derive(Clone, Copy, Debug)]
struct StationProfile {
    z: f64,
    r_out: f64,
    r_in: Option<f64>,
}

#[derive(Clone, Debug)]
pub(super) struct RawStep {
    pub(super) z_start: f64,
    pub(super) z_end: f64,
    pub(super) r_out: f64,
    pub(super) r_in: Option<f64>,
}

fn profile_station(segs: &[Seg2], center: [f64; 2], z: f64) -> Option<StationProfile> {
    if segs.is_empty() {
        return None;
    }
    let mut bin_max = vec![0.0_f64; ANGULAR_BINS];
    let mut pts = Vec::with_capacity(segs.len().saturating_mul(2));
    for s in segs {
        pts.push(s.a);
        pts.push(s.b);
    }
    for p in &pts {
        let rx = p[0] - center[0];
        let ry = p[1] - center[1];
        let r = rx.hypot(ry);
        let idx = bin_index(ry.atan2(rx), ANGULAR_BINS);
        if let Some(slot) = bin_max.get_mut(idx) {
            *slot = slot.max(r);
        }
    }
    let mut outer_vals: Vec<f64> = bin_max.into_iter().filter(|r| *r > 1e-4).collect();
    if outer_vals.len() < ANGULAR_BINS / 2 {
        return None;
    }
    let r_out = percentile(&mut outer_vals, 0.75);
    let inner_cutoff = r_out - (0.5_f64).max(0.08 * r_out);
    let mut bin_min = vec![f64::INFINITY; INNER_BINS];
    for p in &pts {
        let rx = p[0] - center[0];
        let ry = p[1] - center[1];
        let r = rx.hypot(ry);
        if r > 0.25 && r < inner_cutoff {
            let idx = bin_index(ry.atan2(rx), INNER_BINS);
            if let Some(slot) = bin_min.get_mut(idx) {
                *slot = slot.min(r);
            }
        }
    }
    let mut inner_vals: Vec<f64> = bin_min.into_iter().filter(|r| r.is_finite()).collect();
    let r_in = if inner_vals.len() >= (INNER_BINS * 7) / 12 {
        let (_, cv) = mean_and_cv(&inner_vals);
        if cv < 0.08 {
            Some(percentile(&mut inner_vals, 0.5))
        } else {
            None
        }
    } else {
        None
    };
    Some(StationProfile { z, r_out, r_in })
}

fn radius_matches(a: f64, b: f64) -> bool {
    let tol = (0.35_f64).max(0.03 * a.max(b));
    (a - b).abs() <= tol
}

fn bore_matches(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => radius_matches(x, y),
        _ => false,
    }
}

fn snap_boundary(triangles: &[Triangle], axis: ScanAxis, approx_z: f64, search_half: f64) -> f64 {
    let mut candidates: Vec<f64> = Vec::new();
    for tri in triangles {
        let a0 = project(tri.v[0], axis).0;
        let a1 = project(tri.v[1], axis).0;
        let a2 = project(tri.v[2], axis).0;
        let is_axial_face = (a0 - a1).abs() < 0.05 && (a1 - a2).abs() < 0.05;
        if is_axial_face && (a0 - approx_z).abs() <= search_half {
            candidates.push(a0);
        }
    }
    if candidates.is_empty() {
        approx_z
    } else {
        median(&mut candidates)
    }
}

fn has_bevel_tris(triangles: &[Triangle], axis: ScanAxis, z0: f64, z1: f64) -> bool {
    let mut hits = 0_usize;
    for tri in triangles {
        let z_mid =
            (project(tri.v[0], axis).0 + project(tri.v[1], axis).0 + project(tri.v[2], axis).0)
                / 3.0;
        if z_mid < z0 - 0.1 || z_mid > z1 + 0.1 {
            continue;
        }
        let na = match axis {
            ScanAxis::X => tri.normal[0].abs(),
            ScanAxis::Y => tri.normal[1].abs(),
            ScanAxis::Z => tri.normal[2].abs(),
        };
        if (0.45..=0.90).contains(&na) {
            hits += 1;
            if hits >= 8 {
                return true;
            }
        }
    }
    false
}

fn fold_end_bevels(triangles: &[Triangle], axis: ScanAxis, merged: &mut Vec<RawStep>) {
    if merged.len() >= 2
        && let (Some(first), Some(second)) = (merged.first(), merged.get(1))
    {
        let len = first.z_end - first.z_start;
        let dr = second.r_out - first.r_out;
        if dr > 0.2
            && len <= (0.35 * second.r_out).max(4.0)
            && has_bevel_tris(triangles, axis, first.z_start, first.z_end + 0.5)
        {
            let z0 = first.z_start;
            merged.remove(0);
            if let Some(new_first) = merged.first_mut() {
                new_first.z_start = z0;
            }
        }
    }
    if merged.len() >= 2
        && let (Some(last), Some(prev)) = (merged.last(), merged.get(merged.len() - 2))
    {
        let len = last.z_end - last.z_start;
        let dr = prev.r_out - last.r_out;
        if dr > 0.2
            && len <= (0.35 * prev.r_out).max(4.0)
            && has_bevel_tris(triangles, axis, last.z_start - 0.5, last.z_end)
        {
            let z1 = last.z_end;
            merged.pop();
            if let Some(new_last) = merged.last_mut() {
                new_last.z_end = z1;
            }
        }
    }
}

pub(super) fn build_turned_steps(
    triangles: &[Triangle],
    bounds: &ScanBounds,
    axis: ScanAxis,
    center: [f64; 2],
) -> Vec<RawStep> {
    let (a_min, a_max) = axis_range(bounds, axis);
    let span = a_max - a_min;
    let n_f = f64::from(u32::try_from(TURN_STATIONS).unwrap_or(96));
    let pitch = span / n_f;
    let mut profiles = Vec::with_capacity(TURN_STATIONS);
    for k in 0..TURN_STATIONS {
        let frac = (f64::from(u32::try_from(k).unwrap_or(0)) + 0.5) / n_f;
        let z = a_min + frac * span;
        let segs = slice_mesh(triangles, axis, z);
        if let Some(prof) = profile_station(&segs, center, z) {
            profiles.push(prof);
        }
    }
    if profiles.is_empty() {
        let (lo, hi) = transverse_extents(bounds, axis);
        let r = 0.25 * ((hi[0] - lo[0]) + (hi[1] - lo[1]));
        return vec![RawStep {
            z_start: a_min,
            z_end: a_max,
            r_out: r,
            r_in: None,
        }];
    }
    let mut clusters: Vec<Vec<StationProfile>> = Vec::new();
    for prof in profiles {
        let joins = clusters
            .last()
            .and_then(|c| c.first())
            .is_some_and(|first| {
                radius_matches(first.r_out, prof.r_out) && bore_matches(first.r_in, prof.r_in)
            });
        if joins {
            if let Some(last) = clusters.last_mut() {
                last.push(prof);
            }
        } else {
            clusters.push(vec![prof]);
        }
    }
    let mut raw: Vec<RawStep> = Vec::with_capacity(clusters.len());
    for (idx, group) in clusters.iter().enumerate() {
        let mut r_outs: Vec<f64> = group.iter().map(|p| p.r_out).collect();
        let r_out = median(&mut r_outs);
        let mut r_ins: Vec<f64> = group.iter().filter_map(|p| p.r_in).collect();
        let r_in = if r_ins.is_empty() {
            None
        } else {
            Some(median(&mut r_ins))
        };
        let z_start = if idx == 0 {
            a_min
        } else {
            let prev_z = clusters
                .get(idx.saturating_sub(1))
                .and_then(|g| g.last())
                .map_or(a_min, |p| p.z);
            let cur_z = group.first().map_or(a_min, |p| p.z);
            snap_boundary(triangles, axis, 0.5 * (prev_z + cur_z), 1.5 * pitch)
        };
        let z_end = if idx + 1 == clusters.len() {
            a_max
        } else {
            let cur_z = group.last().map_or(a_max, |p| p.z);
            let next_z = clusters
                .get(idx + 1)
                .and_then(|g| g.first())
                .map_or(a_max, |p| p.z);
            snap_boundary(triangles, axis, 0.5 * (cur_z + next_z), 1.5 * pitch)
        };
        raw.push(RawStep {
            z_start,
            z_end,
            r_out,
            r_in,
        });
    }
    let mut merged: Vec<RawStep> = Vec::new();
    for step in raw {
        if step.z_end - step.z_start < 0.25 {
            if let Some(last) = merged.last_mut() {
                last.z_end = step.z_end;
            }
            continue;
        }
        let same_as_prev = merged.last().is_some_and(|prev| {
            radius_matches(prev.r_out, step.r_out) && bore_matches(prev.r_in, step.r_in)
        });
        if same_as_prev {
            if let Some(last) = merged.last_mut() {
                last.z_end = step.z_end;
            }
        } else {
            merged.push(step);
        }
    }
    fold_end_bevels(triangles, axis, &mut merged);
    if let Some(first) = merged.first_mut() {
        first.z_start = a_min;
    }
    if let Some(last) = merged.last_mut() {
        last.z_end = a_max;
    }
    merged
}
