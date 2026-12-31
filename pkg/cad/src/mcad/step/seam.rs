use std::collections::{BTreeMap, BTreeSet};

use arc_kernel::mesh::{Brep, Edge, Face, Line, Shell, Surface};
use arc_kernel::solid::V3;

const SEAM_MIN_LEN: f64 = 1e-6;
const SEAM_ALIGN_TOL: f64 = 1e-4;
const COPLANAR_TOL: f64 = 1e-5;
const NORMAL_DOT_TOL: f64 = 1.0 - 1e-5;
const AXIS_ALIGN_TOL: f64 = 1e-4;

fn edge_end_pts(edge: &Edge, corners: &[V3]) -> Option<(V3, V3)> {
    let a = corners.get(edge.ends.0).copied().or_else(|| edge.points.first().copied())?;
    let b = corners.get(edge.ends.1).copied().or_else(|| edge.points.last().copied())?;
    Some((a, b))
}

fn is_closed_circle(ring: &[(usize, bool)], edges: &[Edge]) -> Option<(usize, bool, usize, V3, f64)> {
    if ring.len() != 1 {
        return None;
    }
    let &(ei, sense) = ring.first()?;
    let edge = edges.get(ei)?;
    if edge.ends.0 != edge.ends.1 {
        return None;
    }
    match edge.line {
        Line::Circle { at, radius, .. } => Some((ei, sense, edge.ends.0, at, radius)),
        Line::Straight | Line::Free => None,
    }
}

fn has_seam(face: &Face) -> bool {
    let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
    for ring in &face.loops {
        for &(ei, _) in ring {
            *counts.entry(ei).or_insert(0) += 1;
        }
    }
    counts.values().any(|&c| c >= 2)
}

fn meridian_ok(surface: Surface, p0: V3, p1: V3) -> bool {
    let dv = p1 - p0;
    if !dv.size().is_finite() || dv.size() < SEAM_MIN_LEN {
        return false;
    }
    match surface {
        Surface::Cylinder { axis, .. } => dv.cross(axis.unit()).size() <= SEAM_ALIGN_TOL,
        Surface::Cone { at, axis, .. } => {
            let ax = axis.unit();
            let d0 = p0 - at;
            let d1 = p1 - at;
            let r0 = d0 - ax * d0.dot(ax);
            let r1 = d1 - ax * d1.dot(ax);
            let (n0, n1) = (r0.size(), r1.size());
            if n0 < SEAM_MIN_LEN || n1 < SEAM_MIN_LEN {
                return true;
            }
            (r0 * (1.0 / n0)).dot(r1 * (1.0 / n1)) >= 1.0 - SEAM_ALIGN_TOL
        }
        Surface::Torus { .. } | Surface::Sphere { .. } | Surface::Plane { .. } => false,
    }
}

pub(crate) fn insert_periodic_seams(brep: &mut Brep) {
    let corners = &brep.corners;
    for shell in &mut brep.shells {
        for face in &mut shell.faces {
            if !matches!(face.surface, Surface::Cylinder { .. } | Surface::Cone { .. }) {
                continue;
            }
            if has_seam(face) {
                continue;
            }
            let closed: Vec<(usize, usize, bool, usize)> = face
                .loops
                .iter()
                .enumerate()
                .filter_map(|(li, ring)| {
                    let (ei, sense, v, _, _) = is_closed_circle(ring, &brep.edges)?;
                    Some((li, ei, sense, v))
                })
                .collect();
            if face.loops.len() != 2 || closed.len() != 2 {
                continue;
            }
            let (Some(&(li0, ei0, s0, v0)), Some(&(li1, ei1, s1, v1))) =
                (closed.first(), closed.get(1))
            else {
                continue;
            };
            if v0 == v1 {
                continue;
            }
            let (Some(&p0), Some(&p1)) = (corners.get(v0), corners.get(v1)) else {
                continue;
            };
            if !meridian_ok(face.surface, p0, p1) {
                continue;
            }
            let seam_idx = brep.edges.len();
            brep.edges.push(Edge {
                points: vec![p0, p1],
                ends: (v0, v1),
                line: Line::Straight,
            });
            let merged = vec![(ei0, s0), (seam_idx, true), (ei1, s1), (seam_idx, false)];
            let mut new_loops = Vec::with_capacity(face.loops.len().saturating_sub(1));
            new_loops.push(merged);
            for (li, ring) in face.loops.iter().enumerate() {
                if li != li0 && li != li1 {
                    new_loops.push(ring.clone());
                }
            }
            face.loops = new_loops;
        }
    }
}

fn loop_points(ring: &[(usize, bool)], edges: &[Edge], corners: &[V3]) -> Vec<V3> {
    let mut pts = Vec::new();
    for &(ei, along) in ring {
        let Some(edge) = edges.get(ei) else {
            continue;
        };
        if edge.points.len() >= 2 {
            if along {
                pts.extend(edge.points.iter().copied());
            } else {
                pts.extend(edge.points.iter().rev().copied());
            }
        } else if let Some((a, b)) = edge_end_pts(edge, corners) {
            pts.push(if along { a } else { b });
        }
    }
    pts
}

