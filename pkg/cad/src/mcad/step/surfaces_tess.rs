use std::collections::HashMap;

use arc_kernel::mesh::earcut_polygon;
use arc_kernel::solid::V3;

use crate::mcad::step::surfaces::FreeformSurface;

const EPS: f64 = 1e-9;

fn pt_at(points: &[V3], idx1: usize) -> V3 {
    points
        .get(idx1.saturating_sub(1))
        .copied()
        .unwrap_or_default()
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

fn unwrap_period(mut a: f64, prev: f64, period: f64) -> f64 {
    if period <= EPS {
        return a;
    }
    let half = period * 0.5;
    while a - prev > half {
        a -= period;
    }
    while a - prev < -half {
        a += period;
    }
    a
}

fn split_tri_mids([a, b, c]: [usize; 3], mids: [Option<usize>; 3], out: &mut Vec<[usize; 3]>) {
    match mids {
        [None, None, None] => out.push([a, b, c]),
        [Some(m0), None, None] => { out.push([a, m0, c]); out.push([m0, b, c]); }
        [None, Some(m1), None] => { out.push([a, b, m1]); out.push([a, m1, c]); }
        [None, None, Some(m2)] => { out.push([a, b, m2]); out.push([m2, b, c]); }
        [Some(m0), Some(m1), None] => { out.push([a, m0, c]); out.push([m0, b, m1]); out.push([m0, m1, c]); }
        [None, Some(m1), Some(m2)] => { out.push([a, b, m1]); out.push([m2, m1, c]); out.push([a, m1, m2]); }
        [Some(m0), None, Some(m2)] => { out.push([a, m0, m2]); out.push([m0, b, c]); out.push([m2, m0, c]); }
        [Some(m0), Some(m1), Some(m2)] => {
            out.push([a, m0, m2]); out.push([m0, b, m1]); out.push([m2, m1, c]); out.push([m0, m1, m2]);
        }
    }
}

fn orient_freeform(
    mut tris: Vec<[usize; 3]>,
    surf: &FreeformSurface,
    outward: bool,
    points: &[V3],
) -> Vec<[usize; 3]> {
    let sign = if outward { 1.0 } else { -1.0 };
    let score: f64 = tris
        .iter()
        .map(|&[a, b, c]| {
            let (pa, pb, pc) = (pt_at(points, a), pt_at(points, b), pt_at(points, c));
            let mid = (pa + pb + pc) * (1.0 / 3.0);
            let (u, v) = surf.project_uv(mid);
            (pb - pa).cross(pc - pa).dot(surf.normal(u, v) * sign)
        })
        .sum();
    if score < 0.0 {
        for tri in &mut tris {
            tri.swap(1, 2);
        }
    }
    tris
}

fn refine_freeform_tris(
    mut tris: Vec<[usize; 3]>,
    ids: &mut Vec<usize>,
    uvs: &mut Vec<(f64, f64)>,
    surf: &FreeformSurface,
    points: &mut Vec<V3>,
) -> Vec<[usize; 3]> {
    let max_du = match surf.u_period() {
        Some(p) => p * 0.1,
        None => f64::INFINITY,
    };
    let mut diag = 0.0_f64;
    for &[a, b, c] in &tris {
        let (Some(&ia), Some(&ib), Some(&ic)) = (ids.get(a), ids.get(b), ids.get(c)) else { continue };
        let (pa, pb, pc) = (pt_at(points, ia), pt_at(points, ib), pt_at(points, ic));
        diag = diag.max((pb - pa).size()).max((pc - pb).size()).max((pa - pc).size());
    }
    let max_edge = (diag * 0.25).max(0.25);
    for _ in 0..3 {
        if tris.len() > 2048 {
            break;
        }
        let mut counts: HashMap<(usize, usize), usize> = HashMap::new();
        for &[a, b, c] in &tris {
            for (x, y) in [(a, b), (b, c), (c, a)] {
                *counts.entry((x.min(y), x.max(y))).or_insert(0) += 1;
            }
        }
        let mut mids: HashMap<(usize, usize), usize> = HashMap::new();
        for (&(x, y), &cnt) in &counts {
            if cnt != 2 {
                continue;
            }
            let (Some(&ux), Some(&uy)) = (uvs.get(x), uvs.get(y)) else { continue };
            let (Some(&ix), Some(&iy)) = (ids.get(x), ids.get(y)) else { continue };
            let (px, py) = (pt_at(points, ix), pt_at(points, iy));
            let len = (py - px).size();
            if len <= max_edge && (ux.0 - uy.0).abs() <= max_du {
                continue;
            }
            let mu = (ux.0 + uy.0) * 0.5;
            let mv = (ux.1 + uy.1) * 0.5;
            let Some(p) = surf.eval(mu, mv) else { continue };
            let chord_err = (p - (px + py) * 0.5).size();
            if chord_err <= len * 0.01 && (ux.0 - uy.0).abs() <= max_du {
                continue;
            }
            let new_pool_id = points.len() + 1;
            points.push(p);
            let new_idx = ids.len();
            ids.push(new_pool_id);
            uvs.push((mu, mv));
            let _ = mids.insert((x, y), new_idx);
        }
        if mids.is_empty() {
            break;
        }
        let mut next = Vec::with_capacity(tris.len() + mids.len() * 2);
        for tri in tris {
            let m = |x: usize, y: usize| mids.get(&(x.min(y), x.max(y))).copied();
            split_tri_mids(tri, [m(tri[0], tri[1]), m(tri[1], tri[2]), m(tri[2], tri[0])], &mut next);
        }
        tris = next;
    }
    tris
}

pub(crate) fn triangulate_freeform_face(
    surf: &FreeformSurface,
    outward: bool,
    rings: &[Vec<usize>],
    points: &mut Vec<V3>,
) -> Option<Vec<[usize; 3]>> {
    if rings.is_empty() {
        return None;
    }
    let period = surf.u_period();
    let mut projected: Vec<(Vec<(f64, f64)>, f64)> = Vec::with_capacity(rings.len());
    for ring in rings {
        let mut uv_ring = Vec::with_capacity(ring.len());
        let mut prev_u: Option<f64> = None;
        let mut total_du = 0.0;
        for &id in ring {
            let (raw_u, v) = surf.project_uv(pt_at(points, id));
            let u = match (prev_u, period) {
                (Some(pu), Some(per)) => {
                    let uw = unwrap_period(raw_u, pu, per);
                    total_du += uw - pu;
                    uw
                }
                _ => raw_u,
            };
            prev_u = Some(u);
            uv_ring.push((u, v));
        }
        if let (Some(per), Some(first), Some(last)) = (period, uv_ring.first(), uv_ring.last()) {
            total_du += unwrap_period(first.0, last.0, per) - last.0;
        }
        projected.push((uv_ring, total_du));
    }

    if let Some(per) = period {
        let wraps: Vec<usize> = projected
            .iter()
            .enumerate()
            .filter(|(_, (_, du))| du.abs() > per * 0.5)
            .map(|(i, _)| i)
            .collect();
        if let [w0, w1] = wraps.as_slice()
            && rings.len() == 2
            && let (Some(r0), Some(r1), Some((p0, _)), Some((p1, _))) = (
                rings.get(*w0),
                rings.get(*w1),
                projected.get(*w0),
                projected.get(*w1),
            )
        {
            let norm = |ring: &[usize], proj: &[(f64, f64)]| -> Vec<(f64, usize)> {
                let mut items: Vec<_> = proj
                    .iter()
                    .zip(ring)
                    .map(|(&(u, _), &idx)| (u.rem_euclid(per), idx))
                    .collect();
                items.sort_by(|a, b| a.0.total_cmp(&b.0));
                items
            };
            let (a, b) = (norm(r0, p0), norm(r1, p1));
            let (na, nb) = (a.len(), b.len());
            if na >= 3 && nb >= 3 {
                let mut out = Vec::with_capacity(na + nb);
                let (mut i, mut j) = (0_usize, 0_usize);
                while i < na || j < nb {
                    let (_, va) = a.get(i % na).copied()?;
                    let (_, vb) = b.get(j % nb).copied()?;
                    let next_a = a.get((i + 1) % na).copied()?;
                    let next_b = b.get((j + 1) % nb).copied()?;
                    let da = if i < na {
                        next_a.0 + if i + 1 == na { per } else { 0.0 }
                    } else {
                        f64::INFINITY
                    };
                    let db = if j < nb {
                        next_b.0 + if j + 1 == nb { per } else { 0.0 }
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
                return Some(orient_freeform(out, surf, outward, points));
            }
        }
    }

    let best = projected
        .iter()
        .enumerate()
        .max_by(|a, b| signed_area_2d(&a.1.0).abs().total_cmp(&signed_area_2d(&b.1.0).abs()))?
        .0;
    let mut ids = rings.get(best)?.clone();
    let mut uvs = projected.get(best)?.0.clone();
    if signed_area_2d(&uvs) < 0.0 {
        ids.reverse();
        uvs.reverse();
    }
    let mut coords: Vec<[f64; 2]> = uvs.iter().map(|&(u, v)| [u, v]).collect();
    let mut hole_indices = Vec::with_capacity(rings.len().saturating_sub(1));
    for (idx, (r, (p, _))) in rings.iter().zip(&projected).enumerate() {
        if idx == best || r.len() < 3 {
            continue;
        }
        hole_indices.push(coords.len());
        let mut h_ids = r.clone();
        let mut h_uvs = p.clone();
        if signed_area_2d(&h_uvs) > 0.0 {
            h_ids.reverse();
            h_uvs.reverse();
        }
        ids.extend(h_ids);
        coords.extend(h_uvs.iter().map(|&(u, v)| [u, v]));
        uvs.extend(h_uvs);
    }
    let flat = earcut_polygon(&coords, &hole_indices);
    let mut raw_tris = Vec::with_capacity(flat.len() / 3);
    for &[i0, i1, i2] in flat.as_chunks::<3>().0 {
        raw_tris.push([i0, i1, i2]);
    }
    let refined = refine_freeform_tris(raw_tris, &mut ids, &mut uvs, surf, points);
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
    (!out.is_empty()).then(|| orient_freeform(out, surf, outward, points))
}
