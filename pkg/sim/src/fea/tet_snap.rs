use std::collections::{BTreeMap, BTreeSet};

use arc_kernel::geom::Vec3;

use crate::calculix::c3d10::Tet10Mesh;
use crate::calculix::c3d10_elem::{EDGE_PAIRS, GAUSS_POINTS, elem_grads_at};

use super::tet_mesher::{cross3, dot3, f64_to_usize_clamped, sub3, usize_to_f64};

fn add3([ax, ay, az]: [f64; 3], [bx, by, bz]: [f64; 3]) -> [f64; 3] {
    [ax + bx, ay + by, az + bz]
}

fn scale3([ax, ay, az]: [f64; 3], s: f64) -> [f64; 3] {
    [ax * s, ay * s, az * s]
}

fn dist2(a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = sub3(a, b);
    dot3(d, d)
}

fn closest_point_on_tri(p: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> [f64; 3] {
    let ab = sub3(b, a);
    let ac = sub3(c, a);
    let ap = sub3(p, a);
    let d1 = dot3(ab, ap);
    let d2 = dot3(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub3(p, b);
    let d3 = dot3(ab, bp);
    let d4 = dot3(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return add3(a, scale3(ab, v));
    }
    let cp = sub3(p, c);
    let d5 = dot3(ab, cp);
    let d6 = dot3(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return add3(a, scale3(ac, w));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return add3(b, scale3(sub3(c, b), w));
    }
    let denom = va + vb + vc;
    if denom.abs() <= 1e-30 {
        return a;
    }
    let inv = 1.0 / denom;
    let v = vb * inv;
    let w = vc * inv;
    add3(a, add3(scale3(ab, v), scale3(ac, w)))
}

pub(crate) struct SurfaceIndex {
    tris: Vec<[[f64; 3]; 3]>,
    bmin: [f64; 3],
    step: [f64; 3],
    dims: [usize; 3],
    buckets: Vec<Vec<usize>>,
}

impl SurfaceIndex {
    pub(crate) fn new(tris_vec3: &[[Vec3; 3]], bmin_v: Vec3, ext: Vec3) -> Self {
        let tris: Vec<[[f64; 3]; 3]> = tris_vec3
            .iter()
            .map(|&[a, b, c]| [[a.x, a.y, a.z], [b.x, b.y, b.z], [c.x, c.y, c.z]])
            .collect();
        let bmin = [bmin_v.x, bmin_v.y, bmin_v.z];
        let max_ext = ext.x.max(ext.y).max(ext.z).max(1e-12);
        let cap = 16_usize;
        let cap_f = usize_to_f64(cap);
        let [mut nx, mut ny, mut nz] = [
            f64_to_usize_clamped(((ext.x / max_ext) * cap_f).round(), cap).max(1),
            f64_to_usize_clamped(((ext.y / max_ext) * cap_f).round(), cap).max(1),
            f64_to_usize_clamped(((ext.z / max_ext) * cap_f).round(), cap).max(1),
        ];
        while nx.saturating_mul(ny).saturating_mul(nz) > 2048 {
            if nx >= ny && nx >= nz && nx > 1 {
                nx -= 1;
            } else if ny >= nz && ny > 1 {
                ny -= 1;
            } else if nz > 1 {
                nz -= 1;
            } else {
                break;
            }
        }
        let step = [
            ext.x.max(1e-12) / usize_to_f64(nx),
            ext.y.max(1e-12) / usize_to_f64(ny),
            ext.z.max(1e-12) / usize_to_f64(nz),
        ];
        let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); nx * ny * nz];
        for (ti, &[a, b, c]) in tris.iter().enumerate() {
            let (min_x, max_x) = (a[0].min(b[0]).min(c[0]), a[0].max(b[0]).max(c[0]));
            let (min_y, max_y) = (a[1].min(b[1]).min(c[1]), a[1].max(b[1]).max(c[1]));
            let (min_z, max_z) = (a[2].min(b[2]).min(c[2]), a[2].max(b[2]).max(c[2]));
            let ix0 = f64_to_usize_clamped((min_x - bmin[0]) / step[0], nx - 1);
            let ix1 = f64_to_usize_clamped((max_x - bmin[0]) / step[0], nx - 1);
            let iy0 = f64_to_usize_clamped((min_y - bmin[1]) / step[1], ny - 1);
            let iy1 = f64_to_usize_clamped((max_y - bmin[1]) / step[1], ny - 1);
            let iz0 = f64_to_usize_clamped((min_z - bmin[2]) / step[2], nz - 1);
            let iz1 = f64_to_usize_clamped((max_z - bmin[2]) / step[2], nz - 1);
            for iz in iz0..=iz1 {
                for iy in iy0..=iy1 {
                    for ix in ix0..=ix1 {
                        if let Some(bucket) = buckets.get_mut(ix + iy * nx + iz * nx * ny) {
                            bucket.push(ti);
                        }
                    }
                }
            }
        }
        Self { tris, bmin, step, dims: [nx, ny, nz], buckets }
    }

    pub(crate) fn closest_point(&self, p: [f64; 3], max_dist: f64) -> Option<[f64; 3]> {
        let max_d2 = max_dist * max_dist;
        let [nx, ny, nz] = self.dims;
        let mut best_d2 = max_d2;
        let mut best_pt: Option<[f64; 3]> = None;

        if self.tris.len() <= 64 {
            for &[a, b, c] in &self.tris {
                let q = closest_point_on_tri(p, a, b, c);
                let d2 = dist2(p, q);
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_pt = Some(q);
                }
            }
            return best_pt;
        }

        let ix0 = f64_to_usize_clamped((p[0] - max_dist - self.bmin[0]) / self.step[0], nx - 1);
        let ix1 = f64_to_usize_clamped((p[0] + max_dist - self.bmin[0]) / self.step[0], nx - 1);
        let iy0 = f64_to_usize_clamped((p[1] - max_dist - self.bmin[1]) / self.step[1], ny - 1);
        let iy1 = f64_to_usize_clamped((p[1] + max_dist - self.bmin[1]) / self.step[1], ny - 1);
        let iz0 = f64_to_usize_clamped((p[2] - max_dist - self.bmin[2]) / self.step[2], nz - 1);
        let iz1 = f64_to_usize_clamped((p[2] + max_dist - self.bmin[2]) / self.step[2], nz - 1);
        let mut visited_count = 0_usize;
        for iz in iz0..=iz1 {
            for iy in iy0..=iy1 {
                for ix in ix0..=ix1 {
                    if let Some(bucket) = self.buckets.get(ix + iy * nx + iz * nx * ny) {
                        for &ti in bucket {
                            visited_count += 1;
                            if let Some(&[a, b, c]) = self.tris.get(ti) {
                                let q = closest_point_on_tri(p, a, b, c);
                                let d2 = dist2(p, q);
                                if d2 < best_d2 {
                                    best_d2 = d2;
                                    best_pt = Some(q);
                                }
                            }
                        }
                    }
                }
            }
        }
        if best_pt.is_some() || visited_count > 0 {
            return best_pt;
        }
        for &[a, b, c] in &self.tris {
            let q = closest_point_on_tri(p, a, b, c);
            let d2 = dist2(p, q);
            if d2 < best_d2 {
                best_d2 = d2;
                best_pt = Some(q);
            }
        }
        best_pt
    }
}

