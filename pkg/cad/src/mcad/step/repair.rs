use std::collections::BTreeSet;

use arc_kernel::solid::V3;

use crate::mcad::step::read_env::FastMap;
use crate::mcad::step::repair_csr::scan_edges;

fn pt_at(points: &[V3], idx1: usize) -> V3 {
    points.get(idx1.saturating_sub(1)).copied().unwrap_or_default()
}

fn floor_cell_i64(x: f64, inv_cell: f64) -> i64 {
    let v = (x * inv_cell).floor();
    if !v.is_finite() {
        return 0;
    }
    let c = v.clamp(-1.0e12, 1.0e12);
    let abs = c.abs();
    if abs < 1.0 {
        return 0;
    }
    let bits = abs.to_bits();
    let exp = ((bits >> 52) & 0x7ff).saturating_sub(1023);
    let mant = (bits & ((1_u64 << 52) - 1)) | (1_u64 << 52);
    let mag = if exp >= 52 {
        mant.checked_shl(u32::try_from(exp - 52).unwrap_or(0)).unwrap_or(0)
    } else {
        mant >> u32::try_from(52 - exp).unwrap_or(0)
    };
    let i = i64::try_from(mag).unwrap_or(0);
    if c < 0.0 { -i } else { i }
}

pub(crate) fn weld_open_vertices(
    tris: &mut Vec<[usize; 3]>,
    points: &[V3],
    open_edges: &[(usize, usize, bool, usize)],
) -> bool {
    if tris.is_empty() || open_edges.is_empty() {
        return false;
    }
    let mut open_set: BTreeSet<usize> = BTreeSet::new();
    let (mut bmin, mut bmax) = (
        V3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
        V3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
    );
    for &(x, y, _, _) in open_edges {
        let _ = open_set.insert(x);
        let _ = open_set.insert(y);
    }
    for &[a, b, c] in tris.iter() {
        for v in [a, b, c] {
            let p = pt_at(points, v);
            bmin = V3::new(bmin.x.min(p.x), bmin.y.min(p.y), bmin.z.min(p.z));
            bmax = V3::new(bmax.x.max(p.x), bmax.y.max(p.y), bmax.z.max(p.z));
        }
    }
    let tol = ((bmax - bmin).size() * 1e-5).clamp(1e-5, 5e-3);
    let tol2 = tol * tol;
    if open_set.len() < 2 {
        return false;
    }
    let verts: Vec<usize> = open_set.into_iter().collect();
    let inv_cell = 1.0 / tol;
    let cell_of = |p: V3| {
        (
            floor_cell_i64(p.x, inv_cell),
            floor_cell_i64(p.y, inv_cell),
            floor_cell_i64(p.z, inv_cell),
        )
    };
    let mut grid: FastMap<(i64, i64, i64), Vec<usize>> = FastMap::default();
    grid.reserve(verts.len());
    for &vi in &verts {
        grid.entry(cell_of(pt_at(points, vi))).or_default().push(vi);
    }
    let mut remap: FastMap<usize, usize> = FastMap::default();
    for &vi in &verts {
        if remap.contains_key(&vi) {
            continue;
        }
        let pi = pt_at(points, vi);
        let (cx, cy, cz) = cell_of(pi);
        for dx in -1_i64..=1 {
            for dy in -1_i64..=1 {
                for dz in -1_i64..=1 {
                    let Some(bucket) = grid.get(&(cx + dx, cy + dy, cz + dz)) else {
                        continue;
                    };
                    for &vj in bucket {
                        if vj <= vi || remap.contains_key(&vj) {
                            continue;
                        }
                        let d = pt_at(points, vj) - pi;
                        if d.dot(d) <= tol2 {
                            let _ = remap.insert(vj, vi);
                        }
                    }
                }
            }
        }
    }
    if remap.is_empty() {
        return false;
    }
    tris.retain_mut(|t| {
        for slot in t.iter_mut() {
            if let Some(&to) = remap.get(slot) {
                *slot = to;
            }
        }
        t[0] != t[1] && t[1] != t[2] && t[2] != t[0]
    });
    true
}

