use super::analyze::{axis_range, project, transverse_extents};
use super::turned::RawStep;
use super::{ScanAxis, ScanBounds, ScanHole, Triangle};

fn clamp_dist(val: f64, lo: f64, hi: f64) -> f64 {
    if val < lo {
        lo - val
    } else if val > hi {
        val - hi
    } else {
        0.0
    }
}

fn turned_point_residual(a: f64, r: f64, steps: &[RawStep]) -> f64 {
    let mut best = f64::INFINITY;
    for (idx, step) in steps.iter().enumerate() {
        let dz = clamp_dist(a, step.z_start, step.z_end);
        let d_out = (r - step.r_out).hypot(dz);
        best = best.min(d_out);
        if let Some(r_in) = step.r_in {
            let d_in = (r - r_in).hypot(dz);
            best = best.min(d_in);
        }
        if idx == 0 {
            let dr = clamp_dist(r, step.r_in.unwrap_or(0.0), step.r_out);
            best = best.min((a - step.z_start).hypot(dr));
        }
        if idx + 1 == steps.len() {
            let dr = clamp_dist(r, step.r_in.unwrap_or(0.0), step.r_out);
            best = best.min((a - step.z_end).hypot(dr));
        }
        if let Some(next) = steps.get(idx + 1) {
            let z_sh = step.z_end;
            let lo_out = step.r_out.min(next.r_out);
            let hi_out = step.r_out.max(next.r_out);
            if hi_out - lo_out > 1e-6 {
                let dr = clamp_dist(r, lo_out, hi_out);
                best = best.min((a - z_sh).hypot(dr));
            }
            let r_in_a = step.r_in.unwrap_or(0.0);
            let r_in_b = next.r_in.unwrap_or(0.0);
            if (r_in_a - r_in_b).abs() > 1e-6 {
                let dr = clamp_dist(r, r_in_a.min(r_in_b), r_in_a.max(r_in_b));
                best = best.min((a - z_sh).hypot(dr));
            }
        }
    }
    best
}

pub(super) fn turned_residuals(
    triangles: &[Triangle],
    axis: ScanAxis,
    center: [f64; 2],
    steps: &[RawStep],
) -> (f64, f64) {
    let mut sum_sq = 0.0_f64;
    let mut max_err = 0.0_f64;
    let mut count = 0_u64;
    for tri in triangles {
        let mid = [
            (tri.v[0][0] + tri.v[1][0] + tri.v[2][0]) / 3.0,
            (tri.v[0][1] + tri.v[1][1] + tri.v[2][1]) / 3.0,
            (tri.v[0][2] + tri.v[1][2] + tri.v[2][2]) / 3.0,
        ];
        for p in [tri.v[0], tri.v[1], tri.v[2], mid] {
            let (a, uv) = project(p, axis);
            let r = (uv[0] - center[0]).hypot(uv[1] - center[1]);
            let d = turned_point_residual(a, r, steps);
            sum_sq += d * d;
            max_err = max_err.max(d);
            count += 1;
        }
    }
    if count == 0 {
        return (0.0, 0.0);
    }
    let count_f = f64::from(u32::try_from(count).unwrap_or(u32::MAX));
    ((sum_sq / count_f).sqrt(), max_err)
}

fn prismatic_point_residual(
    a_rel: f64,
    u_rel: f64,
    v_rel: f64,
    hw: f64,
    hh: f64,
    depth: f64,
    holes: &[ScanHole],
) -> f64 {
    let da = clamp_dist(a_rel, 0.0, depth);
    let du = clamp_dist(u_rel, -hw, hw);
    let dv = clamp_dist(v_rel, -hh, hh);
    let mut best = f64::INFINITY;
    best = best.min((u_rel.abs() - hw).abs().hypot(dv.hypot(da)));
    best = best.min((v_rel.abs() - hh).abs().hypot(du.hypot(da)));
    best = best.min(a_rel.abs().hypot(du.hypot(dv)));
    best = best.min((a_rel - depth).abs().hypot(du.hypot(dv)));
    for hole in holes {
        let r = (u_rel - hole.x_mm).hypot(v_rel - hole.y_mm);
        let d_hole = (r - 0.5 * hole.diameter_mm).hypot(da);
        best = best.min(d_hole);
    }
    best
}

pub(super) fn prismatic_residuals(
    triangles: &[Triangle],
    bounds: &ScanBounds,
    axis: ScanAxis,
    holes: &[ScanHole],
) -> (f64, f64) {
    let (a_min, a_max) = axis_range(bounds, axis);
    let (lo, hi) = transverse_extents(bounds, axis);
    let hw = 0.5 * (hi[0] - lo[0]);
    let hh = 0.5 * (hi[1] - lo[1]);
    let cu = 0.5 * (lo[0] + hi[0]);
    let cv = 0.5 * (lo[1] + hi[1]);
    let depth = a_max - a_min;
    let mut sum_sq = 0.0_f64;
    let mut max_err = 0.0_f64;
    let mut count = 0_u64;
    for tri in triangles {
        let mid = [
            (tri.v[0][0] + tri.v[1][0] + tri.v[2][0]) / 3.0,
            (tri.v[0][1] + tri.v[1][1] + tri.v[2][1]) / 3.0,
            (tri.v[0][2] + tri.v[1][2] + tri.v[2][2]) / 3.0,
        ];
        for p in [tri.v[0], tri.v[1], tri.v[2], mid] {
            let (a, uv) = project(p, axis);
            let d =
                prismatic_point_residual(a - a_min, uv[0] - cu, uv[1] - cv, hw, hh, depth, holes);
            sum_sq += d * d;
            max_err = max_err.max(d);
            count += 1;
        }
    }
    if count == 0 {
        return (0.0, 0.0);
    }
    let count_f = f64::from(u32::try_from(count).unwrap_or(u32::MAX));
    ((sum_sq / count_f).sqrt(), max_err)
}