fn tet_vol_and_quality(p0: [f64; 3], p1: [f64; 3], p2: [f64; 3], p3: [f64; 3]) -> (f64, f64) {
    let e01 = sub3(p1, p0);
    let e02 = sub3(p2, p0);
    let e03 = sub3(p3, p0);
    let det = dot3(cross3(e01, e02), e03);
    if !det.is_finite() || det <= 0.0 {
        return (det / 6.0, 0.0);
    }
    let e12 = sub3(p2, p1);
    let e13 = sub3(p3, p1);
    let e23 = sub3(p3, p2);
    let sum_e2 = dot3(e01, e01)
        + dot3(e02, e02)
        + dot3(e03, e03)
        + dot3(e12, e12)
        + dot3(e13, e13)
        + dot3(e23, e23);
    if sum_e2 <= 1e-30 {
        return (det / 6.0, 0.0);
    }
    let num = 12.0 * (3.0 * det / 6.0).cbrt().powi(2);
    let q = (num / sum_e2).clamp(0.0, 1.0);
    (det / 6.0, q)
}

fn collect_boundary_faces(tets: &[[usize; 4]]) -> (Vec<bool>, BTreeSet<(usize, usize)>, usize) {
    let mut max_node = 0_usize;
    let mut face_counts: BTreeMap<[usize; 3], usize> = BTreeMap::new();
    for &[a, b, c, d] in tets {
        max_node = max_node.max(a).max(b).max(c).max(d);
        for mut f in [[a, b, c], [a, b, d], [a, c, d], [b, c, d]] {
            f.sort_unstable();
            *face_counts.entry(f).or_insert(0) += 1;
        }
    }
    let n_nodes = if tets.is_empty() { 0 } else { max_node + 1 };
    let mut is_boundary = vec![false; n_nodes];
    let mut bnd_edges = BTreeSet::new();
    for ([a, b, c], cnt) in face_counts {
        if cnt == 1 {
            for ni in [a, b, c] {
                if let Some(slot) = is_boundary.get_mut(ni) {
                    *slot = true;
                }
            }
            let _ins_ab = bnd_edges.insert((a.min(b), a.max(b)));
            let _ins_bc = bnd_edges.insert((b.min(c), b.max(c)));
            let _ins_ac = bnd_edges.insert((a.min(c), a.max(c)));
        }
    }
    (is_boundary, bnd_edges, n_nodes)
}

