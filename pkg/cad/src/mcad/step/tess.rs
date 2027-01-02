use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use arc_kernel::mesh::{earcut_polygon, Brep, Face, Shell, Surface};
use arc_kernel::solid::V3;

use crate::mcad::step::instance::pt_key;
use crate::mcad::step::tess_refine::{refine_band_tris, refine_sphere_tris};

const FACET_MIN_PLANES: usize = 2000;
const FACET_PLANE_PCT: usize = 85;
const EPS: f64 = 1e-9;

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
        out.extend(triangulate_face(face.surface, outward, &rings, &mut pool.points)?);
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

fn project_sphere_tangent(rings: &[Vec<usize>], points: &[V3], at: V3) -> Option<Vec<Vec<(f64, f64)>>> {
    let mut sum = V3::default();
    let mut count = 0_usize;
    for r in rings {
        for &id in r {
            let d = pt_at(points, id) - at;
            if d.size() > EPS {
                sum = sum + d.unit();
                count = count.saturating_add(1);
            }
        }
    }
    if count == 0 || sum.size() < EPS {
        return None;
    }
    let mean = sum.unit();
    for r in rings {
        for &id in r {
            let d = pt_at(points, id) - at;
            if d.size() <= EPS || d.unit().dot(mean) <= -0.5 {
                return None;
            }
        }
    }
    let u = mean.normal();
    let v = mean.cross(u).unit();
    Some(
        rings
            .iter()
            .map(|r| {
                r.iter()
                    .map(|&idx| {
                        let d = pt_at(points, idx) - at;
                        let n = if d.size() > EPS { d.unit() } else { mean };
                        let denom = (1.0 + n.dot(mean)).max(0.25);
                        (n.dot(u) / denom, n.dot(v) / denom)
                    })
                    .collect()
            })
            .collect(),
    )
}

pub(crate) fn triangulate_face(
    surface: Surface,
    outward: bool,
    rings: &[Vec<usize>],
    points: &mut Vec<V3>,
) -> Option<Vec<[usize; 3]>> {
    if let Surface::Plane { at, normal } = surface {
        let n = normal.unit();
        let u = n.normal();
        let v = n.cross(u).unit();
        let proj: Vec<_> = rings
            .iter()
            .map(|r| project_plane(r, points, at, u, v))
            .collect();
        return triangulate_with_holes(rings, &proj)
            .map(|tris| orient_face(tris, surface, outward, points));
    }
    if let Surface::Sphere { at, radius } = surface {
        if let Some(proj) = project_sphere_tangent(rings, points, at) {
            return triangulate_with_holes(rings, &proj)
                .map(|tris| refine_sphere_tris(tris, at, radius, points))
                .map(|tris| orient_face(tris, surface, outward, points));
        }
        let proj: Vec<_> = rings
            .iter()
            .map(|r| project_surface(r, points, surface).0)
            .collect();
        return triangulate_with_holes(rings, &proj)
            .map(|tris| refine_sphere_tris(tris, at, radius, points))
            .map(|tris| orient_face(tris, surface, outward, points));
    }
    if let [r0] = rings {
        let (p0, _) = project_surface(r0, points, surface);
        let mut ids = r0.clone();
        let mut uvs = p0;
        if signed_area_2d(&uvs) < 0.0 {
            ids.reverse();
            uvs.reverse();
        }
        let (su, sv) = match surface {
            Surface::Cylinder { radius, .. } | Surface::Cone { radius, .. } => (radius.max(1.0), 1.0),
            Surface::Torus { major, minor, .. } => (major.max(1.0), minor.max(1.0)),
            _ => (1.0, 1.0),
        };
        let coords: Vec<[f64; 2]> = uvs.iter().map(|&(u, v)| [u * su, v * sv]).collect();
        let flat = earcut_polygon(&coords, &[]);
        let mut raw_tris = Vec::with_capacity(flat.len() / 3);
        for &[i0, i1, i2] in flat.as_chunks::<3>().0 {
            raw_tris.push([i0, i1, i2]);
        }
        let refined = refine_band_tris(raw_tris, &mut ids, &mut uvs, surface, points);
        let mut out = Vec::with_capacity(refined.len());
        for [i0, i1, i2] in refined {
            if let (Some(&a), Some(&b), Some(&c)) = (ids.get(i0), ids.get(i1), ids.get(i2))
                && a != b
                && b != c
                && c != a
            {
                out.push([a, b, c]);
            }
        }
        return (!out.is_empty()).then(|| orient_face(out, surface, outward, points));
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
            return zip_closed_band(r0, p0, r1, p1)
                .map(|tris| orient_face(tris, surface, outward, points));
        }
        return triangulate_band_with_holes(rings, &projected, *w0, *w1, surface, points)
            .map(|tris| orient_face(tris, surface, outward, points));
    }
    let proj: Vec<_> = projected.into_iter().map(|(p, _)| p).collect();
    triangulate_with_holes(rings, &proj)
        .map(|tris| orient_face(tris, surface, outward, points))
}

