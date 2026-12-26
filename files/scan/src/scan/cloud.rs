use super::analyze::{
    Analysis, MIN_SPAN_MM, axis_range, bin_index, clean_mm, mean_and_cv, median, percentile,
    project, transverse_extents, uv_box,
};
use super::turned::RawStep;
use super::{ScanAxis, ScanBounds, ScanError, ScanHole, ScanKind, ScanStep};

const CLOUD_EVAL_STATIONS: usize = 12;
const CLOUD_TURN_STATIONS: usize = 48;
const CLOUD_BINS: usize = 24;

fn cloud_bounds_and_centroid(points: &[[f64; 3]]) -> Result<(ScanBounds, [f64; 3]), ScanError> {
    let first = points.first().ok_or(ScanError::EmptyMesh)?;
    let mut min = *first;
    let mut max = *first;
    let mut sum = [0.0_f64; 3];
    for p in points {
        min[0] = min[0].min(p[0]);
        min[1] = min[1].min(p[1]);
        min[2] = min[2].min(p[2]);
        max[0] = max[0].max(p[0]);
        max[1] = max[1].max(p[1]);
        max[2] = max[2].max(p[2]);
        sum[0] += p[0];
        sum[1] += p[1];
        sum[2] += p[2];
    }
    let n = f64::from(u32::try_from(points.len()).unwrap_or(1));
    Ok((
        ScanBounds { min, max },
        [sum[0] / n, sum[1] / n, sum[2] / n],
    ))
}

fn slab_points(points: &[[f64; 3]], axis: ScanAxis, plane: f64, half: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for &p in points {
        let (a, uv) = project(p, axis);
        if (a - plane).abs() <= half {
            out.push(uv);
        }
    }
    out
}

fn evaluate_cloud_turn_axis(
    points: &[[f64; 3]],
    bounds: &ScanBounds,
    axis: ScanAxis,
) -> (bool, f64, f64, f64) {
    let (a_min, a_max) = axis_range(bounds, axis);
    let span = a_max - a_min;
    if span < MIN_SPAN_MM {
        return (false, 0.0, 1.0, span);
    }
    let n_f = f64::from(u32::try_from(CLOUD_EVAL_STATIONS).unwrap_or(12));
    let half = (0.75 * span / n_f).max(0.5);
    let mut valid = 0_usize;
    let mut round = 0_usize;
    let mut cv_sum = 0.0_f64;
    let mut centers = Vec::new();
    let mut max_r = 0.0_f64;
    for k in 0..CLOUD_EVAL_STATIONS {
        let frac = (f64::from(u32::try_from(k).unwrap_or(0)) + 0.5) / n_f;
        let z = a_min + frac * span;
        let pts = slab_points(points, axis, z, half);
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
        let mut bin_max = vec![0.0_f64; CLOUD_BINS];
        for p in &pts {
            let rx = p[0] - center[0];
            let ry = p[1] - center[1];
            let r = rx.hypot(ry);
            let idx = bin_index(ry.atan2(rx), CLOUD_BINS);
            if let Some(slot) = bin_max.get_mut(idx) {
                *slot = slot.max(r);
            }
        }
        let filled: Vec<f64> = bin_max.into_iter().filter(|r| *r > 1e-4).collect();
        if filled.len() < (CLOUD_BINS * 2) / 3 {
            continue;
        }
        let (mean_r, cv) = mean_and_cv(&filled);
        max_r = max_r.max(mean_r);
        centers.push(center);
        valid += 1;
        cv_sum += cv;
        if cv < 0.075 && aspect < 1.15 {
            round += 1;
        }
    }
    if valid == 0 || max_r < 1e-4 {
        return (false, 0.0, 1.0, span);
    }
    let vf = f64::from(u32::try_from(valid).unwrap_or(1));
    let rf = f64::from(u32::try_from(round).unwrap_or(0));
    let round_frac = rf / vf;
    let mean_cv = cv_sum / vf;
    let mut us: Vec<f64> = centers.iter().map(|c| c[0]).collect();
    let mut vs: Vec<f64> = centers.iter().map(|c| c[1]).collect();
    let mu = median(&mut us);
    let mv = median(&mut vs);
    let drift = centers
        .iter()
        .map(|c| (c[0] - mu).hypot(c[1] - mv))
        .fold(0.0_f64, f64::max)
        / max_r;
    let ok = round_frac >= 0.65 && mean_cv < 0.075 && drift < 0.10;
    (ok, round_frac, mean_cv, span)
}

