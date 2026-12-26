use super::analyze::{
    MIN_SPAN_MM, Seg2, axis_range, clean_mm, mean_and_cv, slice_mesh, transverse_extents, uv_box,
};
use super::{ScanAxis, ScanBounds, ScanHole, Triangle};

pub(super) fn detect_holes_at_plane(
    triangles: &[Triangle],
    bounds: &ScanBounds,
    axis: ScanAxis,
    plane: f64,
) -> Vec<(f64, f64, f64)> {
    let (lo, hi) = transverse_extents(bounds, axis);
    let width = hi[0] - lo[0];
    let height = hi[1] - lo[1];
    let cu = 0.5 * (lo[0] + hi[0]);
    let cv = 0.5 * (lo[1] + hi[1]);
    let margin = (0.5_f64).min(0.02 * width.min(height));
    let segs = slice_mesh(triangles, axis, plane);
    let inside: Vec<Seg2> = segs
        .into_iter()
        .filter(|s| {
            let ok = |p: [f64; 2]| {
                (p[0] - cu).abs() < 0.5 * width - margin
                    && (p[1] - cv).abs() < 0.5 * height - margin
            };
            ok(s.a) && ok(s.b)
        })
        .collect();
    if inside.len() < 6 {
        return Vec::new();
    }
    let join_tol = (0.25_f64).max(0.015 * width.min(height));
    let mut visited = vec![false; inside.len()];
    let mut holes = Vec::new();
    for start in 0..inside.len() {
        if visited.get(start).copied().unwrap_or(true) {
            continue;
        }
        let mut stack = vec![start];
        if let Some(v) = visited.get_mut(start) {
            *v = true;
        }
        let mut comp: Vec<Seg2> = Vec::new();
        while let Some(idx) = stack.pop() {
            let Some(&seg) = inside.get(idx) else {
                continue;
            };
            comp.push(seg);
            for other_idx in 0..inside.len() {
                if visited.get(other_idx).copied().unwrap_or(true) {
                    continue;
                }
                let Some(&other) = inside.get(other_idx) else {
                    continue;
                };
                let near = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) <= join_tol;
                if near(seg.a, other.a)
                    || near(seg.a, other.b)
                    || near(seg.b, other.a)
                    || near(seg.b, other.b)
                {
                    if let Some(v) = visited.get_mut(other_idx) {
                        *v = true;
                    }
                    stack.push(other_idx);
                }
            }
        }
        if comp.len() < 6 {
            continue;
        }
        let pts: Vec<[f64; 2]> = comp.iter().flat_map(|s| [s.a, s.b]).collect();
        let Some((clo, chi)) = uv_box(&pts) else {
            continue;
        };
        let du = chi[0] - clo[0];
        let dv = chi[1] - clo[1];
        if du < 0.5 || dv < 0.5 {
            continue;
        }
        let aspect = du.max(dv) / du.min(dv);
        if aspect > 1.15 {
            continue;
        }
        let hx = 0.5 * (clo[0] + chi[0]);
        let hy = 0.5 * (clo[1] + chi[1]);
        let radii: Vec<f64> = pts.iter().map(|p| (p[0] - hx).hypot(p[1] - hy)).collect();
        let (mean_r, cv) = mean_and_cv(&radii);
        if cv < 0.08 && mean_r >= 0.25 {
            holes.push((hx - cu, hy - cv, mean_r));
        }
    }
    holes
}

pub(super) fn detect_through_holes(
    triangles: &[Triangle],
    bounds: &ScanBounds,
    axis: ScanAxis,
) -> Vec<ScanHole> {
    let (a_min, a_max) = axis_range(bounds, axis);
    let span = a_max - a_min;
    if span < MIN_SPAN_MM {
        return Vec::new();
    }
    let h25 = detect_holes_at_plane(triangles, bounds, axis, a_min + 0.25 * span);
    let h50 = detect_holes_at_plane(triangles, bounds, axis, a_min + 0.50 * span);
    let h75 = detect_holes_at_plane(triangles, bounds, axis, a_min + 0.75 * span);
    let mut found = Vec::new();
    for &(x, y, r) in &h50 {
        let tol = (0.5_f64).max(0.12 * r);
        let matches = |list: &[(f64, f64, f64)]| {
            list.iter()
                .any(|&(ox, oy, or)| (x - ox).hypot(y - oy) <= tol && (r - or).abs() <= tol)
        };
        if matches(&h25) && matches(&h75) {
            found.push(ScanHole {
                x_mm: clean_mm(x),
                y_mm: clean_mm(y),
                diameter_mm: clean_mm(2.0 * r),
            });
        }
    }
    found.sort_by(|a, b| {
        a.x_mm
            .total_cmp(&b.x_mm)
            .then_with(|| a.y_mm.total_cmp(&b.y_mm))
            .then_with(|| a.diameter_mm.total_cmp(&b.diameter_mm))
    });
    found
}
