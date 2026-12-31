use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use arc_kernel::mesh::{Brep, Face, Shell, Surface};
use arc_kernel::solid::V3;

use crate::mcad::step::instance::pt_key;

const FACET_MIN_PLANES: usize = 2000;
const FACET_PLANE_PCT: usize = 85;
const EPS: f64 = 1e-9;

type Poly2d = (Vec<usize>, Vec<(f64, f64)>);

pub(crate) fn should_tessellate(brep: &Brep) -> bool {
    let mut total = 0_usize;
    let mut planes = 0_usize;
    for shell in &brep.shells {
        for face in &shell.faces {
            total += 1;
            if matches!(face.surface, Surface::Plane { .. }) {
                planes += 1;
            }
        }
    }
    planes >= FACET_MIN_PLANES && planes.saturating_mul(100) >= total.saturating_mul(FACET_PLANE_PCT)
}

#[derive(Debug, Default)]
pub(crate) struct TessSolid {
    pub(crate) points: Vec<V3>,
    pub(crate) triangles: Vec<[usize; 3]>,
}

struct Pool {
    points: Vec<V3>,
    map: HashMap<(String, String, String), usize>,
}

impl Pool {
    fn new() -> Self {
        Self {
            points: Vec::new(),
            map: HashMap::new(),
        }
    }

    fn intern(&mut self, p: V3) -> usize {
        let key = pt_key(p);
        if let Some(&idx) = self.map.get(&key) {
            return idx;
        }
        let idx = self.points.len() + 1;
        self.points.push(p);
        self.map.insert(key, idx);
        idx
    }
}

pub(crate) fn tessellate_brep(brep: &Brep) -> Option<TessSolid> {
    let mut pool = Pool::new();
    let mut triangles = Vec::new();
    for shell in &brep.shells {
        if shell.volume == 0.0 {
            continue;
        }
        tessellate_shell(brep, shell, shell.volume < 0.0, &mut pool, &mut triangles)?;
    }
    if triangles.is_empty() {
        return None;
    }
    Some(TessSolid {
        points: pool.points,
        triangles,
    })
}

fn tessellate_shell(
    brep: &Brep,
    shell: &Shell,
    flip_shell: bool,
    pool: &mut Pool,
    out: &mut Vec<[usize; 3]>,
) -> Option<()> {
    for face in &shell.faces {
        let rings = build_face_rings(brep, face, pool)?;
        if rings.is_empty() {
            continue;
        }
        let outward = face.outward ^ flip_shell;
        if let [ring] = rings.as_slice() {
            if let [a, b, c] = ring.as_slice() {
                out.push([*a, *b, *c]);
                continue;
            }
            if let [a, b, c, d] = ring.as_slice() {
                out.push([*a, *b, *c]);
                out.push([*a, *c, *d]);
                continue;
            }
        }
        out.extend(triangulate_face(face.surface, outward, &rings, &pool.points)?);
    }
    Some(())
}

fn build_face_rings(brep: &Brep, face: &Face, pool: &mut Pool) -> Option<Vec<Vec<usize>>> {
    let mut rings = Vec::with_capacity(face.loops.len());
    for ring in &face.loops {
        let mut verts: Vec<usize> = Vec::new();
        for &(edge_idx, along) in ring {
            let edge = brep.edges.get(edge_idx)?;
            if edge.points.len() < 2 {
                continue;
            }
            let push_pt = |verts: &mut Vec<usize>, pool: &mut Pool, p: V3| {
                let id = pool.intern(p);
                if verts.last().copied() != Some(id) {
                    verts.push(id);
                }
            };
            if along {
                for &p in &edge.points {
                    push_pt(&mut verts, pool, p);
                }
            } else {
                for &p in edge.points.iter().rev() {
                    push_pt(&mut verts, pool, p);
                }
            }
        }
        if verts.len() >= 2 && verts.first() == verts.last() {
            verts.pop();
        }
        if verts.len() >= 3 {
            rings.push(verts);
        }
    }
    Some(rings)
}

fn pt_at(points: &[V3], idx1: usize) -> V3 {
    points
        .get(idx1.saturating_sub(1))
        .copied()
        .unwrap_or_default()
}

