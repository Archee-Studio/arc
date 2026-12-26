use std::collections::{HashMap, VecDeque};

use serde::{Deserialize, Serialize};

use super::Triangle;
use super::analyze::clean_mm;
use super::fillet_math::{
    add3, arc_span_deg, basis_from_axis, canonical_axis, cross3, dot3, fit_circle_kasa_lm,
    fit_line_2d, norm3, normalize3, scale3, smallest_eigenvector_3x3, sub3,
};

const QUANTIZE_SCALE: f64 = 1000.0;
const PLANE_DOT_MIN: f64 = 0.999;
const PLANE_DIST_MAX_MM: f64 = 0.1;
const MIN_TRI_AREA: f64 = 1e-8;
const MAX_CIRCLE_RADIUS_MM: f64 = 500.0;
const MIN_CIRCLE_RADIUS_MM: f64 = 0.1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DetectedFillet {
    pub radius_mm: f64,
    pub center: [f64; 3],
    pub axis: [f64; 3],
    pub arc_deg: f64,
    pub residual_mm: f64,
    pub is_chamfer: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct TriInfo {
    pub(super) verts: [[f64; 3]; 3],
    pub(super) normal: [f64; 3],
    pub(super) area: f64,
    pub(super) centroid: [f64; 3],
}

#[derive(Clone, Debug)]
struct PlanarPatch {
    normal: [f64; 3],
    origin: [f64; 3],
    area: f64,
    tris: Vec<usize>,
    is_major: bool,
}

fn round_key(v: f64) -> i64 {
    let s = (v * QUANTIZE_SCALE).round().clamp(-1e12, 1e12);
    format!("{s:.0}").parse::<i64>().unwrap_or(0)
}

fn vert_key(p: [f64; 3]) -> [i64; 3] {
    [round_key(p[0]), round_key(p[1]), round_key(p[2])]
}

pub(super) fn extract_tris(triangles: &[Triangle]) -> Vec<TriInfo> {
    let mut out = Vec::with_capacity(triangles.len());
    for tri in triangles {
        let [v0, v1, v2] = tri.v;
        let cr = cross3(sub3(v1, v0), sub3(v2, v0));
        let area = 0.5 * norm3(cr);
        if area < MIN_TRI_AREA {
            continue;
        }
        let Some(normal) = normalize3(cr).or_else(|| normalize3(tri.normal)) else {
            continue;
        };
        let centroid = [
            (v0[0] + v1[0] + v2[0]) / 3.0,
            (v0[1] + v1[1] + v2[1]) / 3.0,
            (v0[2] + v1[2] + v2[2]) / 3.0,
        ];
        out.push(TriInfo {
            verts: tri.v,
            normal,
            area,
            centroid,
        });
    }
    out
}

fn build_adjacency(tris: &[TriInfo]) -> Vec<Vec<usize>> {
    let mut edge_map: HashMap<([i64; 3], [i64; 3]), Vec<usize>> = HashMap::new();
    for (idx, tri) in tris.iter().enumerate() {
        let [v0, v1, v2] = tri.verts;
        let keys = [vert_key(v0), vert_key(v1), vert_key(v2)];
        for (a, b) in [(keys[0], keys[1]), (keys[1], keys[2]), (keys[2], keys[0])] {
            if a == b {
                continue;
            }
            let edge = if a < b { (a, b) } else { (b, a) };
            edge_map.entry(edge).or_default().push(idx);
        }
    }
    let mut adj = vec![Vec::new(); tris.len()];
    for list in edge_map.values() {
        for &a in list {
            for &b in list {
                if a != b
                    && let Some(neighbors) = adj.get_mut(a)
                    && !neighbors.contains(&b)
                {
                    neighbors.push(b);
                }
            }
        }
    }
    adj
}

fn cluster_planes(tris: &[TriInfo]) -> (Vec<PlanarPatch>, Vec<usize>) {
    let mut patches: Vec<PlanarPatch> = Vec::new();
    let mut tri_patch = vec![0_usize; tris.len()];
    for (idx, tri) in tris.iter().enumerate() {
        let matched = patches.iter().position(|patch| {
            dot3(patch.normal, tri.normal).abs() >= PLANE_DOT_MIN
                && dot3(patch.normal, sub3(tri.centroid, patch.origin)).abs() <= PLANE_DIST_MAX_MM
        });
        if let Some(p_idx) = matched {
            if let Some(patch) = patches.get_mut(p_idx) {
                let new_area = patch.area + tri.area;
                let w_old = patch.area / new_area;
                let w_new = tri.area / new_area;
                let signed_n = if dot3(patch.normal, tri.normal) < 0.0 {
                    scale3(tri.normal, -1.0)
                } else {
                    tri.normal
                };
                if let Some(avg_n) =
                    normalize3(add3(scale3(patch.normal, w_old), scale3(signed_n, w_new)))
                {
                    patch.normal = avg_n;
                }
                patch.origin = add3(scale3(patch.origin, w_old), scale3(tri.centroid, w_new));
                patch.area = new_area;
                patch.tris.push(idx);
            }
            if let Some(slot) = tri_patch.get_mut(idx) {
                *slot = p_idx;
            }
        } else {
            let p_idx = patches.len();
            patches.push(PlanarPatch {
                normal: tri.normal,
                origin: tri.centroid,
                area: tri.area,
                tris: vec![idx],
                is_major: false,
            });
            if let Some(slot) = tri_patch.get_mut(idx) {
                *slot = p_idx;
            }
        }
    }
    let max_area = patches.iter().map(|p| p.area).fold(0.0_f64, f64::max);
    let total_area: f64 = patches.iter().map(|p| p.area).sum();
    let major_thresh = (0.18 * max_area).max(0.06 * total_area);
    for patch in &mut patches {
        patch.is_major = patch.area >= major_thresh && patch.tris.len() >= 2;
    }
    (patches, tri_patch)
}

fn estimate_axis_from_normals(tris: &[TriInfo], comp: &[usize]) -> Option<[f64; 3]> {
    let mut cov = [[0.0_f64; 3]; 3];
    for &idx in comp {
        let Some(tri) = tris.get(idx) else {
            continue;
        };
        let n = tri.normal;
        for r in 0..3 {
            for c in 0..3 {
                if let (Some(slot), Some(&nr), Some(&nc)) = (
                    cov.get_mut(r).and_then(|row| row.get_mut(c)),
                    n.get(r),
                    n.get(c),
                ) {
                    *slot += tri.area * nr * nc;
                }
            }
        }
    }
    smallest_eigenvector_3x3(cov).map(canonical_axis)
}

fn unique_component_points(tris: &[TriInfo], comp: &[usize]) -> Vec<[f64; 3]> {
    let mut seen: HashMap<[i64; 3], [f64; 3]> = HashMap::new();
    for &idx in comp {
        let Some(tri) = tris.get(idx) else {
            continue;
        };
        for p in tri.verts {
            seen.entry(vert_key(p)).or_insert(p);
        }
    }
    seen.into_values().collect()
}

fn component_axis_and_angle(
    tris: &[TriInfo],
    comp: &[usize],
    adj_majors: &[usize],
    patches: &[PlanarPatch],
) -> Option<([f64; 3], f64)> {
    if let ([a, b, ..], true) = (adj_majors, adj_majors.len() >= 2)
        && let (Some(pa), Some(pb)) = (patches.get(*a), patches.get(*b))
    {
        let ang = dot3(pa.normal, pb.normal)
            .abs()
            .clamp(0.0, 1.0)
            .acos()
            .to_degrees();
        let face_ang = if ang > 15.0 { ang } else { 90.0 };
        if let Some(ax) = normalize3(cross3(pa.normal, pb.normal)).map(canonical_axis) {
            return Some((ax, face_ang));
        }
    }
    estimate_axis_from_normals(tris, comp).map(|ax| (ax, 90.0))
}

fn analyze_component(
    tris: &[TriInfo],
    comp: &[usize],
    adj_majors: &[usize],
    patches: &[PlanarPatch],
) -> Option<(DetectedFillet, f64)> {
    if comp.len() < 2 {
        return None;
    }
    let area: f64 = comp
        .iter()
        .filter_map(|&i| tris.get(i).map(|t| t.area))
        .sum();
    let pts3 = unique_component_points(tris, comp);
    if pts3.len() < 4 {
        return None;
    }
    let n_f = f64::from(u32::try_from(pts3.len()).unwrap_or(1));
    let mean = pts3
        .iter()
        .fold([0.0; 3], |acc, &p| add3(acc, scale3(p, 1.0 / n_f)));
    let (axis, face_angle_deg) = component_axis_and_angle(tris, comp, adj_majors, patches)?;
    let (u, v) = basis_from_axis(axis);
    let pts2: Vec<[f64; 2]> = pts3
        .iter()
        .map(|&p| {
            let d = sub3(p, mean);
            [dot3(d, u), dot3(d, v)]
        })
        .collect();
    let line_res = fit_line_2d(&pts2);
    if line_res <= 0.025 {
        return Some((
            DetectedFillet {
                radius_mm: 0.0,
                center: [clean_mm(mean[0]), clean_mm(mean[1]), clean_mm(mean[2])],
                axis: [clean_mm(axis[0]), clean_mm(axis[1]), clean_mm(axis[2])],
                arc_deg: clean_mm(face_angle_deg),
                residual_mm: clean_mm(line_res),
                is_chamfer: true,
            },
            area,
        ));
    }
    let (cx, cy, r, circ_res) = fit_circle_kasa_lm(&pts2)?;
    if !(MIN_CIRCLE_RADIUS_MM..=MAX_CIRCLE_RADIUS_MM).contains(&r) {
        return None;
    }
    let arc = arc_span_deg(&pts2, cx, cy);
    if !(15.0..=205.0).contains(&arc) {
        return None;
    }
    let max_res = (0.05_f64).max(0.06 * r);
    if circ_res > max_res || circ_res >= 0.65 * line_res {
        return None;
    }
    let center3 = add3(mean, add3(scale3(u, cx), scale3(v, cy)));
    Some((
        DetectedFillet {
            radius_mm: clean_mm(r),
            center: [
                clean_mm(center3[0]),
                clean_mm(center3[1]),
                clean_mm(center3[2]),
            ],
            axis: [clean_mm(axis[0]), clean_mm(axis[1]), clean_mm(axis[2])],
            arc_deg: clean_mm(arc),
            residual_mm: clean_mm(circ_res),
            is_chamfer: false,
        },
        area,
    ))
}

fn eval_chamfer_patch(
    tris: &[TriInfo],
    adj: &[Vec<usize>],
    patches: &[PlanarPatch],
    tri_patch: &[usize],
    p_idx: usize,
) -> Option<(DetectedFillet, f64)> {
    let patch = patches.get(p_idx)?;
    if patch.is_major || patch.tris.len() < 2 {
        return None;
    }
    let mut adj_majors: HashMap<usize, usize> = HashMap::new();
    for &t in &patch.tris {
        for &nb in adj.get(t)? {
            let np = *tri_patch.get(nb)?;
            if np != p_idx && patches.get(np).is_some_and(|p| p.is_major) {
                *adj_majors.entry(np).or_insert(0) += 1;
            }
        }
    }
    let mut majors: Vec<(usize, usize)> = adj_majors.into_iter().collect();
    majors.sort_by_key(|a| std::cmp::Reverse(a.1));
    let (Some(&(m0, _)), Some(&(m1, _))) = (majors.first(), majors.get(1)) else {
        return None;
    };
    let (p0, p1) = (patches.get(m0)?, patches.get(m1)?);
    let ang_deg = dot3(p0.normal, p1.normal)
        .clamp(-1.0, 1.0)
        .acos()
        .to_degrees();
    if !(30.0..=150.0).contains(&ang_deg) || patch.area >= 0.85 * p0.area.min(p1.area) {
        return None;
    }
    let a0 = dot3(patch.normal, p0.normal)
        .abs()
        .clamp(0.0, 1.0)
        .acos()
        .to_degrees();
    let a1 = dot3(patch.normal, p1.normal)
        .abs()
        .clamp(0.0, 1.0)
        .acos()
        .to_degrees();
    if (a0 - a1).abs() > 22.0 {
        return None;
    }
    let axis = normalize3(cross3(p0.normal, p1.normal)).map(canonical_axis)?;
    let sum_sq: f64 = patch
        .tris
        .iter()
        .filter_map(|&t| tris.get(t))
        .map(|t| dot3(patch.normal, sub3(t.centroid, patch.origin)).powi(2))
        .sum();
    let rms = (sum_sq / f64::from(u32::try_from(patch.tris.len()).unwrap_or(1))).sqrt();
    (rms <= 0.05).then_some((
        DetectedFillet {
            radius_mm: 0.0,
            center: [
                clean_mm(patch.origin[0]),
                clean_mm(patch.origin[1]),
                clean_mm(patch.origin[2]),
            ],
            axis: [clean_mm(axis[0]), clean_mm(axis[1]), clean_mm(axis[2])],
            arc_deg: clean_mm(ang_deg),
            residual_mm: clean_mm(rms),
            is_chamfer: true,
        },
        patch.area,
    ))
}

fn collect_component(
    start: usize,
    adj: &[Vec<usize>],
    patches: &[PlanarPatch],
    tri_patch: &[usize],
    visited: &mut [bool],
) -> (Vec<usize>, Vec<usize>) {
    let mut queue = VecDeque::new();
    queue.push_back(start);
    if let Some(v) = visited.get_mut(start) {
        *v = true;
    }
    let mut comp = Vec::new();
    let mut adj_major_counts: HashMap<usize, usize> = HashMap::new();
    while let Some(cur) = queue.pop_front() {
        comp.push(cur);
        let Some(neighbors) = adj.get(cur) else {
            continue;
        };
        for &nb in neighbors {
            let Some(&np) = tri_patch.get(nb) else {
                continue;
            };
            if patches.get(np).is_some_and(|p| p.is_major) {
                *adj_major_counts.entry(np).or_insert(0) += 1;
            } else if !visited.get(nb).copied().unwrap_or(true) {
                if let Some(v) = visited.get_mut(nb) {
                    *v = true;
                }
                queue.push_back(nb);
            }
        }
    }
    let mut majors: Vec<(usize, usize)> = adj_major_counts.into_iter().collect();
    majors.sort_by_key(|a| std::cmp::Reverse(a.1));
    (comp, majors.into_iter().map(|(id, _)| id).collect())
}

#[must_use]
pub fn detect_edge_fillets(triangles: &[Triangle]) -> Vec<DetectedFillet> {
    let tris = extract_tris(triangles);
    if tris.len() < 2 {
        return Vec::new();
    }
    let adj = build_adjacency(&tris);
    let (patches, tri_patch) = cluster_planes(&tris);
    let mut visited = vec![false; tris.len()];
    let mut results: Vec<(DetectedFillet, f64)> = Vec::new();
    for start in 0..tris.len() {
        let is_major = tri_patch
            .get(start)
            .and_then(|&p| patches.get(p))
            .is_some_and(|p| p.is_major);
        if is_major || visited.get(start).copied().unwrap_or(true) {
            continue;
        }
        let (comp, major_ids) = collect_component(start, &adj, &patches, &tri_patch, &mut visited);
        if let Some(item) = analyze_component(&tris, &comp, &major_ids, &patches) {
            results.push(item);
        }
    }
    if results.iter().all(|(f, _)| !f.is_chamfer) {
        for p_idx in 0..patches.len() {
            let Some(item) = eval_chamfer_patch(&tris, &adj, &patches, &tri_patch, p_idx) else {
                continue;
            };
            let dup = results.iter().any(|(existing, _)| {
                existing.is_chamfer && norm3(sub3(existing.center, item.0.center)) < 1.0
            });
            if !dup {
                results.push(item);
            }
        }
    }
    results.sort_by(|a, b| {
        a.0.is_chamfer
            .cmp(&b.0.is_chamfer)
            .then_with(|| a.0.residual_mm.total_cmp(&b.0.residual_mm))
            .then_with(|| b.1.total_cmp(&a.1))
    });
    results.into_iter().map(|(f, _)| f).collect()
}