struct MoveCtx<'a> {
    tets: &'a [[usize; 4]],
    incident: &'a [usize],
    orig_vols: &'a [f64],
    min_q_floor: f64,
    vol_floor_frac: f64,
}

fn try_move_node(
    ni: usize,
    old_p: [f64; 3],
    delta: [f64; 3],
    nodes: &mut [[f64; 3]],
    ctx: &MoveCtx<'_>,
) -> bool {
    for frac in [1.0_f64, 0.5, 0.25, 0.125] {
        let cand = add3(old_p, scale3(delta, frac));
        if let Some(slot) = nodes.get_mut(ni) {
            *slot = cand;
        }
        let mut ok = true;
        for &ti in ctx.incident {
            let Some(&[i0, i1, i2, i3]) = ctx.tets.get(ti) else {
                ok = false;
                break;
            };
            let (Some(&p0), Some(&p1), Some(&p2), Some(&p3)) =
                (nodes.get(i0), nodes.get(i1), nodes.get(i2), nodes.get(i3))
            else {
                ok = false;
                break;
            };
            let (v, q) = tet_vol_and_quality(p0, p1, p2, p3);
            let orig_v = ctx.orig_vols.get(ti).copied().unwrap_or(0.0);
            if !v.is_finite() || v <= orig_v * ctx.vol_floor_frac || q < ctx.min_q_floor {
                ok = false;
                break;
            }
        }
        if ok {
            return true;
        }
    }
    if let Some(slot) = nodes.get_mut(ni) {
        *slot = old_p;
    }
    false
}

