use std::collections::HashSet;
use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use super::analyze::median;
use super::icp::{PointIndex, triangle_key, unique_vertices};
use super::{ScanAxis, Triangle};

const QUANT_SCALE: f64 = 1000.0;
const MIN_SYMMETRY_SCORE: f64 = 0.65;
const MIN_VERTICES: usize = 8;
const MAX_ROT_ORDER: u32 = 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SymmetryKind {
    MirrorX,
    MirrorY,
    MirrorZ,
    Rotational { axis: ScanAxis, order: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DamageZone {
    pub centroid: [f64; 3],
    pub missing_points: usize,
    pub max_gap_mm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SymmetryReport {
    pub detected: Vec<SymmetryKind>,
    pub primary: Option<SymmetryKind>,
    pub symmetry_score: f64,
    pub damage_zones: Vec<DamageZone>,
    pub repaired_triangles: usize,
}

#[derive(Clone, Copy, Debug)]
enum SymmetryTransform {
    Mirror {
        axis: ScanAxis,
        plane: f64,
    },
    Rotate {
        axis: ScanAxis,
        center: [f64; 2],
        angle: f64,
    },
}

#[derive(Clone, Copy, Debug)]
struct Candidate {
    kind: SymmetryKind,
    score: f64,
    transform: SymmetryTransform,
}

impl SymmetryTransform {
    fn apply_point(self, p: [f64; 3]) -> [f64; 3] {
        match self {
            Self::Mirror { axis, plane } => match axis {
                ScanAxis::X => [2.0 * plane - p[0], p[1], p[2]],
                ScanAxis::Y => [p[0], 2.0 * plane - p[1], p[2]],
                ScanAxis::Z => [p[0], p[1], 2.0 * plane - p[2]],
            },
            Self::Rotate {
                axis,
                center,
                angle,
            } => {
                let s = angle.sin();
                let c = angle.cos();
                match axis {
                    ScanAxis::X => {
                        let dy = p[1] - center[0];
                        let dz = p[2] - center[1];
                        [
                            p[0],
                            center[0] + c * dy - s * dz,
                            center[1] + s * dy + c * dz,
                        ]
                    }
                    ScanAxis::Y => {
                        let dz = p[2] - center[0];
                        let dx = p[0] - center[1];
                        [
                            center[1] + s * dz + c * dx,
                            p[1],
                            center[0] + c * dz - s * dx,
                        ]
                    }
                    ScanAxis::Z => {
                        let dx = p[0] - center[0];
                        let dy = p[1] - center[1];
                        [
                            center[0] + c * dx - s * dy,
                            center[1] + s * dx + c * dy,
                            p[2],
                        ]
                    }
                }
            }
        }
    }

    fn apply_normal(self, n: [f64; 3]) -> [f64; 3] {
        match self {
            Self::Mirror { axis, .. } => match axis {
                ScanAxis::X => [-n[0], n[1], n[2]],
                ScanAxis::Y => [n[0], -n[1], n[2]],
                ScanAxis::Z => [n[0], n[1], -n[2]],
            },
            Self::Rotate { angle, axis, .. } => {
                let s = angle.sin();
                let c = angle.cos();
                match axis {
                    ScanAxis::X => [n[0], c * n[1] - s * n[2], s * n[1] + c * n[2]],
                    ScanAxis::Y => [s * n[2] + c * n[0], n[1], c * n[2] - s * n[0]],
                    ScanAxis::Z => [c * n[0] - s * n[1], s * n[0] + c * n[1], n[2]],
                }
            }
        }
    }

    fn apply_triangle(self, tri: Triangle) -> Triangle {
        let normal = self.apply_normal(tri.normal);
        let a = self.apply_point(tri.v[0]);
        let b = self.apply_point(tri.v[1]);
        let c = self.apply_point(tri.v[2]);
        match self {
            Self::Mirror { .. } => Triangle {
                normal,
                v: [a, c, b],
            },
            Self::Rotate { .. } => Triangle {
                normal,
                v: [a, b, c],
            },
        }
    }
}

fn usize_to_f64(n: usize) -> f64 {
    f64::from(u32::try_from(n).unwrap_or(u32::MAX))
}

fn axis_coord(p: [f64; 3], axis: ScanAxis) -> f64 {
    match axis {
        ScanAxis::X => p[0],
        ScanAxis::Y => p[1],
        ScanAxis::Z => p[2],
    }
}

fn transverse_uv(p: [f64; 3], axis: ScanAxis) -> [f64; 2] {
    match axis {
        ScanAxis::X => [p[1], p[2]],
        ScanAxis::Y => [p[2], p[0]],
        ScanAxis::Z => [p[0], p[1]],
    }
}

fn compute_bbox(pts: &[[f64; 3]]) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &p in pts {
        for k in 0..3 {
            if let (Some(l), Some(h), Some(&val)) = (lo.get_mut(k), hi.get_mut(k), p.get(k)) {
                *l = l.min(val);
                *h = h.max(val);
            }
        }
    }
    (lo, hi)
}

fn score_transform(index: &PointIndex, pts: &[[f64; 3]], tf: SymmetryTransform, tol: f64) -> f64 {
    if pts.is_empty() {
        return 0.0;
    }
    let mut hits = 0_usize;
    for &p in pts {
        let moved = tf.apply_point(p);
        if let Some((_q, d)) = index.nearest(moved)
            && d <= tol
        {
            hits += 1;
        }
    }
    usize_to_f64(hits) / usize_to_f64(pts.len())
}

fn best_mirror_candidate(
    index: &PointIndex,
    pts: &[[f64; 3]],
    lo: [f64; 3],
    hi: [f64; 3],
    axis: ScanAxis,
    tol: f64,
) -> Candidate {
    let mid = 0.5 * (axis_coord(lo, axis) + axis_coord(hi, axis));
    let mut coords: Vec<f64> = pts.iter().map(|&p| axis_coord(p, axis)).collect();
    let med = median(&mut coords);
    let mut planes = vec![0.0_f64, mid, med];
    planes.dedup_by(|a, b| (*a - *b).abs() < tol * 0.25);
    let mut best_plane = 0.0_f64;
    let mut best_score = -1.0_f64;
    for plane in planes {
        let tf = SymmetryTransform::Mirror { axis, plane };
        let s = score_transform(index, pts, tf, tol);
        if s > best_score {
            best_score = s;
            best_plane = plane;
        }
    }
    let kind = match axis {
        ScanAxis::X => SymmetryKind::MirrorX,
        ScanAxis::Y => SymmetryKind::MirrorY,
        ScanAxis::Z => SymmetryKind::MirrorZ,
    };
    Candidate {
        kind,
        score: best_score.max(0.0),
        transform: SymmetryTransform::Mirror {
            axis,
            plane: best_plane,
        },
    }
}

fn candidate_centers(
    pts: &[[f64; 3]],
    lo: [f64; 3],
    hi: [f64; 3],
    axis: ScanAxis,
    tol: f64,
) -> Vec<[f64; 2]> {
    let lo_uv = transverse_uv(lo, axis);
    let hi_uv = transverse_uv(hi, axis);
    let mid = [0.5 * (lo_uv[0] + hi_uv[0]), 0.5 * (lo_uv[1] + hi_uv[1])];
    let mut us: Vec<f64> = pts.iter().map(|&p| transverse_uv(p, axis)[0]).collect();
    let mut vs: Vec<f64> = pts.iter().map(|&p| transverse_uv(p, axis)[1]).collect();
    let med = [median(&mut us), median(&mut vs)];
    let mut out = vec![[0.0, 0.0], mid, med];
    out.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < tol * 0.25);
    out
}

fn non_trivial_off_axis(pts: &[[f64; 3]], axis: ScanAxis, center: [f64; 2], tol: f64) -> bool {
    let count = pts
        .iter()
        .filter(|&&p| {
            let uv = transverse_uv(p, axis);
            (uv[0] - center[0]).hypot(uv[1] - center[1]) > tol * 2.0
        })
        .count();
    count >= MIN_VERTICES / 2
}

fn best_rotational_candidate(
    index: &PointIndex,
    pts: &[[f64; 3]],
    lo: [f64; 3],
    hi: [f64; 3],
    axis: ScanAxis,
    tol: f64,
) -> Option<Candidate> {
    let centers = candidate_centers(pts, lo, hi, axis, tol);
    let mut best: Option<Candidate> = None;
    for center in centers {
        if !non_trivial_off_axis(pts, axis, center, tol) {
            continue;
        }
        for order in 2..=MAX_ROT_ORDER {
            let angle = TAU / f64::from(order);
            let tf = SymmetryTransform::Rotate {
                axis,
                center,
                angle,
            };
            let score = score_transform(index, pts, tf, tol);
            if score < MIN_SYMMETRY_SCORE {
                continue;
            }
            let replace = match best {
                None => true,
                Some(prev) => {
                    let prev_order = match prev.kind {
                        SymmetryKind::Rotational { order: o, .. } => o,
                        _ => 0,
                    };
                    score > prev.score + 0.08 || (score + 0.08 >= prev.score && order > prev_order)
                }
            };
            if replace {
                best = Some(Candidate {
                    kind: SymmetryKind::Rotational { axis, order },
                    score,
                    transform: tf,
                });
            }
        }
    }
    best
}

fn cluster_damage(missing: &[([f64; 3], f64)], radius: f64) -> Vec<DamageZone> {
    if missing.is_empty() {
        return Vec::new();
    }
    let mut clusters: Vec<(Vec<[f64; 3]>, f64)> = Vec::new();
    for &(pt, gap) in missing {
        let mut target: Option<usize> = None;
        for (idx, (members, _)) in clusters.iter().enumerate() {
            if members.iter().any(|m| {
                let dx = m[0] - pt[0];
                let dy = m[1] - pt[1];
                let dz = m[2] - pt[2];
                dx * dx + dy * dy + dz * dz <= radius * radius
            }) {
                target = Some(idx);
                break;
            }
        }
        if let Some(idx) = target
            && let Some((members, max_gap)) = clusters.get_mut(idx)
        {
            members.push(pt);
            *max_gap = max_gap.max(gap);
        } else {
            clusters.push((vec![pt], gap));
        }
    }
    let mut zones: Vec<DamageZone> = clusters
        .into_iter()
        .map(|(members, max_gap_mm)| {
            let mut sum = [0.0_f64; 3];
            for p in &members {
                sum[0] += p[0];
                sum[1] += p[1];
                sum[2] += p[2];
            }
            let n = usize_to_f64(members.len()).max(1.0);
            DamageZone {
                centroid: [sum[0] / n, sum[1] / n, sum[2] / n],
                missing_points: members.len(),
                max_gap_mm,
            }
        })
        .collect();
    zones.sort_by_key(|a| std::cmp::Reverse(a.missing_points));
    zones
}

fn transform_steps(cand: &Candidate) -> Vec<SymmetryTransform> {
    match (cand.kind, cand.transform) {
        (
            SymmetryKind::Rotational { order, .. },
            SymmetryTransform::Rotate {
                axis,
                center,
                angle,
            },
        ) => (1..order)
            .map(|m| SymmetryTransform::Rotate {
                axis,
                center,
                angle: angle * f64::from(m),
            })
            .collect(),
        (_, tf) => vec![tf],
    }
}

struct RepairState<'a> {
    seen_tris: &'a mut HashSet<[[u64; 3]; 3]>,
    seen_missing: &'a mut HashSet<[u64; 3]>,
    out_tris: &'a mut Vec<Triangle>,
    missing_pts: &'a mut Vec<([f64; 3], f64)>,
}

