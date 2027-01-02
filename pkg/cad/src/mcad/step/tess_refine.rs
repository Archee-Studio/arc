use std::f64::consts::{PI, TAU};

use arc_kernel::mesh::Surface;
use arc_kernel::solid::V3;

use crate::mcad::step::read_env::{FastMap, Pool};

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

fn split_tri_by_mids([a, b, c]: [usize; 3], mids: [Option<usize>; 3], out: &mut Vec<[usize; 3]>) {
    match mids {
        [None, None, None] => out.push([a, b, c]),
        [Some(m0), None, None] => { out.push([a, m0, c]); out.push([m0, b, c]); }
        [None, Some(m1), None] => { out.push([a, b, m1]); out.push([a, m1, c]); }
        [None, None, Some(m2)] => { out.push([a, b, m2]); out.push([m2, b, c]); }
        [Some(m0), Some(m1), None] => { out.push([a, m0, c]); out.push([m0, b, m1]); out.push([m0, m1, c]); }
        [None, Some(m1), Some(m2)] => { out.push([a, b, m1]); out.push([m2, m1, c]); out.push([a, m1, m2]); }
        [Some(m0), None, Some(m2)] => { out.push([a, m0, m2]); out.push([m0, b, c]); out.push([m2, m0, c]); }
        [Some(m0), Some(m1), Some(m2)] => { out.push([a, m0, m2]); out.push([m0, b, m1]); out.push([m2, m1, c]); out.push([m0, m1, m2]); }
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

#[derive(Clone, Copy)]
pub(crate) enum BandWrap {
    None,
    U,
    V,
}

fn wrap_pi(mut r: f64) -> f64 {
    while r > PI { r -= TAU; }
    while r < -PI { r += TAU; }
    r
}

pub(crate) fn refine_band_tris(
    mut tris: Vec<[usize; 3]>,
    ids: &mut Vec<usize>,
    uvs: &mut Vec<(f64, f64)>,
    surface: Surface,
    points: &mut Vec<V3>,
    wrap: BandWrap,
) -> Vec<[usize; 3]> {
    let max_du = 0.125_f64;
    let max_dv = match surface {
        Surface::Torus { .. } => 0.125_f64,
        _ => f64::INFINITY,
    };
    let max_tris = 8_192_usize;
    for _ in 0..5 {
        if tris.len() >= max_tris {
            break;
        }
        let mut counts: FastMap<(usize, usize), u8> = FastMap::default();
        counts.reserve(tris.len().saturating_mul(2));
        for &[a, b, c] in &tris {
            for (x, y) in [(a, b), (b, c), (c, a)] {
                let entry = counts.entry((x.min(y), x.max(y))).or_insert(0);
                *entry = entry.saturating_add(1);
            }
        }
        let mut mids: FastMap<(usize, usize), usize> = FastMap::default();
        for (&(x, y), &cnt) in &counts {
            if cnt != 2 {
                continue;
            }
            let (Some(&ux), Some(&uy)) = (uvs.get(x), uvs.get(y)) else { continue; };
            let du = if matches!(wrap, BandWrap::U) {
                wrap_pi(uy.0 - ux.0)
            } else {
                uy.0 - ux.0
            };
            let dv = if matches!(wrap, BandWrap::V)
                || (matches!(wrap, BandWrap::None) && matches!(surface, Surface::Torus { .. }))
            {
                wrap_pi(uy.1 - ux.1)
            } else {
                uy.1 - ux.1
            };
            if du.abs() <= max_du && dv.abs() <= max_dv { continue; }
            let (mu, mv) = (ux.0 + du * 0.5, ux.1 + dv * 0.5);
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
    stereo: Option<(V3, V3, V3)>,
) -> Vec<[usize; 3]> {
    let max_len = radius * 0.10;
    let to_stereo = |p: V3, mean: V3, u: V3, v: V3| -> (f64, f64) {
        let n = (p - at).unit();
        let d = (1.0 + n.dot(mean)).max(1e-3);
        (n.dot(u) / d, n.dot(v) / d)
    };
    let from_stereo = |sx: f64, sy: f64, mean: V3, u: V3, v: V3| -> V3 {
        let r2 = sx * sx + sy * sy;
        let inv = 1.0 / (1.0 + r2);
        let n = (mean * (1.0 - r2) + u * (2.0 * sx) + v * (2.0 * sy)) * inv;
        at + n.unit() * radius
    };
    let max_tris = 12_288_usize;
    for _ in 0..5 {
        if tris.len() >= max_tris {
            break;
        }
        let mut counts: FastMap<(usize, usize), u8> = FastMap::default();
        counts.reserve(tris.len().saturating_mul(2));
        for &[a, b, c] in &tris {
            for (x, y) in [(a, b), (b, c), (c, a)] {
                let entry = counts.entry((x.min(y), x.max(y))).or_insert(0);
                *entry = entry.saturating_add(1);
            }
        }
        let mut mids: FastMap<(usize, usize), usize> = FastMap::default();
        for (&(x, y), &cnt) in &counts {
            if cnt != 2 {
                continue;
            }
            let (px, py) = (pt_at(points, x), pt_at(points, y));
            if (py - px).size() <= max_len {
                continue;
            }
            let np = if let Some((mean, u, v)) = stereo {
                let (ax, ay) = to_stereo(px, mean, u, v);
                let (bx, by) = to_stereo(py, mean, u, v);
                from_stereo((ax + bx) * 0.5, (ay + by) * 0.5, mean, u, v)
            } else {
                let dir = ((px + py) * 0.5) - at;
                if dir.size() <= EPS { continue; }
                at + dir.unit() * radius
            };
            let new_id = points.len() + 1;
            points.push(np);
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

pub(crate) fn zip_open_band(ids: &[usize], uvs: &[(f64, f64)]) -> Option<Vec<[usize; 3]>> {
    if ids.len() < 4 || ids.len() != uvs.len() { return None; }
    let (mut umin, mut umax, mut vmin, mut vmax) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for &(u, v) in uvs { umin = umin.min(u); umax = umax.max(u); vmin = vmin.min(v); vmax = vmax.max(v); }
    let (du, dv) = (umax - umin, vmax - vmin);
    if du <= 1e-6 || dv <= 1e-6 { return None; }
    let (tu, tv) = (du * 2e-3, dv * 2e-3);
    let (mut lo, mut hi, mut lf, mut rt) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (k, (&id, &(u, v))) in ids.iter().zip(uvs).enumerate() {
        if (v - vmin).abs() <= tv { lo.push((u, v, k, id)); }
        else if (v - vmax).abs() <= tv { hi.push((u, v, k, id)); }
        else if (u - umin).abs() <= tu { lf.push((u, v, k, id)); }
        else if (u - umax).abs() <= tu { rt.push((u, v, k, id)); }
        else { return None; }
    }
    lo.sort_by(|a, b| a.0.total_cmp(&b.0)); lo.dedup_by_key(|x| x.3);
    hi.sort_by(|a, b| a.0.total_cmp(&b.0)); hi.dedup_by_key(|x| x.3);
    lf.sort_by(|a, b| a.1.total_cmp(&b.1)); lf.dedup_by_key(|x| x.3);
    rt.sort_by(|a, b| a.1.total_cmp(&b.1)); rt.dedup_by_key(|x| x.3);
    let (na, nb) = (lo.len(), hi.len());
    if na < 2 || nb < 2 { return None; }
    let (l0, h0, ll, hl) = (lo.first()?.2, hi.first()?.2, lo.last()?.2, hi.last()?.2);
    let mut tris = Vec::with_capacity(na + nb + lf.len() + rt.len());
    let (mut i, mut j) = (0_usize, 0_usize);
    while i + 1 < na || j + 1 < nb {
        let (va, vb) = (lo.get(i)?.2, hi.get(j)?.2);
        let nx_a = lo.get(i + 1).map_or(f64::INFINITY, |x| x.0);
        let nx_b = hi.get(j + 1).map_or(f64::INFINITY, |x| x.0);
        if nx_a <= nx_b && i + 1 < na { tris.push([va, lo.get(i + 1)?.2, vb]); i += 1; }
        else if j + 1 < nb { tris.push([va, hi.get(j + 1)?.2, vb]); j += 1; }
        else { break; }
    }
    let mut split_edge = |p: usize, q: usize, mid: &[(f64, f64, usize, usize)]| {
        if mid.is_empty() { return; }
        let mut out = Vec::with_capacity(tris.len() + mid.len());
        for &[a, b, c] in &tris {
            let hit = if (a == p && b == q) || (a == q && b == p) { Some((a, b, c)) }
            else if (b == p && c == q) || (b == q && c == p) { Some((b, c, a)) }
            else if (c == p && a == q) || (c == q && a == p) { Some((c, a, b)) }
            else { None };
            let Some((e0, e1, opp)) = hit else { out.push([a, b, c]); continue; };
            let mut chain = Vec::with_capacity(mid.len() + 2);
            chain.push(e0);
            if e0 == p { chain.extend(mid.iter().map(|x| x.2)); } else { chain.extend(mid.iter().rev().map(|x| x.2)); }
            chain.push(e1);
            for w in chain.windows(2) { if let [x, y] = *w { out.push([x, y, opp]); } }
        }
        tris = out;
    };
    split_edge(l0, h0, &lf); split_edge(ll, hl, &rt);
    tris.retain(|&[a, b, c]| a != b && b != c && c != a);
    (!tris.is_empty()).then_some(tris)
}

pub(crate) fn restore_collinear(tris: &mut Vec<[usize; 3]>, n_verts: usize, spans: &[(usize, usize)]) {
    let mut used = vec![false; n_verts];
    for &[a, b, c] in tris.iter() {
        for v in [a, b, c] {
            if let Some(s) = used.get_mut(v) { *s = true; }
        }
    }
    let mut pending: Vec<(usize, usize, Vec<usize>)> = Vec::new();
    for &(start, len) in spans {
        if len < 3 { continue; }
        let present: Vec<usize> = (0..len).filter(|&o| used.get(start + o).copied().unwrap_or(false)).collect();
        if present.len() == len || present.len() < 2 { continue; }
        for i in 0..present.len() {
            let (Some(&oa), Some(&ob)) = (present.get(i), present.get((i + 1) % present.len())) else { continue };
            let mut mid = Vec::new();
            let mut cur = (oa + 1) % len;
            while cur != ob {
                mid.push(start + cur);
                cur = (cur + 1) % len;
            }
            if !mid.is_empty() {
                pending.push((start + oa, start + ob, mid));
            }
        }
    }
    for (p, q, mid) in pending {
        let mut out = Vec::with_capacity(tris.len() + mid.len());
        let mut done = false;
        for &[a, b, c] in tris.iter() {
            let hit = if done { None }
                else if (a == p && b == q) || (a == q && b == p) { Some((a, b, c)) }
                else if (b == p && c == q) || (b == q && c == p) { Some((b, c, a)) }
                else if (c == p && a == q) || (c == q && a == p) { Some((c, a, b)) }
                else { None };
            let Some((e0, e1, opp)) = hit else { out.push([a, b, c]); continue; };
            done = true;
            let mut chain = Vec::with_capacity(mid.len() + 2);
            chain.push(e0);
            if e0 == p { chain.extend(mid.iter().copied()); } else { chain.extend(mid.iter().rev().copied()); }
            chain.push(e1);
            for w in chain.windows(2) {
                if let [x, y] = *w && x != y && y != opp && opp != x {
                    out.push([x, y, opp]);
                }
            }
        }
        *tris = out;
    }
}