pub(crate) fn snap_and_smooth_tet4(
    index: &SurfaceIndex,
    nodes: &mut [[f64; 3]],
    tets: &[[usize; 4]],
    step: [f64; 3],
) {
    let n_nodes = nodes.len();
    if n_nodes == 0 || tets.is_empty() {
        return;
    }
    let (is_boundary, _bnd_edges, _max_n) = collect_boundary_faces(tets);
    let mut node_tets: Vec<Vec<usize>> = vec![Vec::new(); n_nodes];
    let mut neighbors: Vec<Vec<usize>> = vec![Vec::new(); n_nodes];
    let mut orig_vols = Vec::with_capacity(tets.len());
    let mut min_orig_q = 1.0_f64;
    for (ti, &tet) in tets.iter().enumerate() {
        let [i0, i1, i2, i3] = tet;
        let (Some(&p0), Some(&p1), Some(&p2), Some(&p3)) =
            (nodes.get(i0), nodes.get(i1), nodes.get(i2), nodes.get(i3))
        else {
            orig_vols.push(0.0);
            continue;
        };
        let (v, q) = tet_vol_and_quality(p0, p1, p2, p3);
        orig_vols.push(v);
        if q > 0.0 && q < min_orig_q {
            min_orig_q = q;
        }
        for &ni in &tet {
            if let Some(list) = node_tets.get_mut(ni) {
                list.push(ti);
            }
            if let Some(nbrs) = neighbors.get_mut(ni) {
                for &nj in &tet {
                    if nj != ni {
                        nbrs.push(nj);
                    }
                }
            }
        }
    }
    for nbrs in &mut neighbors {
        nbrs.sort_unstable();
        nbrs.dedup();
    }

    let min_step = step[0].min(step[1]).min(step[2]);
    let max_snap = 0.45 * min_step;
    let search_r = 0.9 * step[0].max(step[1]).max(step[2]);
    let snap_q_floor = (0.30 * min_orig_q).min(0.12);
    let smooth_q_floor = (0.45 * min_orig_q).min(0.18);

    for pass in 0..2_usize {
        for ni in 0..n_nodes {
            if !is_boundary.get(ni).copied().unwrap_or(false) {
                continue;
            }
            let Some(&old_p) = nodes.get(ni) else {
                continue;
            };
            let Some(target) = index.closest_point(old_p, search_r) else {
                continue;
            };
            let mut delta = sub3(target, old_p);
            let dlen = dot3(delta, delta).sqrt();
            if dlen <= 1e-10 {
                continue;
            }
            let cap = if pass == 0 { max_snap } else { 0.48 * min_step };
            if dlen > cap {
                delta = scale3(delta, cap / dlen);
            }
            if let Some(inc) = node_tets.get(ni) {
                let ctx = MoveCtx {
                    tets,
                    incident: inc,
                    orig_vols: &orig_vols,
                    min_q_floor: snap_q_floor,
                    vol_floor_frac: 0.10,
                };
                let _moved = try_move_node(ni, old_p, delta, nodes, &ctx);
            }
        }

        let iters = if pass == 0 { 2_usize } else { 1_usize };
        for _ in 0..iters {
            for ni in 0..n_nodes {
                if is_boundary.get(ni).copied().unwrap_or(true) {
                    continue;
                }
                let (Some(&old_p), Some(nbrs), Some(inc)) =
                    (nodes.get(ni), neighbors.get(ni), node_tets.get(ni))
                else {
                    continue;
                };
                if nbrs.is_empty() {
                    continue;
                }
                let mut sum = [0.0_f64; 3];
                let mut cnt = 0_usize;
                for &nj in nbrs {
                    if let Some(&np) = nodes.get(nj) {
                        sum = add3(sum, np);
                        cnt += 1;
                    }
                }
                if cnt == 0 {
                    continue;
                }
                let avg = scale3(sum, 1.0 / usize_to_f64(cnt));
                let delta = scale3(sub3(avg, old_p), 0.5);
                if dot3(delta, delta) <= 1e-22 {
                    continue;
                }
                let ctx = MoveCtx {
                    tets,
                    incident: inc,
                    orig_vols: &orig_vols,
                    min_q_floor: smooth_q_floor,
                    vol_floor_frac: 0.15,
                };
                let _moved = try_move_node(ni, old_p, delta, nodes, &ctx);
            }
        }
    }
}

