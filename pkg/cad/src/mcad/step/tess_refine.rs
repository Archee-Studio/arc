use std::collections::HashMap;

use std::f64::consts::{PI, TAU};

use arc_kernel::mesh::Surface;
use arc_kernel::solid::V3;

use crate::mcad::step::read_env::Pool;

const EPS: f64 = 1e-9;
const SPHERE_LAT: usize = 32;
const SPHERE_LON: usize = 48;
const TORUS_MAJ: usize = 48;
const TORUS_MIN: usize = 32;

pub(crate) fn sphere_tris(center: V3, radius: f64, outward: bool, pool: &mut Pool) -> Vec<[usize; 3]> {
    let south = pool.intern(center - V3::Z * radius);
    let mut rings = Vec::with_capacity(SPHERE_LAT.saturating_sub(1));
    let nlat = f64::from(u32::try_from(SPHERE_LAT).unwrap_or(2));
    let nlon = f64::from(u32::try_from(SPHERE_LON).unwrap_or(1));
    for i in 1..SPHERE_LAT {
        let (sl, cl) = (-PI * 0.5 + PI * f64::from(u32::try_from(i).unwrap_or(1)) / nlat).sin_cos();
        let mut ring = Vec::with_capacity(SPHERE_LON);
        for j in 0..SPHERE_LON {
            let (so, co) = (TAU * f64::from(u32::try_from(j).unwrap_or(0)) / nlon).sin_cos();
            ring.push(pool.intern(center + V3::new(radius * cl * co, radius * cl * so, radius * sl)));
        }
        rings.push(ring);
    }
    let north = pool.intern(center + V3::Z * radius);
    let mut out = Vec::new();
    let push = |out: &mut Vec<[usize; 3]>, a: usize, b: usize, c: usize| {
        out.push(if outward { [a, b, c] } else { [a, c, b] });
    };
    if let Some(first) = rings.first() {
        for j in 0..SPHERE_LON {
            if let (Some(&a), Some(&b)) = (first.get(j), first.get((j + 1) % SPHERE_LON)) {
                push(&mut out, south, b, a);
            }
        }
    }
    for i in 0..rings.len().saturating_sub(1) {
        if let (Some(r0), Some(r1)) = (rings.get(i), rings.get(i + 1)) {
            for j in 0..SPHERE_LON {
                let j2 = (j + 1) % SPHERE_LON;
                if let (Some(&a), Some(&b), Some(&c), Some(&d)) = (r0.get(j), r0.get(j2), r1.get(j2), r1.get(j)) {
                    push(&mut out, a, b, c);
                    push(&mut out, a, c, d);
                }
            }
        }
    }
    if let Some(last) = rings.last() {
        for j in 0..SPHERE_LON {
            if let (Some(&a), Some(&b)) = (last.get(j), last.get((j + 1) % SPHERE_LON)) {
                push(&mut out, a, b, north);
            }
        }
    }
    out
}