fn subdivide_span(tris: Vec<[usize; 3]>, start: usize, end: usize) -> Vec<[usize; 3]> {
    let mut out = Vec::with_capacity(tris.len());
    let in_span = |i: usize| i >= start && i < end;
    for [a, b, c] in tris {
        let edges = [(a, b, c), (b, c, a), (c, a, b)];
        let mut split = None;
        for &(u, v, opp) in &edges {
            if in_span(u) && in_span(v) && u.abs_diff(v) > 1 {
                split = Some((u, v, opp));
                break;
            }
        }
        let Some((u, v, opp)) = split else {
            out.push([a, b, c]);
            continue;
        };
        if u < v {
            for k in u..v {
                out.push([k, k + 1, opp]);
            }
        } else {
            let mut k = u;
            while k > v {
                out.push([k, k - 1, opp]);
                k -= 1;
            }
        }
    }
    out
}

fn triangulate_band_with_holes(
    rings: &[Vec<usize>],
    projected: &[(Vec<(f64, f64)>, f64)],
    w0: usize,
    w1: usize,
    surface: Surface,
    points: &mut Vec<V3>,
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
    let n_lo = lo.len();
    let n_hi = hi.len();
    let mut ids = Vec::with_capacity(n_lo + n_hi);
    let mut uvs: Vec<(f64, f64)> = Vec::with_capacity(n_lo + n_hi);
    for &(u, v, id) in &lo {
        ids.push(id);
        uvs.push((u + cut, v));
    }
    for &(u, v, id) in hi.iter().rev() {
        ids.push(id);
        uvs.push((u + cut, v));
    }
    let mut coords: Vec<[f64; 2]> = uvs.iter().map(|&(u, v)| [u - cut, v]).collect();
    let mut hole_indices = Vec::with_capacity(holes.len());
    for (_, _, idx) in holes {
        let r = rings.get(idx)?;
        if r.len() < 3 {
            continue;
        }
        let (pts, _) = projected.get(idx)?;
        let mean_u = pts.iter().map(|p| p.0).sum::<f64>()
            / u32::try_from(pts.len()).map_or(1.0, f64::from);
        let du = shift(mean_u) - mean_u;
        let mut h_ids = r.clone();
        let mut h_pts: Vec<(f64, f64)> = pts.iter().map(|&(u, v)| (u + du, v)).collect();
        if signed_area_2d(&h_pts) > 0.0 {
            h_ids.reverse();
            h_pts.reverse();
        }
        hole_indices.push(coords.len());
        ids.extend(h_ids);
        uvs.extend(h_pts.iter().map(|&(u, v)| (u + cut, v)));
        coords.extend(h_pts.into_iter().map(|(u, v)| [u, v]));
    }
    let flat = earcut_polygon(&coords, &hole_indices);
    let mut raw_tris = Vec::with_capacity(flat.len() / 3);
    for &[i0, i1, i2] in flat.as_chunks::<3>().0 {
        raw_tris.push([i0, i1, i2]);
    }
    let split_lo = subdivide_span(raw_tris, 0, n_lo);
    let split_both = subdivide_span(split_lo, n_lo, n_lo + n_hi);
    let refined = refine_band_tris(split_both, &mut ids, &mut uvs, surface, points);
    let mut out = Vec::with_capacity(refined.len());
    for [i0, i1, i2] in refined {
        if let (Some(&a), Some(&b), Some(&c)) = (ids.get(i0), ids.get(i1), ids.get(i2))
            && a != b
            && b != c
            && c != a
        {
            out.push([a, b, c]);
        }
    }
    (!out.is_empty()).then_some(out)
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

fn triangulate_with_holes(rings: &[Vec<usize>], proj: &[Vec<(f64, f64)>]) -> Option<Vec<[usize; 3]>> {
    let best = proj
        .iter()
        .enumerate()
        .max_by(|a, b| signed_area_2d(a.1).abs().total_cmp(&signed_area_2d(b.1).abs()))?
        .0;
    let mut ids = rings.get(best)?.clone();
    let mut coords: Vec<[f64; 2]> = proj.get(best)?.iter().map(|&(u, v)| [u, v]).collect();
    if signed_area_2d(proj.get(best)?) < 0.0 {
        ids.reverse();
        coords.reverse();
    }
    let mut hole_indices = Vec::with_capacity(rings.len().saturating_sub(1));
    for (idx, (r, p)) in rings.iter().zip(proj).enumerate() {
        if idx == best || r.len() < 3 {
            continue;
        }
        hole_indices.push(coords.len());
        let mut h_ids = r.clone();
        let mut h_coords: Vec<[f64; 2]> = p.iter().map(|&(u, v)| [u, v]).collect();
        if signed_area_2d(p) > 0.0 {
            h_ids.reverse();
            h_coords.reverse();
        }
        ids.extend(h_ids);
        coords.extend(h_coords);
    }
    let flat = earcut_polygon(&coords, &hole_indices);
    let mut out = Vec::with_capacity(flat.len() / 3);
    for &[i0, i1, i2] in flat.as_chunks::<3>().0 {
        let (Some(&a), Some(&b), Some(&c)) = (ids.get(i0), ids.get(i1), ids.get(i2)) else {
            continue;
        };
        if a != b && b != c && c != a {
            out.push([a, b, c]);
        }
    }
    (!out.is_empty()).then_some(out)
}
