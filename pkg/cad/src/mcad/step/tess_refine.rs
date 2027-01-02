use std::collections::HashMap;

use arc_kernel::mesh::Surface;
use arc_kernel::solid::V3;

const EPS: f64 = 1e-9;

fn pt_at(points: &[V3], idx1: usize) -> V3 {
    points
        .get(idx1.saturating_sub(1))
        .copied()
        .unwrap_or_default()
}

fn split_tri_by_mids(
    [a, b, c]: [usize; 3],
    mids: [Option<usize>; 3],
    out: &mut Vec<[usize; 3]>,
) {
    match mids {
        [None, None, None] => out.push([a, b, c]),
        [Some(m0), None, None] => {
            out.push([a, m0, c]);
            out.push([m0, b, c]);
        }
        [None, Some(m1), None] => {
            out.push([a, b, m1]);
            out.push([a, m1, c]);
        }
        [None, None, Some(m2)] => {
            out.push([a, b, m2]);
            out.push([m2, b, c]);
        }
        [Some(m0), Some(m1), None] => {
            out.push([a, m0, c]);
            out.push([m0, b, m1]);
            out.push([m0, m1, c]);
        }
        [None, Some(m1), Some(m2)] => {
            out.push([a, b, m1]);
            out.push([m2, m1, c]);
            out.push([a, m1, m2]);
        }
        [Some(m0), None, Some(m2)] => {
            out.push([a, m0, m2]);
            out.push([m0, b, c]);
            out.push([m2, m0, c]);
        }
        [Some(m0), Some(m1), Some(m2)] => {
            out.push([a, m0, m2]);
            out.push([m0, b, m1]);
            out.push([m2, m1, c]);
            out.push([m0, m1, m2]);
        }
    }
}

fn eval_cyl_cone_uv(surface: Surface, u: f64, v: f64) -> Option<V3> {
    let (su, cu) = u.sin_cos();
    match surface {
        Surface::Cylinder { at, axis, radius } => {
            let ex = axis.normal();
            let ey = axis.cross(ex).unit();
            Some(at + (ex * cu + ey * su) * radius + axis * v)
        }
        Surface::Cone { at, axis, radius, slope } => {
            let ex = axis.normal();
            let ey = axis.cross(ex).unit();
            let r = radius + slope * v;
            Some(at + (ex * cu + ey * su) * r + axis * v)
        }
        _ => None,
    }
}

pub(crate) fn refine_band_tris(
    mut tris: Vec<[usize; 3]>,
    ids: &mut Vec<usize>,
    uvs: &mut Vec<(f64, f64)>,
    surface: Surface,
    points: &mut Vec<V3>,
) -> Vec<[usize; 3]> {
    let max_du = 0.30_f64;
    for _ in 0..4 {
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
            let (Some(&ux), Some(&uy)) = (uvs.get(x), uvs.get(y)) else {
                continue;
            };
            if (ux.0 - uy.0).abs() <= max_du {
                continue;
            }
            let mu = (ux.0 + uy.0) * 0.5;
            let mv = (ux.1 + uy.1) * 0.5;
            let Some(p) = eval_cyl_cone_uv(surface, mu, mv) else {
                continue;
            };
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
            split_tri_by_mids(tri, [m(tri[0], tri[1]), m(tri[1], tri[2]), m(tri[2], tri[0])], &mut next);
        }
        tris = next;
    }
    tris
}

pub(crate) fn refine_cyl_cone_single(
    mut tris: Vec<[usize; 3]>,
    surface: Surface,
    points: &mut Vec<V3>,
) -> Vec<[usize; 3]> {
    let (at, axis, radius) = match surface {
        Surface::Cylinder { at, axis, radius } => (at, axis, radius),
        Surface::Cone { at, axis, radius, .. } => (at, axis, radius),
        _ => return tris,
    };
    let max_arc = radius * 0.35;
    for _ in 0..3 {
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
            let (px, py) = (pt_at(points, x), pt_at(points, y));
            let d = py - px;
            let perp = d - axis * d.dot(axis);
            if perp.size() <= max_arc {
                continue;
            }
            let mid = (px + py) * 0.5;
            let rel = mid - at;
            let v = rel.dot(axis);
            let radial = rel - axis * v;
            if radial.size() <= EPS {
                continue;
            }
            let r = match surface {
                Surface::Cone { radius, slope, .. } => radius + slope * v,
                _ => radius,
            };
            let new_id = points.len() + 1;
            points.push(at + axis * v + radial.unit() * r);
            let _ = mids.insert((x, y), new_id);
        }
        if mids.is_empty() {
            break;
        }
        let mut next = Vec::with_capacity(tris.len() + mids.len() * 2);
        for tri in tris {
            let m = |x: usize, y: usize| mids.get(&(x.min(y), x.max(y))).copied();
            split_tri_by_mids(tri, [m(tri[0], tri[1]), m(tri[1], tri[2]), m(tri[2], tri[0])], &mut next);
        }
        tris = next;
    }
    tris
}

pub(crate) fn refine_sphere_tris(
    mut tris: Vec<[usize; 3]>,
    at: V3,
    radius: f64,
    points: &mut Vec<V3>,
) -> Vec<[usize; 3]> {
    let max_len = radius * 0.35;
    for _ in 0..3 {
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
            let (px, py) = (pt_at(points, x), pt_at(points, y));
            if (py - px).size() <= max_len {
                continue;
            }
            let dir = ((px + py) * 0.5) - at;
            if dir.size() <= EPS {
                continue;
            }
            let new_id = points.len() + 1;
            points.push(at + dir.unit() * radius);
            let _ = mids.insert((x, y), new_id);
        }
        if mids.is_empty() {
            break;
        }
        let mut next = Vec::with_capacity(tris.len() + mids.len() * 2);
        for tri in tris {
            let m = |x: usize, y: usize| mids.get(&(x.min(y), x.max(y))).copied();
            split_tri_by_mids(tri, [m(tri[0], tri[1]), m(tri[1], tri[2]), m(tri[2], tri[0])], &mut next);
        }
        tris = next;
    }
    tris
}