fn orient_face(
    mut tris: Vec<[usize; 3]>,
    surface: Surface,
    outward: bool,
    points: &[V3],
) -> Vec<[usize; 3]> {
    let sign = if outward { 1.0 } else { -1.0 };
    let score: f64 = tris
        .iter()
        .map(|&[a, b, c]| {
            let (pa, pb, pc) = (pt_at(points, a), pt_at(points, b), pt_at(points, c));
            let mid = (pa + pb + pc) * (1.0 / 3.0);
            (pb - pa).cross(pc - pa).dot(surface.off(mid).1 * sign)
        })
        .sum();
    if score < 0.0 {
        for tri in &mut tris {
            tri.swap(1, 2);
        }
    }
    tris
}

fn signed_area_2d(poly: &[(f64, f64)]) -> f64 {
    let n = poly.len();
    if n < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..n {
        if let (Some(a), Some(b)) = (poly.get(i), poly.get((i + 1) % n)) {
            s += a.0.mul_add(b.1, -(b.0 * a.1));
        }
    }
    s * 0.5
}

fn cross_2d(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    (b.0 - a.0).mul_add(c.1 - a.1, -((b.1 - a.1) * (c.0 - a.0)))
}

fn in_tri_2d(p: (f64, f64), a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> bool {
    let c1 = cross_2d(a, b, p);
    let c2 = cross_2d(b, c, p);
    let c3 = cross_2d(c, a, p);
    c1 >= -1e-10 && c2 >= -1e-10 && c3 >= -1e-10
}

fn same_pt_2d(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() <= 1e-10 && (a.1 - b.1).abs() <= 1e-10
}

fn in_tri_2d_any(p: (f64, f64), a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> bool {
    if cross_2d(a, b, c) >= 0.0 {
        in_tri_2d(p, a, b, c)
    } else {
        in_tri_2d(p, a, c, b)
    }
}

fn project_plane(ring: &[usize], points: &[V3], origin: V3, u: V3, v: V3) -> Vec<(f64, f64)> {
    ring.iter()
        .map(|&idx| {
            let d = pt_at(points, idx) - origin;
            (d.dot(u), d.dot(v))
        })
        .collect()
}

fn unwrap_angle(mut a: f64, prev: f64) -> f64 {
    while a - prev > PI {
        a -= TAU;
    }
    while a - prev < -PI {
        a += TAU;
    }
    a
}

fn project_surface(ring: &[usize], points: &[V3], surface: Surface) -> (Vec<(f64, f64)>, f64) {
    let (at, axis, major) = match surface {
        Surface::Cylinder { at, axis, .. } | Surface::Cone { at, axis, .. } => (at, axis, None),
        Surface::Torus { at, axis, major, .. } => (at, axis, Some(major)),
        Surface::Sphere { at, .. } => (at, V3::Z, None),
        Surface::Plane { at, normal } => (at, normal, None),
    };
    let ex = axis.normal();
    let ey = axis.cross(ex).unit();
    let mut out = Vec::with_capacity(ring.len());
    let mut prev_u: Option<f64> = None;
    let mut prev_v: Option<f64> = None;
    let mut total_du = 0.0;
    for &idx in ring {
        let d = pt_at(points, idx) - at;
        let (x, y, z) = (d.dot(ex), d.dot(ey), d.dot(axis));
        let raw_u = y.atan2(x);
        let u = match prev_u {
            None => raw_u,
            Some(p) => {
                let unwrapped = unwrap_angle(raw_u, p);
                total_du += unwrapped - p;
                unwrapped
            }
        };
        prev_u = Some(u);
        let v = match major {
            Some(maj) => {
                let raw_v = z.atan2(x.hypot(y) - maj);
                let uv = prev_v.map_or(raw_v, |p| unwrap_angle(raw_v, p));
                prev_v = Some(uv);
                uv
            }
            None if matches!(surface, Surface::Sphere { .. }) => {
                (z / d.size().max(EPS)).clamp(-1.0, 1.0).asin()
            }
            None => z,
        };
        out.push((u, v));
    }
    if let (Some(first), Some(last)) = (out.first(), out.last()) {
        total_du += unwrap_angle(first.0, last.0) - last.0;
    }
    (out, total_du)
}

pub(crate) fn triangulate_face(
    surface: Surface,
    outward: bool,
    rings: &[Vec<usize>],
    points: &[V3],
) -> Option<Vec<[usize; 3]>> {
    let orient = |tris: Vec<[usize; 3]>| orient_face(tris, surface, outward, points);
    if let Surface::Plane { at, normal } = surface {
        let n = normal.unit();
        let u = n.normal();
        let v = n.cross(u).unit();
        let proj: Vec<_> = rings
            .iter()
            .map(|r| project_plane(r, points, at, u, v))
            .collect();
        let (ids, pts) = merge_holes(rings, &proj)?;
        return ear_clip(&ids, &pts).map(orient);
    }
    if let [r0] = rings {
        let (p0, _) = project_surface(r0, points, surface);
        return ear_clip(r0, &p0).map(orient);
    }
    let projected: Vec<_> = rings
        .iter()
        .map(|r| project_surface(r, points, surface))
        .collect();
    let wraps: Vec<usize> = projected
        .iter()
        .enumerate()
        .filter(|(_, (_, du))| du.abs() > PI)
        .map(|(idx, _)| idx)
        .collect();
    if let [w0, w1] = wraps.as_slice()
        && let (Some(r0), Some(r1), Some((p0, _)), Some((p1, _))) = (
            rings.get(*w0),
            rings.get(*w1),
            projected.get(*w0),
            projected.get(*w1),
        )
    {
        if rings.len() == 2 {
            return zip_closed_band(r0, p0, r1, p1).map(orient);
        }
        return triangulate_band_with_holes(rings, &projected, *w0, *w1).map(orient);
    }
    let proj: Vec<_> = projected.into_iter().map(|(p, _)| p).collect();
    let (ids, pts) = merge_holes(rings, &proj)?;
    ear_clip(&ids, &pts).map(orient)
}

fn triangulate_band_with_holes(
    rings: &[Vec<usize>],
    projected: &[(Vec<(f64, f64)>, f64)],
    w0: usize,
    w1: usize,
) -> Option<Vec<[usize; 3]>> {
    let mut holes: Vec<(f64, f64, usize)> = Vec::new();
    for (idx, (pts, _)) in projected.iter().enumerate() {
        if idx == w0 || idx == w1 {
            continue;
        }
        let umin = pts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let umax = pts.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        holes.push((umin.rem_euclid(TAU), umax.rem_euclid(TAU), idx));
    }
    let cut = (0..16_u32)
        .map(|k| f64::from(k) * (TAU / 16.0))
        .find(|&a| {
            holes.iter().all(|&(lo, hi, _)| {
                if lo <= hi {
                    a < lo - 1e-3 || a > hi + 1e-3
                } else {
                    a > hi + 1e-3 && a < lo - 1e-3
                }
            })
        })
        .unwrap_or(0.0);
    let shift = |u: f64| (u - cut).rem_euclid(TAU);
    let open_ring = |idx: usize| -> Option<Vec<(f64, f64, usize)>> {
        let ids = rings.get(idx)?;
        let (pts, _) = projected.get(idx)?;
        let mut items: Vec<_> = ids
            .iter()
            .zip(pts)
            .map(|(&id, &(u, v))| (shift(u), v, id))
            .collect();
        items.sort_by(|a, b| a.0.total_cmp(&b.0));
        let first = *items.first()?;
        items.push((first.0 + TAU, first.1, first.2));
        Some(items)
    };
    let a = open_ring(w0)?;
    let b = open_ring(w1)?;
    let (va, vb) = (a.first()?.1, b.first()?.1);
    let (lo, hi) = if va <= vb { (a, b) } else { (b, a) };
    let mut outer_ids = Vec::with_capacity(lo.len() + hi.len());
    let mut outer_pts = Vec::with_capacity(lo.len() + hi.len());
    for &(u, v, id) in &lo {
        outer_ids.push(id);
        outer_pts.push((u, v));
    }
    for &(u, v, id) in hi.iter().rev() {
        outer_ids.push(id);
        outer_pts.push((u, v));
    }
    let mut all_rings = vec![outer_ids];
    let mut all_proj = vec![outer_pts];
    for (_, _, idx) in holes {
        let ids = rings.get(idx)?.clone();
        let (pts, _) = projected.get(idx)?;
        let mean_u = pts.iter().map(|p| p.0).sum::<f64>()
            / u32::try_from(pts.len()).map_or(1.0, f64::from);
        let du = shift(mean_u) - mean_u;
        let shifted = pts.iter().map(|&(u, v)| (u + du, v)).collect();
        all_rings.push(ids);
        all_proj.push(shifted);
    }
    let (ids, pts) = merge_holes(&all_rings, &all_proj)?;
    ear_clip(&ids, &pts)
}

fn zip_closed_band(r0: &[usize], p0: &[(f64, f64)], r1: &[usize], p1: &[(f64, f64)]) -> Option<Vec<[usize; 3]>> {
    if r0.len() < 3 || r1.len() < 3 {
        return None;
    }
    let norm = |ring: &[usize], proj: &[(f64, f64)]| -> Vec<(f64, usize)> {
        let mut items: Vec<_> = proj
            .iter()
            .zip(ring)
            .map(|(&(u, _), &idx)| (u.rem_euclid(TAU), idx))
            .collect();
        items.sort_by(|a, b| a.0.total_cmp(&b.0));
        items
    };
    let (a, b) = (norm(r0, p0), norm(r1, p1));
    let (na, nb) = (a.len(), b.len());
    let mut out = Vec::with_capacity(na + nb);
    let (mut i, mut j) = (0_usize, 0_usize);
    while i < na || j < nb {
        let (_, va) = a.get(i % na).copied()?;
        let (_, vb) = b.get(j % nb).copied()?;
        let next_a = a.get((i + 1) % na).copied()?;
        let next_b = b.get((j + 1) % nb).copied()?;
        let da = if i < na {
            next_a.0 + if i + 1 == na { TAU } else { 0.0 }
        } else {
            f64::INFINITY
        };
        let db = if j < nb {
            next_b.0 + if j + 1 == nb { TAU } else { 0.0 }
        } else {
            f64::INFINITY
        };
        if da <= db {
            out.push([va, next_a.1, vb]);
            i += 1;
        } else {
            out.push([va, next_b.1, vb]);
            j += 1;
        }
    }
    Some(out)
}

fn merge_holes(rings: &[Vec<usize>], proj: &[Vec<(f64, f64)>]) -> Option<Poly2d> {
    let best = proj
        .iter()
        .enumerate()
        .max_by(|a, b| signed_area_2d(a.1).abs().total_cmp(&signed_area_2d(b.1).abs()))?
        .0;
    let mut outer_ids = rings.get(best)?.clone();
    let mut outer_pts = proj.get(best)?.clone();
    if signed_area_2d(&outer_pts) < 0.0 {
        outer_ids.reverse();
        outer_pts.reverse();
    }
    let mut holes: Vec<(f64, usize)> = proj
        .iter()
        .enumerate()
        .filter(|(idx, _)| *idx != best)
        .map(|(idx, p)| (p.iter().map(|pt| pt.0).fold(f64::NEG_INFINITY, f64::max), idx))
        .collect();
    holes.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, h_idx) in holes {
        let mut h_ids = rings.get(h_idx)?.clone();
        let mut h_pts = proj.get(h_idx)?.clone();
        if signed_area_2d(&h_pts) > 0.0 {
            h_ids.reverse();
            h_pts.reverse();
        }
        let (hi, hp) = h_pts
            .iter()
            .copied()
            .enumerate()
            .max_by(|a, b| a.1.0.total_cmp(&b.1.0))?;
        let oi = find_bridge_vertex(&outer_pts, hp)?;
        let mut merged_ids = Vec::with_capacity(outer_ids.len() + h_ids.len() + 2);
        let mut merged_pts = Vec::with_capacity(outer_pts.len() + h_pts.len() + 2);
        merged_ids.extend_from_slice(outer_ids.get(..=oi)?);
        merged_pts.extend_from_slice(outer_pts.get(..=oi)?);
        for k in 0..=h_ids.len() {
            let idx = (hi + k) % h_ids.len();
            merged_ids.push(*h_ids.get(idx)?);
            merged_pts.push(*h_pts.get(idx)?);
        }
        merged_ids.push(*outer_ids.get(oi)?);
        merged_pts.push(*outer_pts.get(oi)?);
        merged_ids.extend_from_slice(outer_ids.get(oi + 1..)?);
        merged_pts.extend_from_slice(outer_pts.get(oi + 1..)?);
        outer_ids = merged_ids;
        outer_pts = merged_pts;
    }
    Some((outer_ids, outer_pts))
}

fn find_bridge_vertex(outer: &[(f64, f64)], m: (f64, f64)) -> Option<usize> {
    let n = outer.len();
    let mut best_x = f64::INFINITY;
    let mut candidate = None;
    for i in 0..n {
        let a = *outer.get(i)?;
        let b = *outer.get((i + 1) % n)?;
        if (a.1 <= m.1 && b.1 > m.1) || (b.1 <= m.1 && a.1 > m.1) {
            let ix = a.0 + (m.1 - a.1) / (b.1 - a.1) * (b.0 - a.0);
            if ix >= m.0 - 1e-10 && ix < best_x {
                best_x = ix;
                candidate = Some((ix, if a.0 >= b.0 { i } else { (i + 1) % n }));
            }
        }
    }
    if let Some((ix, p_idx)) = candidate {
        let p = *outer.get(p_idx)?;
        let mut chosen = p_idx;
        let mut best_slope = f64::INFINITY;
        for (i, &r) in outer.iter().enumerate() {
            if r.0 >= m.0 - 1e-10 && in_tri_2d_any(r, m, (ix, m.1), p) && i != p_idx {
                let slope = (r.1 - m.1).abs() / (r.0 - m.0).abs().max(1e-12);
                if slope < best_slope {
                    best_slope = slope;
                    chosen = i;
                }
            }
        }
        return Some(chosen);
    }
    outer
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1.0 - m.0).hypot(a.1.1 - m.1).total_cmp(&(b.1.0 - m.0).hypot(b.1.1 - m.1)))
        .map(|(i, _)| i)
}