pub(crate) fn snap_tet10_boundary_midnodes(
    index: &SurfaceIndex,
    lin_tets: &[[usize; 4]],
    tet10: &mut Tet10Mesh,
    step: [f64; 3],
) {
    let (_is_bnd, bnd_edges, _max_n) = collect_boundary_faces(lin_tets);
    if bnd_edges.is_empty() {
        return;
    }
    let mut mid_tets: BTreeMap<usize, (usize, usize, Vec<usize>)> = BTreeMap::new();
    for (ti, &tet) in tet10.tets.iter().enumerate() {
        for (k, &(ea, eb)) in EDGE_PAIRS.iter().enumerate() {
            let (Some(&a), Some(&b), Some(&mid)) = (tet.get(ea), tet.get(eb), tet.get(4 + k))
            else {
                continue;
            };
            let key = (a.min(b), a.max(b));
            if !bnd_edges.contains(&key) {
                continue;
            }
            let entry = mid_tets.entry(mid).or_insert_with(|| (key.0, key.1, Vec::new()));
            entry.2.push(ti);
        }
    }
    let search_r = 0.6 * step[0].max(step[1]).max(step[2]);
    let mut lin_dets = Vec::with_capacity(tet10.tets.len());
    for &tet in &tet10.tets {
        let [i0, i1, i2, i3, ..] = tet;
        let (Some(&p0), Some(&p1), Some(&p2), Some(&p3)) = (
            tet10.nodes.get(i0),
            tet10.nodes.get(i1),
            tet10.nodes.get(i2),
            tet10.nodes.get(i3),
        ) else {
            lin_dets.push(0.0);
            continue;
        };
        let det = dot3(cross3(sub3(p1, p0), sub3(p2, p0)), sub3(p3, p0));
        lin_dets.push(det);
    }
    for (mid, (a, b, inc)) in mid_tets {
        let (Some(&old_p), Some(&pa), Some(&pb)) =
            (tet10.nodes.get(mid), tet10.nodes.get(a), tet10.nodes.get(b))
        else {
            continue;
        };
        let Some(target) = index.closest_point(old_p, search_r) else {
            continue;
        };
        let edge_len = dist2(pa, pb).sqrt();
        let max_shift = 0.25 * edge_len;
        let mut delta = sub3(target, old_p);
        let dlen = dot3(delta, delta).sqrt();
        if dlen <= 1e-10 {
            continue;
        }
        if dlen > max_shift {
            delta = scale3(delta, max_shift / dlen);
        }
        let mut accepted = false;
        for frac in [1.0_f64, 0.5, 0.25] {
            let cand = add3(old_p, scale3(delta, frac));
            if let Some(slot) = tet10.nodes.get_mut(mid) {
                *slot = cand;
            }
            let mut ok = true;
            for &ti in &inc {
                let Some(&tet) = tet10.tets.get(ti) else {
                    ok = false;
                    break;
                };
                let mut coords = [[0.0_f64; 3]; 10];
                for (dst, &ni) in coords.iter_mut().zip(tet.iter()) {
                    if let Some(&np) = tet10.nodes.get(ni) {
                        *dst = np;
                    } else {
                        ok = false;
                        break;
                    }
                }
                if !ok {
                    break;
                }
                let ref_det = lin_dets.get(ti).copied().unwrap_or(0.0);
                let floor = 0.25 * ref_det;
                for &pt in &GAUSS_POINTS {
                    match elem_grads_at(&coords, pt) {
                        Ok((det, _)) if det.is_finite() && det >= floor => {}
                        _ => {
                            ok = false;
                            break;
                        }
                    }
                }
                if !ok {
                    break;
                }
            }
            if ok {
                accepted = true;
                break;
            }
        }
        if !accepted
            && let Some(slot) = tet10.nodes.get_mut(mid)
        {
            *slot = old_p;
        }
    }
}