pub(crate) fn split_t_junctions(
    tris: &mut Vec<[usize; 3]>,
    points: &[V3],
    initial_open: &[(usize, usize, bool, usize)],
) -> bool {
    let mut changed = false;
    let mut refreshed_open: Vec<(usize, usize, bool, usize)>;
    for (pass, dist_tol) in [1e-3_f64, 5e-3_f64].into_iter().enumerate() {
        let open_slice = if pass == 0 {
            initial_open
        } else {
            refreshed_open = scan_edges(tris, false).open_edges;
            &refreshed_open
        };
        let mut b_edges: Vec<(usize, usize, usize)> = Vec::with_capacity(open_slice.len());
        let mut b_verts_set: BTreeSet<usize> = BTreeSet::new();
        for &(x, y, _, ti) in open_slice {
            b_edges.push((x, y, ti));
            let _ = b_verts_set.insert(x);
            let _ = b_verts_set.insert(y);
        }
        if b_edges.is_empty() || b_verts_set.len() < 3 {
            break;
        }
        let b_verts: Vec<usize> = b_verts_set.into_iter().collect();
        let (mut gmin, mut gmax) = (
            V3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
            V3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
        );
        for &v in &b_verts {
            let p = pt_at(points, v);
            gmin = V3::new(gmin.x.min(p.x), gmin.y.min(p.y), gmin.z.min(p.z));
            gmax = V3::new(gmax.x.max(p.x), gmax.y.max(p.y), gmax.z.max(p.z));
        }
        let gcell = ((gmax - gmin).size() / 48.0).max(dist_tol * 4.0);
        let inv_gc = 1.0 / gcell;
        let use_grid = b_verts.len() > 64;
        let mut vgrid: FastMap<(i64, i64, i64), Vec<usize>> = FastMap::default();
        if use_grid {
            vgrid.reserve(b_verts.len());
            for &v in &b_verts {
                let p = pt_at(points, v);
                let key = (
                    floor_cell_i64(p.x, inv_gc),
                    floor_cell_i64(p.y, inv_gc),
                    floor_cell_i64(p.z, inv_gc),
                );
                vgrid.entry(key).or_default().push(v);
            }
        }
        let mut tri_splits: FastMap<(usize, usize, usize), Vec<(f64, usize)>> = FastMap::default();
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
            let mut check_v = |v: usize| {
                if v == x || v == y {
                    return;
                }
                let pv = pt_at(points, v);
                if pv.x < min_x || pv.x > max_x || pv.y < min_y || pv.y > max_y || pv.z < min_z || pv.z > max_z {
                    return;
                }
                let t = (pv - px).dot(dir);
                if t <= 1e-5 || t >= len - 1e-5 {
                    return;
                }
                if (pv - (px + dir * t)).size() <= dist_tol {
                    hits.push((t, v));
                }
            };
            if use_grid {
                let cx0 = floor_cell_i64(min_x, inv_gc);
                let cx1 = floor_cell_i64(max_x, inv_gc);
                let cy0 = floor_cell_i64(min_y, inv_gc);
                let cy1 = floor_cell_i64(max_y, inv_gc);
                let cz0 = floor_cell_i64(min_z, inv_gc);
                let cz1 = floor_cell_i64(max_z, inv_gc);
                let span = (cx1 - cx0 + 1).saturating_mul(cy1 - cy0 + 1).saturating_mul(cz1 - cz0 + 1);
                if span <= 1024 {
                    for cx in cx0..=cx1 {
                        for cy in cy0..=cy1 {
                            for cz in cz0..=cz1 {
                                if let Some(bucket) = vgrid.get(&(cx, cy, cz)) {
                                    for &v in bucket {
                                        check_v(v);
                                    }
                                }
                            }
                        }
                    }
                } else {
                    for &v in &b_verts {
                        check_v(v);
                    }
                }
            } else {
                for &v in &b_verts {
                    check_v(v);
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
        let mut by_tri: FastMap<usize, Vec<(usize, usize, Vec<usize>)>> = FastMap::default();
        for ((ti, x, y), hits) in tri_splits {
            by_tri
                .entry(ti)
                .or_default()
                .push((x, y, hits.into_iter().map(|(_, v)| v).collect()));
        }
        changed = true;
        let mut replaced = BTreeSet::new();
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
            let pivot = if m0.is_empty() { c } else if m1.is_empty() { a } else { b };
            let mut ring = Vec::with_capacity(3 + m0.len() + m1.len() + m2.len());
            ring.push(a);
            ring.extend(m0);
            ring.push(b);
            ring.extend(m1);
            ring.push(c);
            ring.extend(m2);
            if ring.len() >= 3 {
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
    changed
}