fn build_cloud_turned_steps(
    points: &[[f64; 3]],
    bounds: &ScanBounds,
    axis: ScanAxis,
    center: [f64; 2],
) -> Vec<RawStep> {
    let (a_min, a_max) = axis_range(bounds, axis);
    let span = a_max - a_min;
    let n_f = f64::from(u32::try_from(CLOUD_TURN_STATIONS).unwrap_or(48));
    let half = (0.75 * span / n_f).max(0.5);
    let mut stations: Vec<(f64, f64, Option<f64>)> = Vec::new();
    for k in 0..CLOUD_TURN_STATIONS {
        let frac = (f64::from(u32::try_from(k).unwrap_or(0)) + 0.5) / n_f;
        let z = a_min + frac * span;
        let pts = slab_points(points, axis, z, half);
        if pts.len() < 8 {
            continue;
        }
        let mut bin_max = vec![0.0_f64; CLOUD_BINS];
        for p in &pts {
            let rx = p[0] - center[0];
            let ry = p[1] - center[1];
            let r = rx.hypot(ry);
            let idx = bin_index(ry.atan2(rx), CLOUD_BINS);
            if let Some(slot) = bin_max.get_mut(idx) {
                *slot = slot.max(r);
            }
        }
        let mut outer_vals: Vec<f64> = bin_max.into_iter().filter(|r| *r > 1e-4).collect();
        if outer_vals.len() < CLOUD_BINS / 2 {
            continue;
        }
        let r_out = percentile(&mut outer_vals, 0.75);
        let cutoff = r_out - (0.5_f64).max(0.10 * r_out);
        let mut bin_min = vec![f64::INFINITY; CLOUD_BINS];
        for p in &pts {
            let rx = p[0] - center[0];
            let ry = p[1] - center[1];
            let r = rx.hypot(ry);
            if r > 0.25 && r < cutoff {
                let idx = bin_index(ry.atan2(rx), CLOUD_BINS);
                if let Some(slot) = bin_min.get_mut(idx) {
                    *slot = slot.min(r);
                }
            }
        }
        let mut inner_vals: Vec<f64> = bin_min.into_iter().filter(|r| r.is_finite()).collect();
        let r_in = if inner_vals.len() >= (CLOUD_BINS * 7) / 12 {
            let (_, cv) = mean_and_cv(&inner_vals);
            (cv < 0.10).then(|| percentile(&mut inner_vals, 0.5))
        } else {
            None
        };
        stations.push((z, r_out, r_in));
    }
    if stations.is_empty() {
        let (lo, hi) = transverse_extents(bounds, axis);
        let r = 0.25 * ((hi[0] - lo[0]) + (hi[1] - lo[1]));
        return vec![RawStep {
            z_start: a_min,
            z_end: a_max,
            r_out: r,
            r_in: None,
        }];
    }
    let mut groups: Vec<Vec<(f64, f64, Option<f64>)>> = Vec::new();
    for st in stations {
        let joins = groups.last().and_then(|g| g.first()).is_some_and(|first| {
            let tol = (0.45_f64).max(0.04 * first.1.max(st.1));
            let same_out = (first.1 - st.1).abs() <= tol;
            let same_in = match (first.2, st.2) {
                (None, None) => true,
                (Some(a), Some(b)) => (a - b).abs() <= tol,
                _ => false,
            };
            same_out && same_in
        });
        if joins {
            if let Some(last) = groups.last_mut() {
                last.push(st);
            }
        } else {
            groups.push(vec![st]);
        }
    }
    let mut steps = Vec::with_capacity(groups.len());
    for (idx, g) in groups.iter().enumerate() {
        let mut r_outs: Vec<f64> = g.iter().map(|s| s.1).collect();
        let r_out = median(&mut r_outs);
        let mut r_ins: Vec<f64> = g.iter().filter_map(|s| s.2).collect();
        let r_in = (!r_ins.is_empty()).then(|| median(&mut r_ins));
        let z_start = if idx == 0 {
            a_min
        } else {
            let pz = groups
                .get(idx - 1)
                .and_then(|p| p.last())
                .map_or(a_min, |s| s.0);
            let cz = g.first().map_or(a_min, |s| s.0);
            0.5 * (pz + cz)
        };
        let z_end = if idx + 1 == groups.len() {
            a_max
        } else {
            let cz = g.last().map_or(a_max, |s| s.0);
            let nz = groups
                .get(idx + 1)
                .and_then(|n| n.first())
                .map_or(a_max, |s| s.0);
            0.5 * (cz + nz)
        };
        if z_end - z_start >= 0.3 {
            steps.push(RawStep {
                z_start,
                z_end,
                r_out,
                r_in,
            });
        }
    }
    if let Some(first) = steps.first_mut() {
        first.z_start = a_min;
    }
    if let Some(last) = steps.last_mut() {
        last.z_end = a_max;
    }
    steps
}