fn loop_area_or_span(face: &Face, ring: &[(usize, bool)], edges: &[Edge], corners: &[V3]) -> f64 {
    if let Some((_, _, _, _, radius)) = is_closed_circle(ring, edges) {
        return std::f64::consts::PI * radius * radius;
    }
    let pts = loop_points(ring, edges, corners);
    if pts.len() < 2 {
        return 0.0;
    }
    match face.surface {
        Surface::Plane { normal, .. } => {
            let n = normal.unit();
            let u = n.normal();
            let v = n.cross(u).unit();
            let p0 = pts.first().copied().unwrap_or_default();
            let mut sum = 0.0_f64;
            for idx in 0..pts.len() {
                let (Some(&a), Some(&b)) = (pts.get(idx), pts.get((idx + 1) % pts.len())) else {
                    continue;
                };
                let (da, db) = (a - p0, b - p0);
                sum += da.dot(u) * db.dot(v) - db.dot(u) * da.dot(v);
            }
            sum.abs() * 0.5
        }
        Surface::Cylinder { .. }
        | Surface::Cone { .. }
        | Surface::Sphere { .. }
        | Surface::Torus { .. } => {
            let mut lo = pts.first().copied().unwrap_or_default();
            let mut hi = lo;
            for p in &pts {
                lo = V3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
                hi = V3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
            }
            (hi - lo).size()
        }
    }
}

fn loop_has_seam(ring: &[(usize, bool)]) -> bool {
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    for &(ei, _) in ring {
        if !seen.insert(ei) {
            return true;
        }
    }
    false
}

pub(crate) fn outer_bound_index(face: &Face, edges: &[Edge], corners: &[V3]) -> Option<usize> {
    if face.loops.is_empty() {
        return None;
    }
    if face.loops.len() == 1 {
        return Some(0);
    }
    if !matches!(face.surface, Surface::Plane { .. })
        && let Some(pos) = face.loops.iter().position(|r| loop_has_seam(r))
    {
        return Some(pos);
    }
    let mut best = 0_usize;
    let mut best_score = -1.0_f64;
    for (idx, ring) in face.loops.iter().enumerate() {
        let score = loop_area_or_span(face, ring, edges, corners);
        if score > best_score {
            best_score = score;
            best = idx;
        }
    }
    Some(best)
}

pub(crate) fn collapsible_dots(brep: &Brep, dot_tol: f64) -> Vec<bool> {
    let is_dot: Vec<bool> = brep
        .edges
        .iter()
        .map(|edge| {
            let first = edge.points.first().copied().unwrap_or_default();
            edge.points.iter().all(|p| (*p - first).size() < dot_tol)
        })
        .collect();
    let mut can = is_dot.clone();
    for shell in &brep.shells {
        for face in &shell.faces {
            for ring in &face.loops {
                let kept = ring
                    .iter()
                    .filter(|&&(ei, _)| !is_dot.get(ei).copied().unwrap_or(false))
                    .count();
                if kept == 0 && !ring.is_empty() {
                    for &(ei, _) in ring {
                        if let Some(slot) = can.get_mut(ei) {
                            *slot = false;
                        }
                    }
                }
            }
        }
    }
    can
}

fn plane_key(surface: Surface) -> Option<(V3, f64)> {
    match surface {
        Surface::Plane { at, normal } => {
            let n = normal.unit();
            let d = at.dot(n);
            Some((n, d))
        }
        Surface::Cylinder { .. }
        | Surface::Cone { .. }
        | Surface::Sphere { .. }
        | Surface::Torus { .. } => None,
    }
}

fn world_normal(face: &Face) -> Option<V3> {
    let (n, _) = plane_key(face.surface)?;
    Some(if face.outward { n } else { n * -1.0 })
}

fn concentric_bounds(face: &Face, edges: &[Edge]) -> Option<(V3, V3, usize, usize, f64, f64)> {
    let (plane_n, _) = plane_key(face.surface)?;
    let mut all_circles: Vec<(usize, V3, f64)> = Vec::new();
    for (li, ring) in face.loops.iter().enumerate() {
        if let Some((_, _, _, at, r)) = is_closed_circle(ring, edges) {
            all_circles.push((li, at, r));
        }
    }
    let &(_, org, _) = all_circles.iter().max_by(|a, b| a.2.total_cmp(&b.2))?;
    let mut circles: Vec<(usize, f64)> = all_circles
        .into_iter()
        .filter(|&(_, at, _)| (at - org).cross(plane_n).size() <= AXIS_ALIGN_TOL)
        .map(|(li, _, r)| (li, r))
        .collect();
    if circles.len() != 2 {
        return None;
    }
    circles.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (lo_li, r_in) = *circles.first()?;
    let (hi_li, r_out) = *circles.last()?;
    if r_out - r_in <= AXIS_ALIGN_TOL {
        return None;
    }
    Some((plane_n, org, lo_li, hi_li, r_in, r_out))
}

