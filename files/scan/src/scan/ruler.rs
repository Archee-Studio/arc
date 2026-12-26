use serde::{Deserialize, Serialize};

use super::analyze::{Seg2, axis_range, clean_mm, mean_and_cv, slice_mesh, uv_box};
use super::intent::{
    CounterboreSpec, PatternSpec, detect_counterbores, detect_hole_patterns, fit_circle_kasa,
};
use super::prismatic::detect_through_holes;
use super::{ScanAxis, ScanBounds, ScanHole, Triangle};

const PLANE_COS_TOL: f64 = 0.996;
const PLANE_OFFSET_TOL_MM: f64 = 0.25;
const MAX_REPORTED_PLANES: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SliceCircleFit {
    pub cx: f64,
    pub cy: f64,
    pub diameter_mm: f64,
    pub circularity: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SliceReport {
    pub axis: ScanAxis,
    pub coord_mm: f64,
    pub loop_count: usize,
    pub u_bounds: [f64; 2],
    pub v_bounds: [f64; 2],
    pub outer_circle: Option<SliceCircleFit>,
    pub inner_circle: Option<SliceCircleFit>,
    pub area_mm2: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RayHit {
    pub distance_mm: f64,
    pub point: [f64; 3],
    pub normal: [f64; 3],
    pub triangle_index: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DetectedPlane {
    pub normal: [f64; 3],
    pub offset_mm: f64,
    pub area_mm2: f64,
    pub triangle_count: usize,
    pub dihedral_deg: Vec<(usize, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct HolePairDistance {
    pub hole_a: usize,
    pub hole_b: usize,
    pub distance_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HoleReport {
    pub axis: ScanAxis,
    pub holes: Vec<ScanHole>,
    pub pairwise_distances: Vec<HolePairDistance>,
    pub patterns: Vec<PatternSpec>,
    pub counterbores: Vec<CounterboreSpec>,
}

fn near2(a: [f64; 2], b: [f64; 2], tol: f64) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= tol
}

fn chain_components(segs: &[Seg2], join_tol: f64) -> Vec<Vec<Seg2>> {
    let mut visited = vec![false; segs.len()];
    let mut comps = Vec::new();
    for start in 0..segs.len() {
        if visited.get(start).copied().unwrap_or(true) {
            continue;
        }
        let mut stack = vec![start];
        if let Some(v) = visited.get_mut(start) {
            *v = true;
        }
        let mut comp = Vec::new();
        while let Some(idx) = stack.pop() {
            let Some(&seg) = segs.get(idx) else {
                continue;
            };
            comp.push(seg);
            for other_idx in 0..segs.len() {
                if visited.get(other_idx).copied().unwrap_or(true) {
                    continue;
                }
                let Some(&other) = segs.get(other_idx) else {
                    continue;
                };
                if near2(seg.a, other.a, join_tol)
                    || near2(seg.a, other.b, join_tol)
                    || near2(seg.b, other.a, join_tol)
                    || near2(seg.b, other.b, join_tol)
                {
                    if let Some(v) = visited.get_mut(other_idx) {
                        *v = true;
                    }
                    stack.push(other_idx);
                }
            }
        }
        if comp.len() >= 3 {
            comps.push(comp);
        }
    }
    comps
}

fn order_loop(segs: &[Seg2], join_tol: f64) -> Vec<[f64; 2]> {
    let Some(first) = segs.first() else {
        return Vec::new();
    };
    let mut used = vec![false; segs.len()];
    if let Some(slot) = used.first_mut() {
        *slot = true;
    }
    let mut ring = vec![first.a, first.b];
    for _ in 1..segs.len() {
        let Some(&tip) = ring.last() else {
            break;
        };
        let mut best_idx = None;
        let mut best_next = tip;
        let mut best_d = f64::INFINITY;
        for (i, s) in segs.iter().enumerate() {
            if used.get(i).copied().unwrap_or(true) {
                continue;
            }
            let da = (tip[0] - s.a[0]).hypot(tip[1] - s.a[1]);
            if da < best_d {
                best_d = da;
                best_idx = Some(i);
                best_next = s.b;
            }
            let db = (tip[0] - s.b[0]).hypot(tip[1] - s.b[1]);
            if db < best_d {
                best_d = db;
                best_idx = Some(i);
                best_next = s.a;
            }
        }
        let Some(idx) = best_idx else {
            break;
        };
        if best_d > join_tol * 4.0 {
            break;
        }
        if let Some(slot) = used.get_mut(idx) {
            *slot = true;
        }
        ring.push(best_next);
    }
    ring
}

fn polygon_area(pts: &[[f64; 2]]) -> f64 {
    if pts.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..pts.len() {
        let a = pts.get(i).copied().unwrap_or([0.0, 0.0]);
        let b = pts.get((i + 1) % pts.len()).copied().unwrap_or([0.0, 0.0]);
        sum += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * sum.abs()
}

fn fit_loop_circle(segs: &[Seg2]) -> Option<SliceCircleFit> {
    let pts: Vec<[f64; 2]> = segs.iter().flat_map(|s| [s.a, s.b]).collect();
    let (cx, cy, r) = fit_circle_kasa(&pts)?;
    let radii: Vec<f64> = pts.iter().map(|p| (p[0] - cx).hypot(p[1] - cy)).collect();
    let (_mean, cv) = mean_and_cv(&radii);
    let circularity = clean_mm((1.0 - cv).clamp(0.0, 1.0));
    Some(SliceCircleFit {
        cx: clean_mm(cx),
        cy: clean_mm(cy),
        diameter_mm: clean_mm(2.0 * r),
        circularity,
    })
}

#[must_use]
pub fn probe_slice(mesh: &[Triangle], axis: ScanAxis, coord_mm: f64) -> SliceReport {
    let segs = slice_mesh(mesh, axis, coord_mm);
    if segs.is_empty() {
        return SliceReport {
            axis,
            coord_mm: clean_mm(coord_mm),
            loop_count: 0,
            u_bounds: [0.0, 0.0],
            v_bounds: [0.0, 0.0],
            outer_circle: None,
            inner_circle: None,
            area_mm2: 0.0,
        };
    }
    let all_pts: Vec<[f64; 2]> = segs.iter().flat_map(|s| [s.a, s.b]).collect();
    let (lo, hi) = uv_box(&all_pts).unwrap_or(([0.0, 0.0], [0.0, 0.0]));
    let span = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    let join_tol = (0.25_f64).max(0.01 * span);
    let comps = chain_components(&segs, join_tol);
    let mut loop_stats: Vec<(f64, &Vec<Seg2>)> = comps
        .iter()
        .map(|c| {
            let ordered = order_loop(c, join_tol);
            let mut area = polygon_area(&ordered);
            if area < 1e-4
                && let Some((clo, chi)) = uv_box(&ordered)
            {
                area = (chi[0] - clo[0]) * (chi[1] - clo[1]);
            }
            (area, c)
        })
        .collect();
    loop_stats.sort_by(|a, b| b.0.total_cmp(&a.0));
    let outer_circle = loop_stats.first().and_then(|(_, c)| fit_loop_circle(c));
    let inner_circle = loop_stats.get(1).and_then(|(_, c)| fit_loop_circle(c));
    let area_mm2 = match loop_stats.as_slice() {
        [] => 0.0,
        [(outer, _), rest @ ..] => {
            let holes_area: f64 = rest.iter().map(|(a, _)| *a).sum();
            (*outer - holes_area).max(0.0)
        }
    };
    SliceReport {
        axis,
        coord_mm: clean_mm(coord_mm),
        loop_count: loop_stats.len(),
        u_bounds: [clean_mm(lo[0]), clean_mm(hi[0])],
        v_bounds: [clean_mm(lo[1]), clean_mm(hi[1])],
        outer_circle,
        inner_circle,
        area_mm2: clean_mm(area_mm2),
    }
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn moller_trumbore(origin: [f64; 3], dir: [f64; 3], tri: &Triangle) -> Option<f64> {
    let eps = 1e-9;
    let e1 = sub3(tri.v[1], tri.v[0]);
    let e2 = sub3(tri.v[2], tri.v[0]);
    let h = cross3(dir, e2);
    let a = dot3(e1, h);
    if a.abs() < eps {
        return None;
    }
    let f = 1.0 / a;
    let s = sub3(origin, tri.v[0]);
    let u = f * dot3(s, h);
    if !(-1e-6..=1.0 + 1e-6).contains(&u) {
        return None;
    }
    let q = cross3(s, e1);
    let v = f * dot3(dir, q);
    if v < -1e-6 || u + v > 1.0 + 1e-6 {
        return None;
    }
    let t = f * dot3(e2, q);
    (t >= -1e-6).then_some(t.max(0.0))
}

#[must_use]
pub fn probe_ray(mesh: &[Triangle], origin: [f64; 3], dir: [f64; 3]) -> Vec<RayHit> {
    let len = dot3(dir, dir).sqrt();
    if !len.is_finite() || len < 1e-12 {
        return Vec::new();
    }
    let unit = [dir[0] / len, dir[1] / len, dir[2] / len];
    let mut hits = Vec::new();
    for (idx, tri) in mesh.iter().enumerate() {
        if let Some(t) = moller_trumbore(origin, unit, tri) {
            let point = [
                clean_mm(origin[0] + t * unit[0]),
                clean_mm(origin[1] + t * unit[1]),
                clean_mm(origin[2] + t * unit[2]),
            ];
            hits.push(RayHit {
                distance_mm: clean_mm(t),
                point,
                normal: tri.normal,
                triangle_index: idx,
            });
        }
    }
    hits.sort_by(|a, b| a.distance_mm.total_cmp(&b.distance_mm));
    let mut dedup: Vec<RayHit> = Vec::with_capacity(hits.len());
    for hit in hits {
        let same_spot = dedup
            .last()
            .is_some_and(|prev| (prev.distance_mm - hit.distance_mm).abs() < 1e-4);
        if !same_spot {
            dedup.push(hit);
        }
    }
    dedup
}

struct PlaneAccum {
    n_sum: [f64; 3],
    d_sum: f64,
    area: f64,
    count: usize,
}

impl PlaneAccum {
    fn unit_normal(&self) -> [f64; 3] {
        let len = dot3(self.n_sum, self.n_sum).sqrt();
        if len > 1e-12 {
            [
                self.n_sum[0] / len,
                self.n_sum[1] / len,
                self.n_sum[2] / len,
            ]
        } else {
            [0.0, 0.0, 1.0]
        }
    }

    fn offset(&self) -> f64 {
        if self.area > 1e-12 {
            self.d_sum / self.area
        } else {
            0.0
        }
    }
}

#[must_use]
pub fn probe_planes(mesh: &[Triangle]) -> Vec<DetectedPlane> {
    let mut clusters: Vec<PlaneAccum> = Vec::new();
    for tri in mesh {
        let e1 = sub3(tri.v[1], tri.v[0]);
        let e2 = sub3(tri.v[2], tri.v[0]);
        let c = cross3(e1, e2);
        let c_len = dot3(c, c).sqrt();
        let area = 0.5 * c_len;
        if area < 1e-8 {
            continue;
        }
        let n = if dot3(tri.normal, tri.normal) > 0.5 {
            tri.normal
        } else {
            [c[0] / c_len, c[1] / c_len, c[2] / c_len]
        };
        let mid = [
            (tri.v[0][0] + tri.v[1][0] + tri.v[2][0]) / 3.0,
            (tri.v[0][1] + tri.v[1][1] + tri.v[2][1]) / 3.0,
            (tri.v[0][2] + tri.v[1][2] + tri.v[2][2]) / 3.0,
        ];
        let d = dot3(n, mid);
        let mut matched = None;
        for (idx, cl) in clusters.iter().enumerate() {
            let cn = cl.unit_normal();
            let cd = cl.offset();
            let dot = dot3(n, cn);
            if dot >= PLANE_COS_TOL && (d - cd).abs() <= PLANE_OFFSET_TOL_MM {
                matched = Some((idx, 1.0));
                break;
            }
            if dot <= -PLANE_COS_TOL && (d + cd).abs() <= PLANE_OFFSET_TOL_MM {
                matched = Some((idx, -1.0));
                break;
            }
        }
        if let Some((idx, sign)) = matched {
            if let Some(cl) = clusters.get_mut(idx) {
                cl.n_sum[0] += sign * n[0] * area;
                cl.n_sum[1] += sign * n[1] * area;
                cl.n_sum[2] += sign * n[2] * area;
                cl.d_sum += sign * d * area;
                cl.area += area;
                cl.count += 1;
            }
        } else {
            clusters.push(PlaneAccum {
                n_sum: [n[0] * area, n[1] * area, n[2] * area],
                d_sum: d * area,
                area,
                count: 1,
            });
        }
    }
    clusters.sort_by(|a, b| b.area.total_cmp(&a.area));
    let max_area = clusters.first().map_or(0.0, |c| c.area);
    let min_keep = 0.01 * max_area;
    clusters.retain(|c| c.area >= min_keep);
    clusters.truncate(MAX_REPORTED_PLANES);
    let normals: Vec<[f64; 3]> = clusters.iter().map(PlaneAccum::unit_normal).collect();
    let mut out = Vec::with_capacity(clusters.len());
    for (i, cl) in clusters.iter().enumerate() {
        let ni = normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
        let mut dihedral = Vec::new();
        for (j, nj) in normals.iter().enumerate() {
            if i == j {
                continue;
            }
            let cos_a = dot3(ni, *nj).abs().clamp(0.0, 1.0);
            let deg = clean_mm(cos_a.acos().to_degrees());
            dihedral.push((j, deg));
        }
        out.push(DetectedPlane {
            normal: [clean_mm(ni[0]), clean_mm(ni[1]), clean_mm(ni[2])],
            offset_mm: clean_mm(cl.offset()),
            area_mm2: clean_mm(cl.area),
            triangle_count: cl.count,
            dihedral_deg: dihedral,
        });
    }
    out
}

fn bounds_from_tris(mesh: &[Triangle]) -> Option<ScanBounds> {
    let first = mesh.first()?;
    let mut min = first.v[0];
    let mut max = first.v[0];
    for tri in mesh {
        for p in tri.v {
            min[0] = min[0].min(p[0]);
            min[1] = min[1].min(p[1]);
            min[2] = min[2].min(p[2]);
            max[0] = max[0].max(p[0]);
            max[1] = max[1].max(p[1]);
            max[2] = max[2].max(p[2]);
        }
    }
    Some(ScanBounds { min, max })
}

#[must_use]
pub fn probe_holes(mesh: &[Triangle]) -> HoleReport {
    let Some(bounds) = bounds_from_tris(mesh) else {
        return HoleReport {
            axis: ScanAxis::Z,
            holes: Vec::new(),
            pairwise_distances: Vec::new(),
            patterns: Vec::new(),
            counterbores: Vec::new(),
        };
    };
    let axes = [ScanAxis::X, ScanAxis::Y, ScanAxis::Z];
    let mut best_axis = ScanAxis::Z;
    let mut best_holes: Vec<ScanHole> = Vec::new();
    let mut best_span = f64::INFINITY;
    for ax in axes {
        let found = detect_through_holes(mesh, &bounds, ax);
        let (lo, hi) = axis_range(&bounds, ax);
        let span = hi - lo;
        if found.len() > best_holes.len()
            || (found.len() == best_holes.len() && !found.is_empty() && span < best_span)
        {
            best_axis = ax;
            best_holes = found;
            best_span = span;
        }
    }
    let mut pairwise_distances = Vec::new();
    for i in 0..best_holes.len() {
        for j in (i + 1)..best_holes.len() {
            if let (Some(a), Some(b)) = (best_holes.get(i), best_holes.get(j)) {
                let dist = (a.x_mm - b.x_mm).hypot(a.y_mm - b.y_mm);
                pairwise_distances.push(HolePairDistance {
                    hole_a: i + 1,
                    hole_b: j + 1,
                    distance_mm: clean_mm(dist),
                });
            }
        }
    }
    let patterns = detect_hole_patterns(&best_holes, 0.25);
    let counterbores = detect_counterbores(mesh, &bounds, best_axis, &best_holes);
    HoleReport {
        axis: best_axis,
        holes: best_holes,
        pairwise_distances,
        patterns,
        counterbores,
    }
}