fn detect_cloud_holes(points: &[[f64; 3]], bounds: &ScanBounds, axis: ScanAxis) -> Vec<ScanHole> {
    let (a_min, a_max) = axis_range(bounds, axis);
    let span = a_max - a_min;
    if span < MIN_SPAN_MM {
        return Vec::new();
    }
    let (lo, hi) = transverse_extents(bounds, axis);
    let w = hi[0] - lo[0];
    let h = hi[1] - lo[1];
    let cu = 0.5 * (lo[0] + hi[0]);
    let cv = 0.5 * (lo[1] + hi[1]);
    let margin = (0.75_f64).min(0.03 * w.min(h));
    let mut interior = Vec::new();
    for &p in points {
        let (a, uv) = project(p, axis);
        if a > a_min + 0.1 * span
            && a < a_max - 0.1 * span
            && (uv[0] - cu).abs() < 0.5 * w - margin
            && (uv[1] - cv).abs() < 0.5 * h - margin
        {
            interior.push(uv);
        }
    }
    if interior.len() < 12 {
        return Vec::new();
    }
    let cluster_tol = (1.5_f64).max(0.04 * w.min(h));
    let mut visited = vec![false; interior.len()];
    let mut holes = Vec::new();
    for start in 0..interior.len() {
        if visited.get(start).copied().unwrap_or(true) {
            continue;
        }
        let mut stack = vec![start];
        if let Some(v) = visited.get_mut(start) {
            *v = true;
        }
        let mut comp = Vec::new();
        while let Some(idx) = stack.pop() {
            let Some(&p) = interior.get(idx) else {
                continue;
            };
            comp.push(p);
            for (j, &q) in interior.iter().enumerate() {
                if !visited.get(j).copied().unwrap_or(true)
                    && (p[0] - q[0]).hypot(p[1] - q[1]) <= cluster_tol
                {
                    if let Some(v) = visited.get_mut(j) {
                        *v = true;
                    }
                    stack.push(j);
                }
            }
        }
        if comp.len() < 10 {
            continue;
        }
        let Some((clo, chi)) = uv_box(&comp) else {
            continue;
        };
        let du = chi[0] - clo[0];
        let dv = chi[1] - clo[1];
        if du < 0.5 || dv < 0.5 || du.max(dv) / du.min(dv) > 1.2 {
            continue;
        }
        let hx = 0.5 * (clo[0] + chi[0]);
        let hy = 0.5 * (clo[1] + chi[1]);
        let radii: Vec<f64> = comp.iter().map(|p| (p[0] - hx).hypot(p[1] - hy)).collect();
        let (mean_r, cv_r) = mean_and_cv(&radii);
        if cv_r < 0.12 && mean_r >= 0.25 {
            holes.push(ScanHole {
                x_mm: clean_mm(hx - cu),
                y_mm: clean_mm(hy - cv),
                diameter_mm: clean_mm(2.0 * mean_r),
            });
        }
    }
    holes.sort_by(|a, b| {
        a.x_mm
            .total_cmp(&b.x_mm)
            .then_with(|| a.y_mm.total_cmp(&b.y_mm))
    });
    holes
}