fn apply_repair_pass(
    source_tris: &[Triangle],
    index: &mut PointIndex,
    cand: &Candidate,
    tol: f64,
    state: &mut RepairState<'_>,
) -> usize {
    let steps = transform_steps(cand);
    let mut added = 0_usize;
    for step in steps {
        let mut step_added = 0_usize;
        for &tri in source_tris {
            let moved = step.apply_triangle(tri);
            let mut has_gap = false;
            for p in moved.v {
                let d = index.nearest(p).map_or(f64::INFINITY, |(_q, dist)| dist);
                if d > tol {
                    has_gap = true;
                    let key = super::icp::vertex_key(p, QUANT_SCALE);
                    if state.seen_missing.insert(key) {
                        state.missing_pts.push((p, d));
                    }
                }
            }
            if has_gap && state.seen_tris.insert(triangle_key(&moved, QUANT_SCALE)) {
                state.out_tris.push(moved);
                step_added += 1;
            }
        }
        if step_added > 0 {
            added += step_added;
            let updated_pts = unique_vertices(state.out_tris, QUANT_SCALE);
            *index = PointIndex::build(&updated_pts);
        }
    }
    added
}

fn choose_primary(candidates: &[Candidate]) -> Option<Candidate> {
    let mut best: Option<Candidate> = None;
    for &c in candidates {
        let replace = match best {
            None => true,
            Some(prev) => {
                let c_rot = matches!(c.kind, SymmetryKind::Rotational { order, .. } if order >= 3);
                let p_rot =
                    matches!(prev.kind, SymmetryKind::Rotational { order, .. } if order >= 3);
                if c.score > prev.score + 0.12 {
                    true
                } else if prev.score > c.score + 0.12 {
                    false
                } else if c_rot != p_rot {
                    c_rot
                } else {
                    c.score > prev.score
                }
            }
        };
        if replace {
            best = Some(c);
        }
    }
    best
}

