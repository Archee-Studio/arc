use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use arc_kernel::mesh::{earcut_polygon, Brep, Face, Shell, Surface};
use arc_kernel::solid::V3;

use crate::mcad::step::instance::pt_key;
use crate::mcad::step::surfaces_tess::{open_ordered_ring, zip_closed_band_ordered};
use crate::mcad::step::tess_refine::{
    refine_band_tris, refine_sphere_tris, restore_collinear, zip_open_band, BandWrap,
};
use crate::mcad::step::tess_torus::{torus_u_band_tris, torus_v_band_tris};

const FACET_MIN_PLANES: usize = 2000;
const FACET_PLANE_PCT: usize = 85;
const EPS: f64 = 1e-9;

pub(crate) fn should_tessellate(brep: &Brep) -> bool {
    let (mut total, mut planes) = (0_usize, 0_usize);
    for shell in &brep.shells {
        for face in &shell.faces { total += 1; if matches!(face.surface, Surface::Plane { .. }) { planes += 1; } }
    }
    planes >= FACET_MIN_PLANES && planes.saturating_mul(100) >= total.saturating_mul(FACET_PLANE_PCT)
}

#[derive(Debug, Default)]
pub(crate) struct TessSolid { pub(crate) points: Vec<V3>, pub(crate) triangles: Vec<[usize; 3]> }

struct Pool { points: Vec<V3>, map: HashMap<(String, String, String), usize> }

impl Pool {
    fn new() -> Self { Self { points: Vec::new(), map: HashMap::new() } }
    fn intern(&mut self, p: V3) -> usize {
        let key = pt_key(p);
        if let Some(&idx) = self.map.get(&key) { return idx; }
        let idx = self.points.len() + 1;
        self.points.push(p); self.map.insert(key, idx); idx
    }
}

pub(crate) fn tessellate_brep(brep: &Brep) -> Option<TessSolid> {
    let (mut pool, mut triangles) = (Pool::new(), Vec::new());
    for shell in &brep.shells {
        if shell.volume == 0.0 { continue; }
        tessellate_shell(brep, shell, shell.volume < 0.0, &mut pool, &mut triangles)?;
    }
    (!triangles.is_empty()).then_some(TessSolid { points: pool.points, triangles })
}