fn ear_clip(ids: &[usize], pts: &[(f64, f64)]) -> Option<Vec<[usize; 3]>> {
    let mut rem_ids = ids.to_vec();
    let mut rem_pts = pts.to_vec();
    if signed_area_2d(&rem_pts) < 0.0 {
        rem_ids.reverse();
        rem_pts.reverse();
    }
    let mut out = Vec::with_capacity(rem_ids.len().saturating_sub(2));
    while rem_ids.len() > 3 {
        let n = rem_ids.len();
        let mut clipped = false;
        for i in 0..n {
            let (prev, next) = ((i + n - 1) % n, (i + 1) % n);
            let (Some(&a), Some(&b), Some(&c)) =
                (rem_pts.get(prev), rem_pts.get(i), rem_pts.get(next))
            else {
                continue;
            };
            let (Some(&ia), Some(&ib), Some(&ic)) =
                (rem_ids.get(prev), rem_ids.get(i), rem_ids.get(next))
            else {
                continue;
            };
            if ia == ib || ib == ic || ic == ia {
                rem_ids.remove(i);
                rem_pts.remove(i);
                clipped = true;
                break;
            }
            if cross_2d(a, b, c) <= 1e-9 {
                continue;
            }
            let blocked = (0..n).any(|k| {
                if k == prev || k == i || k == next {
                    return false;
                }
                if rem_ids
                    .get(k)
                    .is_some_and(|&id| id == ia || id == ib || id == ic)
                {
                    return false;
                }
                rem_pts.get(k).is_some_and(|&p| {
                    !same_pt_2d(p, a)
                        && !same_pt_2d(p, b)
                        && !same_pt_2d(p, c)
                        && in_tri_2d(p, a, b, c)
                })
            });
            if !blocked {
                out.push([ia, ib, ic]);
                rem_ids.remove(i);
                rem_pts.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            let deg = (0..n)
                .min_by(|&i, &j| {
                    let area_at = |idx: usize| {
                        let (prev, next) = ((idx + n - 1) % n, (idx + 1) % n);
                        match (rem_pts.get(prev), rem_pts.get(idx), rem_pts.get(next)) {
                            (Some(&a), Some(&b), Some(&c)) => cross_2d(a, b, c).abs(),
                            _ => f64::INFINITY,
                        }
                    };
                    area_at(i).total_cmp(&area_at(j))
                })?;
            let (prev, next) = ((deg + n - 1) % n, (deg + 1) % n);
            let deg_area = match (rem_pts.get(prev), rem_pts.get(deg), rem_pts.get(next)) {
                (Some(&a), Some(&b), Some(&c)) => cross_2d(a, b, c),
                _ => f64::INFINITY,
            };
            if deg_area.abs() > 1e-6 {
                return None;
            }
            rem_ids.remove(deg);
            rem_pts.remove(deg);
        }
    }
    if let [ia, ib, ic] = rem_ids.as_slice()
        && ia != ib
        && ib != ic
        && ic != ia
    {
        out.push([*ia, *ib, *ic]);
    }
    Some(out)
}