pub(crate) fn untangle_coplanar_planes(shell: &mut Shell, edges: &[Edge]) {
    let n = shell.faces.len();
    for i in 0..n {
        let Some((ni, di)) = shell.faces.get(i).and_then(|f| plane_key(f.surface)) else {
            continue;
        };
        let Some(wn_i) = shell.faces.get(i).and_then(world_normal) else {
            continue;
        };
        let Some(bi) = shell.faces.get(i).and_then(|f| concentric_bounds(f, edges)) else {
            continue;
        };
        for j in (i + 1)..n {
            let Some((nj, dj)) = shell.faces.get(j).and_then(|f| plane_key(f.surface)) else {
                continue;
            };
            let dot_n = ni.dot(nj);
            if dot_n.abs() < NORMAL_DOT_TOL {
                continue;
            }
            let same_d = if dot_n > 0.0 {
                (di - dj).abs() <= COPLANAR_TOL
            } else {
                (di + dj).abs() <= COPLANAR_TOL
            };
            if !same_d {
                continue;
            }
            let Some(wn_j) = shell.faces.get(j).and_then(world_normal) else {
                continue;
            };
            if wn_i.dot(wn_j) > -NORMAL_DOT_TOL {
                continue;
            }
            let Some(bj) = shell.faces.get(j).and_then(|f| concentric_bounds(f, edges)) else {
                continue;
            };
            if (bi.1 - bj.1).cross(bi.0).size() > AXIS_ALIGN_TOL {
                continue;
            }
            let (ra_in, ra_out) = (bi.4, bi.5);
            let (rb_in, rb_out) = (bj.4, bj.5);
            let overlap = ra_in + AXIS_ALIGN_TOL < rb_out && rb_in + AXIS_ALIGN_TOL < ra_out;
            if !overlap {
                continue;
            }
            let (outer_i, inner_i) = (bi.3, bi.2);
            let (outer_j, inner_j) = (bj.3, bj.2);
            let (Some(fi_in), Some(fj_out)) = (
                shell.faces.get(i).and_then(|f| f.loops.get(inner_i)).cloned(),
                shell.faces.get(j).and_then(|f| f.loops.get(outer_j)).cloned(),
            ) else {
                continue;
            };
            if ra_out > rb_out && ra_in > rb_in {
                let Some(fi_out) = shell.faces.get(i).and_then(|f| f.loops.get(outer_i)).cloned() else {
                    continue;
                };
                let _ = fi_out;
                if let Some(slot) = shell.faces.get_mut(i).and_then(|f| f.loops.get_mut(inner_i)) {
                    *slot = flip_single(&fj_out);
                }
                if let Some(slot) = shell.faces.get_mut(j).and_then(|f| f.loops.get_mut(outer_j)) {
                    *slot = flip_single(&fi_in);
                }
                let _ = inner_j;
            } else if rb_out > ra_out && rb_in > ra_in {
                let Some(fi_out) = shell.faces.get(i).and_then(|f| f.loops.get(outer_i)).cloned() else {
                    continue;
                };
                let Some(fj_in) = shell.faces.get(j).and_then(|f| f.loops.get(inner_j)).cloned() else {
                    continue;
                };
                if let Some(slot) = shell.faces.get_mut(j).and_then(|f| f.loops.get_mut(inner_j)) {
                    *slot = flip_single(&fi_out);
                }
                if let Some(slot) = shell.faces.get_mut(i).and_then(|f| f.loops.get_mut(outer_i)) {
                    *slot = flip_single(&fj_in);
                }
            }
        }
    }
}

fn flip_single(ring: &[(usize, bool)]) -> Vec<(usize, bool)> {
    ring.iter().map(|&(ei, s)| (ei, !s)).collect()
}

pub(crate) fn orient_standalone_shells(shells: &mut [Shell]) {
    let holds = |outer: &Shell, inner: &Shell| {
        let (a, b) = (inner.low - outer.low, outer.high - inner.high);
        [a.x, a.y, a.z, b.x, b.y, b.z].iter().all(|g| *g > 0.0)
    };
    let positives: Vec<(V3, V3)> = shells
        .iter()
        .filter(|s| s.volume > 0.0)
        .map(|s| (s.low, s.high))
        .collect();
    for shell in shells.iter_mut() {
        if shell.volume >= 0.0 {
            continue;
        }
        let is_void = positives.iter().any(|&(low, high)| {
            holds(
                &Shell { faces: Vec::new(), volume: 1.0, low, high },
                shell,
            )
        });
        if !is_void {
            shell.volume = -shell.volume;
            for face in &mut shell.faces {
                face.outward = !face.outward;
            }
        }
    }
}

pub(crate) fn max_vertex_surface_error(brep: &Brep) -> f64 {
    let mut worst = 0.0_f64;
    for shell in &brep.shells {
        for face in &shell.faces {
            for ring in &face.loops {
                for &(ei, _) in ring {
                    let Some(edge) = brep.edges.get(ei) else {
                        continue;
                    };
                    for vi in [edge.ends.0, edge.ends.1] {
                        if let Some(&p) = brep.corners.get(vi) {
                            let (gap, _) = face.surface.off(p);
                            if gap.is_finite() {
                                worst = worst.max(gap.abs());
                            }
                        }
                    }
                }
            }
        }
    }
    worst
}