fn tessellate_shell(brep: &Brep, shell: &Shell, flip_shell: bool, pool: &mut Pool, out: &mut Vec<[usize; 3]>) -> Option<()> {
    for face in &shell.faces {
        let rings = build_face_rings(brep, face, pool)?;
        if rings.is_empty() { continue; }
        let outward = face.outward ^ flip_shell;
        if let [ring] = rings.as_slice() {
            if let [a, b, c] = ring.as_slice() { out.push([*a, *b, *c]); continue; }
            if let [a, b, c, d] = ring.as_slice() { out.push([*a, *b, *c]); out.push([*a, *c, *d]); continue; }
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

fn orient_face(mut tris: Vec<[usize; 3]>, surface: Surface, outward: bool, points: &[V3]) -> Vec<[usize; 3]> {
    let sign = if outward { 1.0 } else { -1.0 };
    let score: f64 = tris.iter().map(|&[a, b, c]| {
        let (pa, pb, pc) = (pt_at(points, a), pt_at(points, b), pt_at(points, c));
        (pb - pa).cross(pc - pa).dot(surface.off((pa + pb + pc) * (1.0 / 3.0)).1 * sign)
    }).sum();
    if score < 0.0 { for tri in &mut tris { tri.swap(1, 2); } }
    tris
}

fn signed_area_2d(poly: &[(f64, f64)]) -> f64 {
    if poly.len() < 3 { return 0.0; }
    let mut s = 0.0;
    for i in 0..poly.len() {
        if let (Some(a), Some(b)) = (poly.get(i), poly.get((i + 1) % poly.len())) { s += a.0.mul_add(b.1, -(b.0 * a.1)); }
    }
    s * 0.5
}

fn project_plane(ring: &[usize], points: &[V3], origin: V3, u: V3, v: V3) -> Vec<(f64, f64)> {
    ring.iter().map(|&idx| { let d = pt_at(points, idx) - origin; (d.dot(u), d.dot(v)) }).collect()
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
    let (at, axis, torus) = match surface {
        Surface::Cylinder { at, axis, .. } | Surface::Cone { at, axis, .. } => (at, axis, None),
        Surface::Torus { at, axis, major, minor } => (at, axis, Some((major, minor))),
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
        let r3 = x.hypot(y);
        let (raw_u, raw_v_opt) = match torus {
            Some((maj, min)) if maj < min => {
                let err_out = ((r3 - maj).hypot(z) - min).abs();
                let err_in = ((-r3 - maj).hypot(z) - min).abs();
                if err_in < err_out {
                    ((-y).atan2(-x), Some(z.atan2(-r3 - maj)))
                } else {
                    (y.atan2(x), Some(z.atan2(r3 - maj)))
                }
            }
            Some((maj, _)) => (y.atan2(x), Some(z.atan2(r3 - maj))),
            None => (y.atan2(x), None),
        };
        let u = match prev_u {
            None => raw_u,
            Some(p) => {
                let unwrapped = unwrap_angle(raw_u, p);
                total_du += unwrapped - p;
                unwrapped
            }
        };
        prev_u = Some(u);
        let v = match raw_v_opt {
            Some(raw_v) => {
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

type SphereTangentProj = (Vec<Vec<(f64, f64)>>, (V3, V3, V3));

fn project_sphere_tangent(
    rings: &[Vec<usize>], points: &[V3], at: V3, outward: bool, seam_hints: &[V3],
) -> Option<SphereTangentProj> {
    let (mut sum, mut count) = (V3::default(), 0_usize);
    for r in rings {
        for &id in r {
            let d = pt_at(points, id) - at;
            if d.size() > EPS { sum = sum + d.unit(); count = count.saturating_add(1); }
        }
    }
    if count == 0 { return None; }
    let mean = if sum.size() >= 1e-3 {
        sum.unit()
    } else if let [r0] = rings && r0.len() >= 3 {
        let mut n = V3::default();
        for i in 0..r0.len() {
            if let (Some(&a), Some(&b)) = (r0.get(i), r0.get((i + 1) % r0.len())) {
                n = n + (pt_at(points, a) - at).cross(pt_at(points, b) - at);
            }
        }
        if n.size() < EPS { return None; }
        let unit_n = n.unit();
        let hint_dot: f64 = seam_hints.iter().map(|&hp| (hp - at).dot(unit_n)).sum();
        if hint_dot.abs() > 1e-6 {
            if hint_dot >= 0.0 { unit_n } else { unit_n * -1.0 }
        } else {
            unit_n * (if outward { 1.0 } else { -1.0 })
        }
    } else {
        return None;
    };
    for r in rings {
        for &id in r {
            let d = pt_at(points, id) - at;
            if d.size() <= EPS || d.unit().dot(mean) <= -0.5 { return None; }
        }
    }
    let u = mean.normal();
    let v = mean.cross(u).unit();
    let proj = rings.iter().map(|r| r.iter().map(|&idx| {
        let d = pt_at(points, idx) - at;
        let n = if d.size() > EPS { d.unit() } else { mean };
        let denom = (1.0 + n.dot(mean)).max(1e-3);
        (n.dot(u) / denom, n.dot(v) / denom)
    }).collect()).collect();
    Some((proj, (mean, u, v)))
}

pub(crate) fn triangulate_face(
    surface: Surface, outward: bool, rings: &[Vec<usize>], points: &mut Vec<V3>,
) -> Option<Vec<[usize; 3]>> {
    triangulate_face_with_hints(surface, outward, rings, &[], points)
}

pub(crate) fn triangulate_face_with_hints(
    surface: Surface, outward: bool, rings: &[Vec<usize>], seam_hints: &[V3], points: &mut Vec<V3>,
) -> Option<Vec<[usize; 3]>> {
    if let Surface::Plane { at, normal } = surface {
        let n = normal.unit(); let u = n.normal(); let v = n.cross(u).unit();
        let proj: Vec<_> = rings.iter().map(|r| project_plane(r, points, at, u, v)).collect();
        return triangulate_with_holes(rings, &proj, (1.0, 1.0), false).map(|t| orient_face(t, surface, outward, points));
    }
    if let Surface::Sphere { at, radius } = surface {
        if let Some((proj, basis)) = project_sphere_tangent(rings, points, at, outward, seam_hints) {
            return triangulate_with_holes(rings, &proj, (1.0, 1.0), false)
                .map(|t| refine_sphere_tris(t, at, radius, points, Some(basis)))
                .map(|t| orient_face(t, surface, outward, points));
        }
        let proj: Vec<_> = rings.iter().map(|r| project_surface(r, points, surface).0).collect();
        return triangulate_with_holes(rings, &proj, (1.0, 1.0), true)
            .map(|t| refine_sphere_tris(t, at, radius, points, None))
            .map(|t| orient_face(t, surface, outward, points));
    }
    if let [r0] = rings {
        let (p0, _) = project_surface(r0, points, surface);
        let mut ids = r0.clone();
        let mut uvs = p0;
        if signed_area_2d(&uvs) < 0.0 {
            ids.reverse();
            uvs.reverse();
        }
        let mut is_cone_fan = false;
        let raw_tris = if matches!(surface, Surface::Cone { .. })
            && let Some(fan) = cone_apex_fan(surface, &uvs, points, &ids)
        {
            is_cone_fan = true;
            fan
        } else if let Some(t) = zip_open_band(&ids, &uvs) {
            t
        } else {
            let (su, sv) = match surface {
                Surface::Cylinder { radius, .. } | Surface::Cone { radius, .. } => (radius.max(1.0), 1.0),
                Surface::Torus { major, minor, .. } => (major.max(1.0), minor.max(1.0)),
                _ => (1.0, 1.0),
            };
            let (vmin, vmax) = uvs.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &(_, v)| (lo.min(v), hi.max(v)));
            let tv = ((vmax - vmin) * 1e-4).max(1e-6);
            if let Some(rot) = uvs.iter().position(|&(_, v)| (v - vmin).abs() > tv && (v - vmax).abs() > tv) {
                ids.rotate_left(rot);
                uvs.rotate_left(rot);
            }
            let coords: Vec<[f64; 2]> = uvs.iter().map(|&(u, v)| [u * su, v * sv]).collect();
            let mut rt = earcut_polygon(&coords, &[]).as_chunks::<3>().0.to_vec();
            for target in [vmin, vmax] {
                let mut s = 0_usize;
                while s < uvs.len() {
                    if uvs.get(s).is_some_and(|&(_, v)| (v - target).abs() <= tv) {
                        let mut e = s + 1;
                        while e < uvs.len() && uvs.get(e).is_some_and(|&(_, v)| (v - target).abs() <= tv) { e += 1; }
                        if e - s >= 3 { rt = subdivide_span(rt, s, e); }
                        s = e;
                    } else { s += 1; }
                }
            }
            restore_collinear(&mut rt, ids.len(), &[(0, ids.len())]);
            rt
        };
        let refined = if is_cone_fan {
            raw_tris
        } else {
            refine_band_tris(raw_tris, &mut ids, &mut uvs, surface, points, BandWrap::None)
        };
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
        && let (Some(r0), Some(r1), Some((p0, _)), Some((p1, _))) = (rings.get(*w0), rings.get(*w1), projected.get(*w0), projected.get(*w1))
    {
        if rings.len() == 2 {
            if matches!(surface, Surface::Torus { .. })
                && let Some(out) = torus_u_band_tris(r0, p0, r1, p1, surface, seam_hints, points)
            {
                return Some(orient_face(out, surface, outward, points));
            }
            return zip_closed_band(r0, p0, r1, p1).map(|t| orient_face(t, surface, outward, points));
        }
        return triangulate_band_with_holes(rings, &projected, *w0, *w1, surface, points).map(|t| orient_face(t, surface, outward, points));
    }
    if matches!(surface, Surface::Torus { .. }) && rings.len() == 2
        && let (Some(r0), Some(r1), Some((p0, _)), Some((p1, _))) = (rings.first(), rings.get(1), projected.first(), projected.get(1))
    {
        let dv_of = |p: &[(f64, f64)]| -> f64 {
            let Some(f) = p.first() else { return 0.0 };
            let (mut s, mut pr) = (0.0, f.1);
            for &(_, v) in p.iter().skip(1) { let w = unwrap_angle(v, pr); s += w - pr; pr = w; }
            s + unwrap_angle(f.1, pr) - pr
        };
        if dv_of(p0).abs() > PI && dv_of(p1).abs() > PI
            && let Some(out) = torus_v_band_tris(r0, p0, r1, p1, surface, seam_hints, points)
        {
            return Some(orient_face(out, surface, outward, points));
        }
    }
    let (su, sv) = match surface {
        Surface::Cylinder { radius, .. } | Surface::Cone { radius, .. } => (radius.max(1.0), 1.0),
        Surface::Torus { major, minor, .. } => (major.max(1.0), minor.max(1.0)),
        _ => (1.0, 1.0),
    };
    let proj: Vec<_> = projected.into_iter().map(|(p, _)| p).collect();
    triangulate_with_holes(rings, &proj, (su, sv), true)
        .map(|tris| orient_face(tris, surface, outward, points))
}

fn cone_apex_fan(
    surface: Surface,
    uvs: &[(f64, f64)],
    points: &[V3],
    ids: &[usize],
) -> Option<Vec<[usize; 3]>> {
    let Surface::Cone { at, axis, .. } = surface else { return None };
    let n = ids.len();
    if n < 3 || n != uvs.len() {
        return None;
    }
    let rad_of = |id: usize| {
        let d = pt_at(points, id) - at;
        (d - axis * d.dot(axis)).size()
    };
    let radii: Vec<f64> = ids.iter().map(|&id| rad_of(id)).collect();
    let max_r = radii.iter().copied().fold(0.0_f64, f64::max);
    if max_r <= 1e-6 {
        return None;
    }
    let apex_tol = (max_r * 1e-3).max(1e-5);
    let apexes: Vec<usize> = radii
        .iter()
        .enumerate()
        .filter(|&(_, &r)| r <= apex_tol)
        .map(|(i, _)| i)
        .collect();
    if apexes.len() != 1 {
        return None;
    }
    let apex = *apexes.first()?;
    let mut tris = Vec::with_capacity(n.saturating_sub(2));
    for step in 1..n.saturating_sub(1) {
        let b = (apex + step) % n;
        let c = (apex + step + 1) % n;
        tris.push([apex, b, c]);
    }
    (!tris.is_empty()).then_some(tris)
}

fn subdivide_span(tris: Vec<[usize; 3]>, start: usize, end: usize) -> Vec<[usize; 3]> {
    let mut out = Vec::with_capacity(tris.len());
    let in_span = |i: usize| i >= start && i < end;
    for [a, b, c] in tris {
        if in_span(a) && in_span(b) && in_span(c) {
            continue;
        }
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
    rings: &[Vec<usize>], projected: &[(Vec<(f64, f64)>, f64)], w0: usize, w1: usize,
    surface: Surface, points: &mut Vec<V3>,
) -> Option<Vec<[usize; 3]>> {
    let mut holes = Vec::new();
    for (idx, (pts, _)) in projected.iter().enumerate() {
        if idx == w0 || idx == w1 { continue; }
        let umin = pts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let umax = pts.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        holes.push((umin.rem_euclid(TAU), umax.rem_euclid(TAU), idx));
    }
    let cut = (0..128_u32)
        .map(|k| f64::from(k) * (TAU / 128.0))
        .max_by(|&a, &b| {
            let gap = |c: f64| {
                holes
                    .iter()
                    .map(|&(lo, hi, _)| {
                        if lo <= hi {
                            if c >= lo && c <= hi {
                                -(c - lo).min(hi - c)
                            } else {
                                (c - lo)
                                    .abs()
                                    .min((c - hi).abs())
                                    .min((c + TAU - hi).abs())
                                    .min((lo + TAU - c).abs())
                            }
                        } else if c >= lo || c <= hi {
                            -((if c >= lo { c - lo } else { c + TAU - lo })
                                .min(if c <= hi { hi - c } else { hi + TAU - c }))
                        } else {
                            (lo - c).min(c - hi)
                        }
                    })
                    .fold(f64::INFINITY, f64::min)
            };
            gap(a).total_cmp(&gap(b))
        })
        .unwrap_or(0.0);
    let shift = |u: f64| (u - cut).rem_euclid(TAU);
    let a = open_ordered_ring(rings.get(w0)?, &projected.get(w0)?.0, cut, TAU)?;
    let b = open_ordered_ring(rings.get(w1)?, &projected.get(w1)?.0, cut, TAU)?;
    let (lo, hi) = if a.first()?.1 <= b.first()?.1 { (a, b) } else { (b, a) };
    let (n_lo, n_hi) = (lo.len(), hi.len());
    let (mut ids, mut uvs) = (Vec::with_capacity(n_lo + n_hi), Vec::with_capacity(n_lo + n_hi));
    for &(u, v, id) in &lo { ids.push(id); uvs.push((u + cut, v)); }
    for &(u, v, id) in hi.iter().rev() { ids.push(id); uvs.push((u + cut, v)); }
    let mut coords: Vec<[f64; 2]> = uvs.iter().map(|&(u, v)| [u - cut, v]).collect();
    let mut hole_indices = Vec::with_capacity(holes.len());
    let mut all_spans: Vec<(usize, usize)> = Vec::with_capacity(holes.len() + 2);
    all_spans.push((0, n_lo));
    all_spans.push((n_lo, n_hi));
    for (_, _, idx) in holes {
        let r = rings.get(idx)?;
        if r.len() < 3 { continue; }
        let (pts, _) = projected.get(idx)?;
        let mean_u = pts.iter().map(|p| p.0).sum::<f64>() / u32::try_from(pts.len()).map_or(1.0, f64::from);
        let du = shift(mean_u) - mean_u;
        let (mut h_ids, mut h_pts): (Vec<_>, Vec<_>) = (r.clone(), pts.iter().map(|&(u, v)| (u + du, v)).collect());
        if signed_area_2d(&h_pts) > 0.0 { h_ids.reverse(); h_pts.reverse(); }
        let start = coords.len();
        hole_indices.push(start);
        all_spans.push((start, h_ids.len()));
        ids.extend(h_ids);
        uvs.extend(h_pts.iter().map(|&(u, v)| (u + cut, v)));
        coords.extend(h_pts.into_iter().map(|(u, v)| [u, v]));
    }
    let mut raw_tris = earcut_polygon(&coords, &hole_indices).as_chunks::<3>().0.to_vec();
    restore_collinear(&mut raw_tris, ids.len(), &all_spans);
    let refined = refine_band_tris(subdivide_span(subdivide_span(raw_tris, 0, n_lo), n_lo, n_lo + n_hi), &mut ids, &mut uvs, surface, points, BandWrap::None);
    let out: Vec<_> = refined.into_iter().filter_map(|[i0, i1, i2]| {
        let (a, b, c) = (*ids.get(i0)?, *ids.get(i1)?, *ids.get(i2)?);
        (a != b && b != c && c != a).then_some([a, b, c])
    }).collect();
    (!out.is_empty()).then_some(out)
}

fn zip_closed_band(r0: &[usize], p0: &[(f64, f64)], r1: &[usize], p1: &[(f64, f64)]) -> Option<Vec<[usize; 3]>> {
    let (tris, ids, _) = zip_closed_band_ordered(r0, p0, r1, p1, TAU)?;
    let mut out = Vec::with_capacity(tris.len());
    for [i0, i1, i2] in tris {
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

fn triangulate_with_holes(
    rings: &[Vec<usize>],
    proj: &[Vec<(f64, f64)>],
    scale: (f64, f64),
    periodic_u: bool,
) -> Option<Vec<[usize; 3]>> {
    let best = proj.iter().enumerate().max_by(|a, b| signed_area_2d(a.1).abs().total_cmp(&signed_area_2d(b.1).abs()))?.0;
    let best_p = proj.get(best)?;
    let (su, sv) = scale;
    let mut ids = rings.get(best)?.clone();
    let mut coords: Vec<[f64; 2]> = best_p.iter().map(|&(u, v)| [u * su, v * sv]).collect();
    if signed_area_2d(best_p) < 0.0 { ids.reverse(); coords.reverse(); }
    let outer_mid_u = best_p.iter().map(|p| p.0).sum::<f64>() / f64::from(u32::try_from(best_p.len().max(1)).unwrap_or(1));
    let mut ring_spans = vec![(0_usize, ids.len())];
    let mut hole_indices = Vec::with_capacity(rings.len().saturating_sub(1));
    for (idx, (r, p)) in rings.iter().zip(proj).enumerate() {
        if idx == best || r.len() < 3 { continue; }
        let du = if periodic_u && !p.is_empty() {
            let hm = p.iter().map(|q| q.0).sum::<f64>() / f64::from(u32::try_from(p.len()).unwrap_or(1));
            ((outer_mid_u - hm) / TAU).round() * TAU
        } else {
            0.0
        };
        let start = coords.len();
        hole_indices.push(start);
        ring_spans.push((start, r.len()));
        let (mut h_ids, mut h_coords): (Vec<_>, Vec<_>) = (r.clone(), p.iter().map(|&(u, v)| [(u + du) * su, v * sv]).collect());
        if signed_area_2d(p) > 0.0 { h_ids.reverse(); h_coords.reverse(); }
        ids.extend(h_ids); coords.extend(h_coords);
    }
    let mut raw_tris: Vec<[usize; 3]> = earcut_polygon(&coords, &hole_indices).as_chunks::<3>().0.to_vec();
    restore_collinear(&mut raw_tris, ids.len(), &ring_spans);
    let out: Vec<_> = raw_tris.into_iter().filter_map(|[i0, i1, i2]| {
        let (a, b, c) = (*ids.get(i0)?, *ids.get(i1)?, *ids.get(i2)?);
        (a != b && b != c && c != a).then_some([a, b, c])
    }).collect();
    (!out.is_empty()).then_some(out)
}