pub(crate) fn torus_tris(center: V3, axis: V3, major: f64, minor: f64, outward: bool, pool: &mut Pool) -> Vec<[usize; 3]> {
    let ax = if axis.size() > 1e-12 { axis.unit() } else { V3::Z };
    let ex = ax.normal();
    let ey = ax.cross(ex).unit();
    let nmaj = f64::from(u32::try_from(TORUS_MAJ).unwrap_or(1));
    let nmin = f64::from(u32::try_from(TORUS_MIN).unwrap_or(1));
    let mut grid = Vec::with_capacity(TORUS_MAJ);
    for i in 0..TORUS_MAJ {
        let (su, cu) = (TAU * f64::from(u32::try_from(i).unwrap_or(0)) / nmaj).sin_cos();
        let rad = ex * cu + ey * su;
        let mut ring = Vec::with_capacity(TORUS_MIN);
        for j in 0..TORUS_MIN {
            let (sv, cv) = (TAU * f64::from(u32::try_from(j).unwrap_or(0)) / nmin).sin_cos();
            ring.push(pool.intern(center + rad * (major + minor * cv) + ax * (minor * sv)));
        }
        grid.push(ring);
    }
    let mut out = Vec::new();
    for i in 0..TORUS_MAJ {
        if let (Some(r0), Some(r1)) = (grid.get(i), grid.get((i + 1) % TORUS_MAJ)) {
            for j in 0..TORUS_MIN {
                let j2 = (j + 1) % TORUS_MIN;
                if let (Some(&a), Some(&b), Some(&c), Some(&d)) = (r0.get(j), r1.get(j), r1.get(j2), r0.get(j2)) {
                    if outward { out.push([a, b, c]); out.push([a, c, d]); } else { out.push([a, c, b]); out.push([a, d, c]); }
                }
            }
        }
    }
    out
}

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
        Surface::Torus { at, axis, major, minor } => {
            let ex = axis.normal();
            let ey = axis.cross(ex).unit();
            let (sv, cv) = v.sin_cos();
            let rad = ex * cu + ey * su;
            Some(at + rad * (major + minor * cv) + axis * (minor * sv))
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
    let max_du = 0.25_f64;
    let max_dv = match surface {
        Surface::Torus { .. } => 0.25_f64,
        _ => f64::INFINITY,
    };
    for _ in 0..4 {
        if tris.len() > 8192 {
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
            let (Some(&ux), Some(&uy)) = (uvs.get(x), uvs.get(y)) else {
                continue;
            };
            if (ux.0 - uy.0).abs() <= max_du && (ux.1 - uy.1).abs() <= max_dv {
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

pub(crate) fn refine_sphere_tris(
    mut tris: Vec<[usize; 3]>,
    at: V3,
    radius: f64,
    points: &mut Vec<V3>,
) -> Vec<[usize; 3]> {
    let max_len = radius * 0.14;
    for _ in 0..4 {
        if tris.len() > 12_000 {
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

pub(crate) fn split_t_junctions(tris: &mut Vec<[usize; 3]>, points: &[V3]) {
    let dist_tol = 1e-3_f64;
    for _ in 0..2 {
        let mut counts: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (ti, &[a, b, c]) in tris.iter().enumerate() {
            for (x, y) in [(a, b), (b, c), (c, a)] {
                counts.entry((x.min(y), x.max(y))).or_default().push(ti);
            }
        }
        let mut b_edges: Vec<(usize, usize, usize)> = Vec::new();
        let mut b_verts_set: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
        for (&(x, y), list) in &counts {
            if let [ti] = list.as_slice() {
                b_edges.push((x, y, *ti));
                let _ = b_verts_set.insert(x);
                let _ = b_verts_set.insert(y);
            }
        }
        if b_edges.is_empty() || b_verts_set.len() < 3 {
            break;
        }
        let b_verts: Vec<usize> = b_verts_set.into_iter().collect();
        let mut tri_splits: HashMap<(usize, usize, usize), Vec<(f64, usize)>> = HashMap::new();
        for (x, y, ti) in b_edges {
            let (px, py) = (pt_at(points, x), pt_at(points, y));
            let d = py - px;
            let len = d.size();
            if len <= 1e-6 {
                continue;
            }
            let dir = d * (1.0 / len);
            let min_x = px.x.min(py.x) - dist_tol;
            let max_x = px.x.max(py.x) + dist_tol;
            let min_y = px.y.min(py.y) - dist_tol;
            let max_y = px.y.max(py.y) + dist_tol;
            let min_z = px.z.min(py.z) - dist_tol;
            let max_z = px.z.max(py.z) + dist_tol;
            let mut hits: Vec<(f64, usize)> = Vec::new();
            for &v in &b_verts {
                if v == x || v == y {
                    continue;
                }
                let pv = pt_at(points, v);
                if pv.x < min_x || pv.x > max_x || pv.y < min_y || pv.y > max_y || pv.z < min_z || pv.z > max_z {
                    continue;
                }
                let t = (pv - px).dot(dir);
                if t <= 1e-5 || t >= len - 1e-5 {
                    continue;
                }
                let proj = px + dir * t;
                if (pv - proj).size() <= dist_tol {
                    hits.push((t, v));
                }
            }
            if !hits.is_empty() {
                hits.sort_by(|a, b| a.0.total_cmp(&b.0));
                hits.dedup_by_key(|h| h.1);
                let _ = tri_splits.insert((ti, x, y), hits);
            }
        }
        if tri_splits.is_empty() {
            break;
        }
        let mut by_tri: HashMap<usize, Vec<(usize, usize, Vec<usize>)>> = HashMap::new();
        for ((ti, x, y), hits) in tri_splits {
            by_tri
                .entry(ti)
                .or_default()
                .push((x, y, hits.into_iter().map(|(_, v)| v).collect()));
        }
        let mut replaced = std::collections::BTreeSet::new();
        let mut added = Vec::new();
        for (&ti, splits) in &by_tri {
            let Some(&[a, b, c]) = tris.get(ti) else { continue };
            let _ = replaced.insert(ti);
            let edge_verts = |u: usize, v: usize| -> Vec<usize> {
                let mut res = Vec::new();
                for (sx, sy, mid) in splits {
                    if *sx == u && *sy == v {
                        res.extend(mid.iter().copied());
                        break;
                    }
                    if *sx == v && *sy == u {
                        res.extend(mid.iter().rev().copied());
                        break;
                    }
                }
                res
            };
            let m0 = edge_verts(a, b);
            let m1 = edge_verts(b, c);
            let m2 = edge_verts(c, a);
            let m0_empty = m0.is_empty();
            let m1_empty = m1.is_empty();
            let mut ring = Vec::with_capacity(3 + m0.len() + m1.len() + m2.len());
            ring.push(a);
            ring.extend(m0);
            ring.push(b);
            ring.extend(m1);
            ring.push(c);
            ring.extend(m2);
            if ring.len() >= 3 {
                let pivot = if m0_empty {
                    c
                } else if m1_empty {
                    a
                } else {
                    b
                };
                let start_idx = ring.iter().position(|&v| v == pivot).unwrap_or(0);
                let n = ring.len();
                for k in 1..n.saturating_sub(1) {
                    if let (Some(&u), Some(&v)) = (ring.get((start_idx + k) % n), ring.get((start_idx + k + 1) % n))
                        && pivot != u
                        && u != v
                        && v != pivot
                    {
                        added.push([pivot, u, v]);
                    }
                }
            }
        }
        let mut next = Vec::with_capacity(tris.len().saturating_sub(replaced.len()) + added.len());
        for (ti, &tri) in tris.iter().enumerate() {
            if !replaced.contains(&ti) {
                next.push(tri);
            }
        }
        next.extend(added);
        *tris = next;
    }
}

pub(crate) fn harmonize_winding(tris: &mut [[usize; 3]]) {
    if tris.is_empty() {
        return;
    }
    let mut edge_to_tris: HashMap<(usize, usize), Vec<(usize, bool)>> = HashMap::new();
    for (ti, &[a, b, c]) in tris.iter().enumerate() {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let key = (u.min(v), u.max(v));
            edge_to_tris.entry(key).or_default().push((ti, u < v));
        }
    }
    let mut visited = vec![false; tris.len()];
    let mut queue = std::collections::VecDeque::new();
    for start in 0..tris.len() {
        if visited.get(start).copied().unwrap_or(true) {
            continue;
        }
        if let Some(slot) = visited.get_mut(start) {
            *slot = true;
        }
        queue.push_back((start, false));
        let mut comp = vec![(start, false)];
        let mut comp_open = false;
        while let Some((ti, flip)) = queue.pop_front() {
            let Some(&[a, b, c]) = tris.get(ti) else { continue };
            let (ta, tb, tc) = if flip { (a, c, b) } else { (a, b, c) };
            for (u, v) in [(ta, tb), (tb, tc), (tc, ta)] {
                let key = (u.min(v), u.max(v));
                let dir = u < v;
                let Some(adj) = edge_to_tris.get(&key) else { continue };
                if adj.len() != 2 {
                    comp_open = true;
                    continue;
                }
                for &(nb, nb_dir) in adj {
                    if nb == ti || visited.get(nb).copied().unwrap_or(true) {
                        continue;
                    }
                    let nb_flip = nb_dir == dir;
                    if let Some(slot) = visited.get_mut(nb) {
                        *slot = true;
                    }
                    comp.push((nb, nb_flip));
                    queue.push_back((nb, nb_flip));
                }
            }
        }
        if !comp_open {
            let flipped_count = comp.iter().filter(|&&(_, flip)| flip).count();
            let invert_all = flipped_count * 2 > comp.len();
            for &(ti, flip) in &comp {
                if (flip ^ invert_all)
                    && let Some(t) = tris.get_mut(ti)
                {
                    t.swap(1, 2);
                }
            }
        }
    }
}