pub fn reconstruct_symmetric_mesh(
    tris: &[Triangle],
    tol_mm: f64,
) -> (Vec<Triangle>, SymmetryReport) {
    let tol = tol_mm.max(1e-3);
    let pts = unique_vertices(tris, QUANT_SCALE);
    if tris.is_empty() || pts.len() < MIN_VERTICES {
        return (
            tris.to_vec(),
            SymmetryReport {
                detected: Vec::new(),
                primary: None,
                symmetry_score: 0.0,
                damage_zones: Vec::new(),
                repaired_triangles: 0,
            },
        );
    }
    let index = PointIndex::build(&pts);
    let (lo, hi) = compute_bbox(&pts);
    let diag = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2)).sqrt();
    let axes = [ScanAxis::X, ScanAxis::Y, ScanAxis::Z];
    let mut all_candidates = Vec::new();
    let mut best_raw_score = 0.0_f64;
    for axis in axes {
        let m = best_mirror_candidate(&index, &pts, lo, hi, axis, tol);
        best_raw_score = best_raw_score.max(m.score);
        if m.score >= MIN_SYMMETRY_SCORE {
            all_candidates.push(m);
        }
        if let Some(rot) = best_rotational_candidate(&index, &pts, lo, hi, axis, tol) {
            best_raw_score = best_raw_score.max(rot.score);
            all_candidates.push(rot);
        }
    }
    let detected: Vec<SymmetryKind> = all_candidates.iter().map(|c| c.kind).collect();
    let primary_cand = choose_primary(&all_candidates);
    let Some(primary_c) = primary_cand else {
        return (
            tris.to_vec(),
            SymmetryReport {
                detected,
                primary: None,
                symmetry_score: best_raw_score,
                damage_zones: Vec::new(),
                repaired_triangles: 0,
            },
        );
    };
    let mut out_tris = tris.to_vec();
    let mut seen_tris: HashSet<[[u64; 3]; 3]> =
        tris.iter().map(|t| triangle_key(t, QUANT_SCALE)).collect();
    let mut seen_missing = HashSet::new();
    let mut missing_pts = Vec::new();
    let mut repaired_triangles = 0_usize;
    let mut current_index = index;
    let mut state = RepairState {
        seen_tris: &mut seen_tris,
        seen_missing: &mut seen_missing,
        out_tris: &mut out_tris,
        missing_pts: &mut missing_pts,
    };
    repaired_triangles += apply_repair_pass(tris, &mut current_index, &primary_c, tol, &mut state);
    for cand in &all_candidates {
        if cand.kind == primary_c.kind {
            continue;
        }
        repaired_triangles += apply_repair_pass(tris, &mut current_index, cand, tol, &mut state);
    }
    let cluster_radius = (tol * 8.0).max(diag * 0.12);
    let damage_zones = cluster_damage(&missing_pts, cluster_radius);
    let report = SymmetryReport {
        detected,
        primary: Some(primary_c.kind),
        symmetry_score: best_raw_score,
        damage_zones,
        repaired_triangles,
    };
    (out_tris, report)
}
