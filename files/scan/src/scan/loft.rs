use std::collections::VecDeque;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use super::align::jacobi_eigen_3x3;
use super::analyze::{Seg2, clean_mm, slice_mesh, uv_box};
use super::contour2d::simplify_loop;
use super::emit::fmt_mm;
use super::{ScanAxis, Triangle};

const MIN_STATIONS: usize = 4;
const MAX_STATIONS: usize = 32;
const END_INSET_FRAC: f64 = 0.03;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScanMesh {
    pub triangles: Vec<Triangle>,
}

impl ScanMesh {
    #[must_use]
    pub fn new(triangles: Vec<Triangle>) -> Self {
        Self { triangles }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.triangles.len()
    }
}

impl From<Vec<Triangle>> for ScanMesh {
    fn from(triangles: Vec<Triangle>) -> Self {
        Self { triangles }
    }
}

impl From<&[Triangle]> for ScanMesh {
    fn from(triangles: &[Triangle]) -> Self {
        Self {
            triangles: triangles.to_vec(),
        }
    }
}

impl AsRef<[Triangle]> for ScanMesh {
    fn as_ref(&self) -> &[Triangle] {
        &self.triangles
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoftStation {
    pub axis_pos_mm: f64,
    pub area_mm2: f64,
    pub perimeter_mm: f64,
    pub centroid_2d: [f64; 2],
    pub polygon: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoftLiftReport {
    pub axis: u8,
    pub stations: Vec<LoftStation>,
    pub rms_error_mm: f64,
    pub max_error_mm: f64,
    pub arcl: String,
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn is_finite_v3(p: [f64; 3]) -> bool {
    p[0].is_finite() && p[1].is_finite() && p[2].is_finite()
}

fn axis_from_u8(axis: u8) -> ScanAxis {
    match axis {
        0 => ScanAxis::X,
        1 => ScanAxis::Y,
        _ => ScanAxis::Z,
    }
}

fn mesh_bounds(tris: &[Triangle]) -> Option<([f64; 3], [f64; 3])> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut any = false;
    for tri in tris {
        for p in tri.v {
            if !is_finite_v3(p) {
                continue;
            }
            any = true;
            for k in 0..3 {
                if let (Some(mn), Some(mx), Some(&val)) = (lo.get_mut(k), hi.get_mut(k), p.get(k)) {
                    *mn = mn.min(val);
                    *mx = mx.max(val);
                }
            }
        }
    }
    any.then_some((lo, hi))
}

fn pick_longest_axis(tris: &[Triangle], lo: [f64; 3], hi: [f64; 3]) -> u8 {
    let ext = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let mut bound_axis = 0_u8;
    if ext[1] > ext[0] {
        bound_axis = 1;
    }
    let best_ext = ext.get(usize::from(bound_axis)).copied().unwrap_or(0.0);
    if ext[2] > best_ext {
        bound_axis = 2;
    }
    let mut sum = [0.0_f64; 3];
    let mut w_sum = 0.0_f64;
    for tri in tris {
        if !(is_finite_v3(tri.v[0]) && is_finite_v3(tri.v[1]) && is_finite_v3(tri.v[2])) {
            continue;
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
        let c = cross3(e1, e2);
        let area = 0.5 * dot3(c, c).sqrt();
        let w = if area > 1e-12 { area } else { 1.0 };
        let mid = [
            (tri.v[0][0] + tri.v[1][0] + tri.v[2][0]) / 3.0,
            (tri.v[0][1] + tri.v[1][1] + tri.v[2][1]) / 3.0,
            (tri.v[0][2] + tri.v[1][2] + tri.v[2][2]) / 3.0,
        ];
        sum[0] += mid[0] * w;
        sum[1] += mid[1] * w;
        sum[2] += mid[2] * w;
        w_sum += w;
    }
    if w_sum <= 1e-12 {
        return bound_axis;
    }
    let mu = [sum[0] / w_sum, sum[1] / w_sum, sum[2] / w_sum];
    let mut cov = [[0.0_f64; 3]; 3];
    for tri in tris {
        if !(is_finite_v3(tri.v[0]) && is_finite_v3(tri.v[1]) && is_finite_v3(tri.v[2])) {
            continue;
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
        let c = cross3(e1, e2);
        let area = 0.5 * dot3(c, c).sqrt();
        let w = if area > 1e-12 { area } else { 1.0 };
        let d = [
            (tri.v[0][0] + tri.v[1][0] + tri.v[2][0]) / 3.0 - mu[0],
            (tri.v[0][1] + tri.v[1][1] + tri.v[2][1]) / 3.0 - mu[1],
            (tri.v[0][2] + tri.v[1][2] + tri.v[2][2]) / 3.0 - mu[2],
        ];
        for r in 0..3 {
            let dr = d.get(r).copied().unwrap_or(0.0);
            for c_idx in 0..3 {
                let dc = d.get(c_idx).copied().unwrap_or(0.0);
                if let Some(cell) = cov.get_mut(r).and_then(|row| row.get_mut(c_idx)) {
                    *cell += w * dr * dc;
                }
            }
        }
    }
    let (vals, cols) = jacobi_eigen_3x3(cov);
    let mut best_k = 0_usize;
    if vals[1] > vals[0] {
        best_k = 1;
    }
    if vals[2] > vals.get(best_k).copied().unwrap_or(f64::NEG_INFINITY) {
        best_k = 2;
    }
    let v = cols.get(best_k).copied().unwrap_or([0.0, 0.0, 1.0]);
    let ax_vals = [v[0].abs(), v[1].abs(), v[2].abs()];
    let mut pca_axis = 0_u8;
    if ax_vals[1] > ax_vals[0] {
        pca_axis = 1;
    }
    if ax_vals[2] > ax_vals.get(usize::from(pca_axis)).copied().unwrap_or(0.0) {
        pca_axis = 2;
    }
    let pca_ext = ext.get(usize::from(pca_axis)).copied().unwrap_or(0.0);
    let max_ext = ext.get(usize::from(bound_axis)).copied().unwrap_or(0.0);
    if max_ext > 1e-9 && pca_ext >= 0.7 * max_ext {
        pca_axis
    } else {
        bound_axis
    }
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

fn chain_outer_contour(segs: &[Seg2]) -> Vec<[f64; 2]> {
    if segs.is_empty() {
        return Vec::new();
    }
    let all_pts: Vec<[f64; 2]> = segs.iter().flat_map(|s| [s.a, s.b]).collect();
    let span = uv_box(&all_pts).map_or(1.0, |(lo, hi)| (hi[0] - lo[0]).max(hi[1] - lo[1]).max(1.0));
    let tol = (1e-2_f64).max(2e-3 * span);
    let mut used = vec![false; segs.len()];
    let mut loops: Vec<(f64, Vec<[f64; 2]>)> = Vec::new();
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
            if dist2(next_pt, tail) > 1e-8 {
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
            if dist2(prev_pt, head) > 1e-8 {
                ring.push_front(prev_pt);
            }
        }
        if ring.len() >= 4
            && ring
                .front()
                .zip(ring.back())
                .is_some_and(|(&a, &b)| dist2(a, b) <= tol)
        {
            let _dup = ring.pop_back();
        }
        let pts: Vec<[f64; 2]> = ring.into_iter().collect();
        if pts.len() >= 3 {
            let area = signed_area(&pts).abs();
            loops.push((area, pts));
        }
    }
    if let Some((_, best)) = loops.into_iter().max_by(|a, b| a.0.total_cmp(&b.0)) {
        return best;
    }
    let mut cx = 0.0_f64;
    let mut cy = 0.0_f64;
    for p in &all_pts {
        cx += p[0];
        cy += p[1];
    }
    let inv = 1.0 / f64::from(u32::try_from(all_pts.len()).unwrap_or(1));
    cx *= inv;
    cy *= inv;
    let mut sorted = all_pts;
    sorted.sort_by(|a, b| {
        let aa = (a[1] - cy).atan2(a[0] - cx);
        let ab = (b[1] - cy).atan2(b[0] - cx);
        aa.total_cmp(&ab)
    });
    let mut dedup = Vec::with_capacity(sorted.len());
    for p in sorted {
        if dedup
            .last()
            .is_none_or(|&prev| dist2(prev, p) > 1e-5 * span)
        {
            dedup.push(p);
        }
    }
    dedup
}

fn signed_area(pts: &[[f64; 2]]) -> f64 {
    if pts.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0_f64;
    for idx in 0..pts.len() {
        let next = (idx + 1) % pts.len();
        let (Some(&a), Some(&b)) = (pts.get(idx), pts.get(next)) else {
            continue;
        };
        sum += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * sum
}

fn polygon_perimeter(pts: &[[f64; 2]]) -> f64 {
    if pts.len() < 2 {
        return 0.0;
    }
    let mut perim = 0.0_f64;
    for idx in 0..pts.len() {
        let next = (idx + 1) % pts.len();
        let (Some(&a), Some(&b)) = (pts.get(idx), pts.get(next)) else {
            continue;
        };
        perim += dist2(a, b);
    }
    perim
}

fn polygon_centroid(pts: &[[f64; 2]]) -> [f64; 2] {
    let area = signed_area(pts);
    if area.abs() > 1e-9 && pts.len() >= 3 {
        let mut cx = 0.0_f64;
        let mut cy = 0.0_f64;
        for idx in 0..pts.len() {
            let next = (idx + 1) % pts.len();
            let (Some(&a), Some(&b)) = (pts.get(idx), pts.get(next)) else {
                continue;
            };
            let cross = a[0] * b[1] - b[0] * a[1];
            cx += (a[0] + b[0]) * cross;
            cy += (a[1] + b[1]) * cross;
        }
        let scale = 1.0 / (6.0 * area);
        return [cx * scale, cy * scale];
    }
    if pts.is_empty() {
        return [0.0, 0.0];
    }
    let mut sx = 0.0_f64;
    let mut sy = 0.0_f64;
    for p in pts {
        sx += p[0];
        sy += p[1];
    }
    let inv = 1.0 / f64::from(u32::try_from(pts.len()).unwrap_or(1));
    [sx * inv, sy * inv]
}

fn align_ring_start(pts: &mut [[f64; 2]], centroid: [f64; 2]) {
    if pts.len() < 3 {
        return;
    }
    let mut best_idx = 0_usize;
    let mut best_ang = f64::INFINITY;
    for (idx, p) in pts.iter().enumerate() {
        let ang = (p[1] - centroid[1])
            .atan2(p[0] - centroid[0])
            .rem_euclid(std::f64::consts::TAU);
        if ang < best_ang {
            best_ang = ang;
            best_idx = idx;
        }
    }
    pts.rotate_left(best_idx);
}

fn point_to_segment_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len_sq = dx * dx + dy * dy;
    if len_sq <= 1e-18 {
        return dist2(p, a);
    }
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len_sq).clamp(0.0, 1.0);
    dist2(p, [a[0] + t * dx, a[1] + t * dy])
}

fn point_to_polygon_dist(p: [f64; 2], poly: &[[f64; 2]]) -> f64 {
    if poly.is_empty() {
        return 0.0;
    }
    let mut best = f64::INFINITY;
    for idx in 0..poly.len() {
        let next = (idx + 1) % poly.len();
        let (Some(&a), Some(&b)) = (poly.get(idx), poly.get(next)) else {
            continue;
        };
        let d = point_to_segment_dist(p, a, b);
        if d < best {
            best = d;
        }
    }
    if best.is_finite() { best } else { 0.0 }
}

fn emit_outline(out: &mut String, field: &str, polygon: &[[f64; 2]]) {
    let _w = writeln!(out, "    {field} = [");
    for (idx, p) in polygon.iter().enumerate() {
        let comma = if idx + 1 < polygon.len() { "," } else { "" };
        let _w = writeln!(out, "      [{}, {}]{comma}", fmt_mm(p[0]), fmt_mm(p[1]));
    }
    let _w = writeln!(out, "    ]");
}

fn emit_loft_arcl(stations: &[LoftStation]) -> String {
    let mut out = String::new();
    let _w = writeln!(out, "arc {}\n", arc_syntax::VERSION);
    let _w = writeln!(out, "part freeform_loft {{");
    if stations.is_empty() {
        let _w = writeln!(out, "}}");
        return out;
    }
    let first_pos = stations.first().map_or(0.0, |s| s.axis_pos_mm);
    let last_pos = stations.last().map_or(0.0, |s| s.axis_pos_mm);
    let total_span = (last_pos - first_pos).abs().max(0.1);
    let _w = writeln!(out, "  in total_len = {}", fmt_mm(total_span));
    let _w = writeln!(out, "  in station_count = {}", stations.len());
    if stations.len() == 1 {
        if let Some(only) = stations.first() {
            let _w = writeln!(out);
            let _w = writeln!(out, "  body = extrude {{");
            let _w = writeln!(out, "    length = total_len");
            emit_outline(&mut out, "outline", &only.polygon);
            let _w = writeln!(out, "  }}");
        }
        let _w = writeln!(out, "}}");
        return out;
    }
    let seg_count = stations.len() - 1;
    for idx in 0..seg_count {
        let (Some(a), Some(b)) = (stations.get(idx), stations.get(idx + 1)) else {
            continue;
        };
        let n = idx + 1;
        let dz = (b.axis_pos_mm - a.axis_pos_mm).abs().max(0.01);
        let _w = writeln!(out, "  in seg{n}_len = {}", fmt_mm(dz));
    }
    let _w = writeln!(out);
    let mut names = Vec::with_capacity(seg_count);
    for idx in 0..seg_count {
        let (Some(a), Some(b)) = (stations.get(idx), stations.get(idx + 1)) else {
            continue;
        };
        let n = idx + 1;
        let name = format!("seg{n}");
        let _w = writeln!(out, "  {name} = loft {{");
        let _w = writeln!(out, "    length = seg{n}_len");
        emit_outline(&mut out, "outline", &a.polygon);
        emit_outline(&mut out, "outline_end", &b.polygon);
        let _w = writeln!(out, "  }}");
        names.push(name);
    }
    if !names.is_empty() {
        let _w = writeln!(out, "  join {}", names.join(", "));
    }
    let _w = writeln!(out, "}}");
    out
}

#[must_use]
pub fn lift_freeform_loft(
    mesh: &ScanMesh,
    station_count: usize,
    simplify_tol_mm: f64,
) -> LoftLiftReport {
    let Some((lo, hi)) = mesh_bounds(&mesh.triangles) else {
        return LoftLiftReport {
            axis: 2,
            stations: Vec::new(),
            rms_error_mm: 0.0,
            max_error_mm: 0.0,
            arcl: emit_loft_arcl(&[]),
        };
    };
    let axis = pick_longest_axis(&mesh.triangles, lo, hi);
    let scan_axis = axis_from_u8(axis);
    let lo_a = lo.get(usize::from(axis)).copied().unwrap_or(0.0);
    let hi_a = hi.get(usize::from(axis)).copied().unwrap_or(0.0);
    let span = hi_a - lo_a;
    if !span.is_finite() || span <= 1e-6 {
        return LoftLiftReport {
            axis,
            stations: Vec::new(),
            rms_error_mm: 0.0,
            max_error_mm: 0.0,
            arcl: emit_loft_arcl(&[]),
        };
    }
    let count = station_count.clamp(MIN_STATIONS, MAX_STATIONS);
    let tol = if simplify_tol_mm.is_finite() && simplify_tol_mm > 0.0 {
        simplify_tol_mm
    } else {
        0.0
    };
    let start = lo_a + END_INSET_FRAC * span;
    let end = hi_a - END_INSET_FRAC * span;
    let denom = f64::from(u32::try_from(count.saturating_sub(1)).unwrap_or(1));
    let mut stations = Vec::with_capacity(count);
    let mut sq_err_sum = 0.0_f64;
    let mut err_count = 0_usize;
    let mut max_err = 0.0_f64;
    for idx in 0..count {
        let frac = f64::from(u32::try_from(idx).unwrap_or(0)) / denom;
        let axis_pos = start + frac * (end - start);
        let segs = slice_mesh(&mesh.triangles, scan_axis, axis_pos);
        let raw_loop = chain_outer_contour(&segs);
        if raw_loop.len() < 3 {
            continue;
        }
        let mut simplified = simplify_loop(&raw_loop, tol);
        if simplified.len() < 3 {
            simplified.clone_from(&raw_loop);
        }
        if signed_area(&simplified) < 0.0 {
            simplified.reverse();
        }
        let mut polygon: Vec<[f64; 2]> = simplified
            .into_iter()
            .map(|p| [clean_mm(p[0]), clean_mm(p[1])])
            .collect();
        let centroid = polygon_centroid(&polygon);
        align_ring_start(&mut polygon, centroid);
        let area_mm2 = signed_area(&polygon).abs();
        let perimeter_mm = polygon_perimeter(&polygon);
        for &pt in &raw_loop {
            let d = point_to_polygon_dist(pt, &polygon);
            sq_err_sum += d * d;
            err_count += 1;
            if d > max_err {
                max_err = d;
            }
        }
        stations.push(LoftStation {
            axis_pos_mm: clean_mm(axis_pos),
            area_mm2: clean_mm(area_mm2),
            perimeter_mm: clean_mm(perimeter_mm),
            centroid_2d: [clean_mm(centroid[0]), clean_mm(centroid[1])],
            polygon,
        });
    }
    let rms_error_mm = if err_count > 0 {
        (sq_err_sum / f64::from(u32::try_from(err_count).unwrap_or(1))).sqrt()
    } else {
        0.0
    };
    let arcl = emit_loft_arcl(&stations);
    LoftLiftReport {
        axis,
        stations,
        rms_error_mm: clean_mm(rms_error_mm),
        max_error_mm: clean_mm(max_err),
        arcl,
    }
}