fn cloud_turned_residuals(
    points: &[[f64; 3]],
    axis: ScanAxis,
    center: [f64; 2],
    steps: &[RawStep],
) -> (f64, f64) {
    let mut sum_sq = 0.0_f64;
    let mut max_e = 0.0_f64;
    for &p in points {
        let (a, uv) = project(p, axis);
        let r = (uv[0] - center[0]).hypot(uv[1] - center[1]);
        let mut best = f64::INFINITY;
        for step in steps {
            let dz = if a < step.z_start {
                step.z_start - a
            } else if a > step.z_end {
                a - step.z_end
            } else {
                0.0
            };
            best = best.min((r - step.r_out).hypot(dz));
            if let Some(ri) = step.r_in {
                best = best.min((r - ri).hypot(dz));
            }
        }
        sum_sq += best * best;
        max_e = max_e.max(best);
    }
    let n = f64::from(u32::try_from(points.len()).unwrap_or(1));
    ((sum_sq / n).sqrt(), max_e)
}

fn cloud_prismatic_residuals(
    points: &[[f64; 3]],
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
    let mut max_e = 0.0_f64;
    for &p in points {
        let (a, uv) = project(p, axis);
        let ar = a - a_min;
        let ur = uv[0] - cu;
        let vr = uv[1] - cv;
        let mut best = (ur.abs() - hw)
            .abs()
            .min((vr.abs() - hh).abs())
            .min(ar.abs())
            .min((ar - depth).abs());
        for h in holes {
            let d_h = ((ur - h.x_mm).hypot(vr - h.y_mm) - 0.5 * h.diameter_mm).abs();
            best = best.min(d_h);
        }
        sum_sq += best * best;
        max_e = max_e.max(best);
    }
    let n = f64::from(u32::try_from(points.len()).unwrap_or(1));
    ((sum_sq / n).sqrt(), max_e)
}

pub(super) fn analyze_points(points: &[[f64; 3]]) -> Result<Analysis, ScanError> {
    let (bounds, centroid) = cloud_bounds_and_centroid(points)?;
    let axes = [ScanAxis::X, ScanAxis::Y, ScanAxis::Z];
    let mut best_turned: Option<(ScanAxis, f64, f64, f64)> = None;
    for ax in axes {
        let (ok, rf, cv, span) = evaluate_cloud_turn_axis(points, &bounds, ax);
        if ok {
            let better = best_turned.is_none_or(|(_, brf, bcv, bsp)| {
                rf.total_cmp(&brf)
                    .then_with(|| bcv.total_cmp(&cv))
                    .then_with(|| span.total_cmp(&bsp))
                    .is_gt()
            });
            if better {
                best_turned = Some((ax, rf, cv, span));
            }
        }
    }
    if let Some((axis, ..)) = best_turned {
        let (lo, hi) = transverse_extents(&bounds, axis);
        let center = [0.5 * (lo[0] + hi[0]), 0.5 * (lo[1] + hi[1])];
        let raw_steps = build_cloud_turned_steps(points, &bounds, axis, center);
        let (rms, max_e) = cloud_turned_residuals(points, axis, center, &raw_steps);
        let steps = raw_steps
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
            rms_error_mm: clean_mm(rms),
            max_error_mm: clean_mm(max_e),
        });
    }
    let mut best_prism: Option<(ScanAxis, Vec<ScanHole>, f64)> = None;
    for ax in axes {
        let holes = detect_cloud_holes(points, &bounds, ax);
        let (a_min, a_max) = axis_range(&bounds, ax);
        let span = a_max - a_min;
        let better = best_prism.as_ref().is_none_or(|(_, bh, bsp)| {
            holes.len() > bh.len() || (holes.len() == bh.len() && span > *bsp)
        });
        if better {
            best_prism = Some((ax, holes, span));
        }
    }
    let (axis, holes, _) = best_prism.unwrap_or((ScanAxis::Z, Vec::new(), 0.0));
    let (a_min, a_max) = axis_range(&bounds, axis);
    let (lo, hi) = transverse_extents(&bounds, axis);
    let (rms, max_e) = cloud_prismatic_residuals(points, &bounds, axis, &holes);
    Ok(Analysis {
        bounds,
        centroid,
        axis,
        kind: ScanKind::Prismatic,
        steps: Vec::new(),
        raw_steps: Vec::new(),
        width_mm: Some(clean_mm(hi[0] - lo[0])),
        height_mm: Some(clean_mm(hi[1] - lo[1])),
        depth_mm: Some(clean_mm(a_max - a_min)),
        holes,
        rms_error_mm: clean_mm(rms),
        max_error_mm: clean_mm(max_e),
    })
}
