use std::collections::{HashMap, HashSet};

use crate::solid::V3;

use crate::mesh::solid::skin::Skin;
use crate::mesh::solid::surface::Surface;

const CRUMB: f64 = 1e-3;
const FOLD_DOT: f64 = 0.9999;
const PEEL_QUANT: f64 = 1e-5;
const VOID_SHARE: f64 = 1e-6;

type Key = [u64; 3];
type EdgeKey = (usize, usize);

fn radial(p: V3, at: V3, axis: V3) -> (f64, V3, f64) {
    let from = p - at;
    let along = from.dot(axis);
    let out = from - axis * along;
    (along, out.unit(), out.size())
}

impl Surface {
    #[must_use]
    pub fn off(&self, p: V3) -> (f64, V3) {
        match *self {
            Self::Plane { at, normal } => ((p - at).dot(normal), normal),
            Self::Cylinder { at, axis, radius } => {
                let (_, out, size) = radial(p, at, axis);
                (size - radius, out)
            }
            Self::Cone {
                at,
                axis,
                radius,
                slope,
            } => {
                let (along, out, size) = radial(p, at, axis);
                let tilt = slope.hypot(1.0);
                let gap = size - slope.mul_add(along, radius);
                (gap / tilt, (out - axis * slope) * (1.0 / tilt))
            }
            Self::Sphere { at, radius } => {
                let from = p - at;
                (from.size() - radius, from.unit())
            }
            Self::Torus {
                at,
                axis,
                major,
                minor,
            } => {
                let (_, out, _) = radial(p, at, axis);
                let from = p - (at + out * major);
                (from.size() - minor, from.unit())
            }
        }
    }
}

#[must_use]
pub(crate) fn settle(start: V3, on: &[Surface]) -> V3 {
    let err = |p: V3| on.iter().fold(0.0_f64, |w, s| w.max(s.off(p).0.abs()));
    let (mut p, mut best, mut best_e, mut stale) = (start, start, err(start), 0_u8);
    for _ in 0..400 {
        let (mut q, mut worst) = (p, 0.0_f64);
        for s in on { let (g, w) = s.off(q); worst = worst.max(g.abs()); q = q - w * g; }
        let qe = err(q);
        if qe.is_finite() && qe < best_e && (q - start).size() < 2.0 { (best, best_e, stale) = (q, qe, 0); } else { stale = stale.saturating_add(1); }
        p = q;
        if worst < 1e-10 || qe < 1e-10 || stale > 24 { break; }
    }
    if best_e < 1e-6 || (best - start).size() < 0.5 { best } else { start }
}

fn root(links: &mut [usize], mut at: usize) -> usize {
    while let Some(up) = links.get(at).copied().filter(|up| *up != at) {
        let over = links.get(up).copied().unwrap_or(up);
        if let Some(slot) = links.get_mut(at) {
            *slot = over;
        }
        at = over;
    }
    at
}

fn unite(links: &mut [usize], a: usize, b: usize) {
    let (from, to) = (root(links, a), root(links, b));
    if from != to
        && let Some(slot) = links.get_mut(from)
    {
        *slot = to;
    }
}

fn quant(p: V3, step: f64) -> Key {
    [p.x, p.y, p.z].map(|v| ((v / step).round() + 0.0).to_bits())
}

fn edge_key(a: usize, b: usize) -> EdgeKey {
    if a < b { (a, b) } else { (b, a) }
}

fn tri_edges([a, b, c]: [usize; 3]) -> [(usize, usize); 3] {
    [(a, b), (b, c), (c, a)]
}

fn point_at(points: &[V3], index: usize) -> V3 {
    points.get(index).copied().unwrap_or_default()
}

fn normal_of(points: &[V3], [a, b, c]: [usize; 3]) -> Option<V3> {
    let raw = (point_at(points, b) - point_at(points, a))
        .cross(point_at(points, c) - point_at(points, a));
    let len = raw.size();
    (len.is_finite() && len > 1e-15).then(|| raw * (1.0 / len))
}

fn edge_map(faces: &[[usize; 3]]) -> HashMap<EdgeKey, Vec<usize>> {
    let mut map: HashMap<EdgeKey, Vec<usize>> = HashMap::with_capacity(faces.len() * 3 / 2);
    for (ti, &tri) in faces.iter().enumerate() {
        for (u, v) in tri_edges(tri) {
            map.entry(edge_key(u, v)).or_default().push(ti);
        }
    }
    map
}

fn drop_flagged(skin: &mut Skin, keep: &[bool]) {
    let mut flags = keep.iter().copied();
    skin.faces.retain(|_| flags.next().unwrap_or(true));
    let mut flags = keep.iter().copied();
    skin.on.retain(|_| flags.next().unwrap_or(true));
}

fn remap_and_drop_degen(skin: &mut Skin, links: &mut [usize], dead: &[bool]) {
    let mut keep = Vec::with_capacity(skin.faces.len());
    for (ti, face) in skin.faces.iter_mut().enumerate() {
        for corner in face.iter_mut() {
            *corner = root(links, *corner);
        }
        let is_dead = dead.get(ti).copied().unwrap_or(false);
        let [a, b, c] = *face;
        keep.push(!is_dead && a != b && b != c && c != a);
    }
    drop_flagged(skin, &keep);
}

fn has_edge(tri: [usize; 3], k: EdgeKey) -> bool {
    tri_edges(tri).iter().any(|&(u, v)| edge_key(u, v) == k)
}

fn other_corner(tri: [usize; 3], k: EdgeKey) -> Option<usize> {
    tri.into_iter().find(|&v| v != k.0 && v != k.1)
}

fn same_set(a: [usize; 3], b: [usize; 3]) -> bool {
    let mut sa = a;
    let mut sb = b;
    sa.sort_unstable();
    sb.sort_unstable();
    sa == sb
}

fn peel_pancakes(skin: &mut Skin, plane_tol: f64) -> usize {
    let edges = edge_map(&skin.faces);
    let normals: Vec<Option<V3>> = skin.faces.iter().map(|&t| normal_of(&skin.points, t)).collect();
    let mut dead = vec![false; skin.faces.len()];
    let mut links: Vec<usize> = (0..skin.points.len()).collect();
    let mut peeled = 0_usize;
    let mut stack = Vec::new();
    let mut comp = HashSet::new();
    let mut balance: HashMap<(Key, Key), i64> = HashMap::new();
    let mut by_key: HashMap<Key, usize> = HashMap::new();
    for (&shared, list) in &edges {
        let [t1, t2] = list.as_slice() else {
            continue;
        };
        let (t1, t2) = (*t1, *t2);
        if dead.get(t1).copied().unwrap_or(true) || dead.get(t2).copied().unwrap_or(true) {
            continue;
        }
        let (Some(n1), Some(n2)) = (
            normals.get(t1).copied().flatten(),
            normals.get(t2).copied().flatten(),
        ) else {
            continue;
        };
        if n1.dot(n2) > -FOLD_DOT {
            continue;
        }
        let p0 = point_at(&skin.points, shared.0);
        stack.clear();
        comp.clear();
        stack.push(t1);
        while let Some(cur) = stack.pop() {
            if comp.contains(&cur) || dead.get(cur).copied().unwrap_or(true) {
                continue;
            }
            let Some(nc) = normals.get(cur).copied().flatten() else {
                continue;
            };
            if nc.dot(n1).abs() < FOLD_DOT {
                continue;
            }
            let Some(&tri) = skin.faces.get(cur) else {
                continue;
            };
            if tri
                .iter()
                .any(|&v| (point_at(&skin.points, v) - p0).dot(n1).abs() > plane_tol)
            {
                continue;
            }
            let _added = comp.insert(cur);
            for (u, v) in tri_edges(tri) {
                if let Some(nbrs) = edges.get(&edge_key(u, v)) {
                    for &nb in nbrs {
                        if !comp.contains(&nb) && !dead.get(nb).copied().unwrap_or(true) {
                            stack.push(nb);
                        }
                    }
                }
            }
        }
        let has_plus = comp
            .iter()
            .any(|&ti| normals.get(ti).copied().flatten().is_some_and(|n| n.dot(n1) > 0.0));
        let has_minus = comp
            .iter()
            .any(|&ti| normals.get(ti).copied().flatten().is_some_and(|n| n.dot(n1) < 0.0));
        if !has_plus || !has_minus {
            continue;
        }
        balance.clear();
        for &ti in &comp {
            let Some(&tri) = skin.faces.get(ti) else {
                continue;
            };
            for (u, v) in tri_edges(tri) {
                let cu = quant(point_at(&skin.points, u), PEEL_QUANT);
                let cv = quant(point_at(&skin.points, v), PEEL_QUANT);
                if cu == cv {
                    continue;
                }
                *balance.entry((cu, cv)).or_insert(0) += 1;
                *balance.entry((cv, cu)).or_insert(0) -= 1;
            }
        }
        if balance.values().any(|&v| v != 0) {
            continue;
        }
        by_key.clear();
        for &ti in &comp {
            if let Some(slot) = dead.get_mut(ti) {
                *slot = true;
            }
            let Some(&tri) = skin.faces.get(ti) else {
                continue;
            };
            for v in tri {
                let k = quant(point_at(&skin.points, v), PEEL_QUANT);
                if let Some(&prev) = by_key.get(&k) {
                    unite(&mut links, v, prev);
                } else {
                    by_key.insert(k, v);
                }
            }
        }
        peeled += comp.len();
    }
    if peeled > 0 {
        remap_and_drop_degen(skin, &mut links, &dead);
    }
    peeled
}

fn aligned(points: &[V3], tri: [usize; 3], nref: V3) -> bool {
    normal_of(points, tri).is_some_and(|n| n.dot(nref) > FOLD_DOT)
}

struct FlipCtx<'a> {
    points: &'a [V3],
    normals: &'a [Option<V3>],
    edges: &'a HashMap<EdgeKey, Vec<usize>>,
}

fn try_flip_cancel(
    faces: &mut [[usize; 3]],
    ctx: &FlipCtx<'_>,
    dead: &mut [bool],
    dirty: &mut [bool],
    ta: usize,
    tb: usize,
    shared: EdgeKey,
) -> bool {
    let (Some(&fa), Some(&fb), Some(na)) = (
        faces.get(ta),
        faces.get(tb),
        ctx.normals.get(ta).copied().flatten(),
    ) else {
        return false;
    };
    let Some(target) = other_corner(fb, shared) else {
        return false;
    };
    for (e0, e1) in tri_edges(fa) {
        let ek = edge_key(e0, e1);
        if ek == shared {
            continue;
        }
        let Some(nbrs) = ctx.edges.get(&ek) else {
            continue;
        };
        let mut tc_opt = None;
        let mut ok = true;
        for &nb in nbrs {
            if nb == ta
                || dead.get(nb).copied().unwrap_or(true)
                || dirty.get(nb).copied().unwrap_or(true)
            {
                continue;
            }
            if tc_opt.is_some() {
                ok = false;
                break;
            }
            tc_opt = Some(nb);
        }
        let Some(tc) = tc_opt.filter(|&c| ok && c != tb) else {
            continue;
        };
        let (Some(&fc), Some(nc)) = (faces.get(tc), ctx.normals.get(tc).copied().flatten()) else {
            continue;
        };
        if nc.dot(na) < FOLD_DOT || other_corner(fc, ek) != Some(target) {
            continue;
        }
        let Some(va) = other_corner(fa, ek) else {
            continue;
        };
        let f1 = [e0, target, va];
        let f2 = [e1, va, target];
        if !aligned(ctx.points, f1, na) || !aligned(ctx.points, f2, na) {
            continue;
        }
        let surv = if same_set(f2, fb) {
            f1
        } else if same_set(f1, fb) {
            f2
        } else {
            continue;
        };
        if let Some(slot) = faces.get_mut(ta) {
            *slot = surv;
        }
        if let Some(slot) = dirty.get_mut(ta) {
            *slot = true;
        }
        if let Some(slot) = dead.get_mut(tc) {
            *slot = true;
        }
        if let Some(slot) = dead.get_mut(tb) {
            *slot = true;
        }
        return true;
    }
    false
}

fn flip_and_cancel(skin: &mut Skin) -> usize {
    let mut total = 0_usize;
    for _ in 0..8 {
        let edges = edge_map(&skin.faces);
        let normals: Vec<Option<V3>> =
            skin.faces.iter().map(|&t| normal_of(&skin.points, t)).collect();
        let ctx = FlipCtx {
            points: &skin.points,
            normals: &normals,
            edges: &edges,
        };
        let mut dead = vec![false; skin.faces.len()];
        let mut dirty = vec![false; skin.faces.len()];
        let mut changed = 0_usize;
        for (&shared, list) in &edges {
            let [t1, t2] = list.as_slice() else {
                continue;
            };
            let (t1, t2) = (*t1, *t2);
            let skip = |i: usize| {
                dead.get(i).copied().unwrap_or(true) || dirty.get(i).copied().unwrap_or(true)
            };
            if skip(t1) || skip(t2) {
                continue;
            }
            let (Some(n1), Some(n2)) = (
                normals.get(t1).copied().flatten(),
                normals.get(t2).copied().flatten(),
            ) else {
                continue;
            };
            if n1.dot(n2) > -FOLD_DOT {
                continue;
            }
            let (Some(&f1), Some(&f2)) = (skin.faces.get(t1), skin.faces.get(t2)) else {
                continue;
            };
            if same_set(f1, f2) {
                if let Some(slot) = dead.get_mut(t1) {
                    *slot = true;
                }
                if let Some(slot) = dead.get_mut(t2) {
                    *slot = true;
                }
                changed += 1;
                continue;
            }
            if !has_edge(f1, shared) || !has_edge(f2, shared) {
                continue;
            }
            if try_flip_cancel(&mut skin.faces, &ctx, &mut dead, &mut dirty, t1, t2, shared)
                || try_flip_cancel(&mut skin.faces, &ctx, &mut dead, &mut dirty, t2, t1, shared)
            {
                changed += 1;
            }
        }
        if changed == 0 {
            break;
        }
        let keep: Vec<bool> = dead.into_iter().map(|d| !d).collect();
        drop_flagged(skin, &keep);
        total += changed;
    }
    total
}

fn weld_folded_twins(skin: &mut Skin, tol: f64) -> usize {
    let edges = edge_map(&skin.faces);
    let normals: Vec<Option<V3>> = skin.faces.iter().map(|&t| normal_of(&skin.points, t)).collect();
    let mut dead = vec![false; skin.faces.len()];
    let mut links: Vec<usize> = (0..skin.points.len()).collect();
    let mut welded = 0_usize;
    for (&shared, list) in &edges {
        let [t1, t2] = list.as_slice() else {
            continue;
        };
        let (t1, t2) = (*t1, *t2);
        if dead.get(t1).copied().unwrap_or(true) || dead.get(t2).copied().unwrap_or(true) {
            continue;
        }
        let (Some(n1), Some(n2)) = (
            normals.get(t1).copied().flatten(),
            normals.get(t2).copied().flatten(),
        ) else {
            continue;
        };
        if n1.dot(n2) > -FOLD_DOT {
            continue;
        }
        let (Some(&f1), Some(&f2)) = (skin.faces.get(t1), skin.faces.get(t2)) else {
            continue;
        };
        let (Some(o1), Some(o2)) = (other_corner(f1, shared), other_corner(f2, shared)) else {
            continue;
        };
        if (point_at(&skin.points, o1) - point_at(&skin.points, o2)).size() > tol {
            continue;
        }
        unite(&mut links, o1, o2);
        if let Some(slot) = dead.get_mut(t1) {
            *slot = true;
        }
        if let Some(slot) = dead.get_mut(t2) {
            *slot = true;
        }
        welded += 1;
    }
    if welded > 0 {
        remap_and_drop_degen(skin, &mut links, &dead);
    }
    welded
}

fn bad_edge_count(faces: &[[usize; 3]]) -> usize {
    let mut counts: HashMap<EdgeKey, (usize, usize)> = HashMap::with_capacity(faces.len() * 3 / 2);
    for &tri in faces {
        for (u, v) in tri_edges(tri) {
            let (k, fwd) = if u < v { ((u, v), true) } else { ((v, u), false) };
            let entry = counts.entry(k).or_insert((0, 0));
            if fwd {
                entry.0 += 1;
            } else {
                entry.1 += 1;
            }
        }
    }
    counts.values().filter(|&&(f, b)| f != 1 || b != 1).count()
}

fn run_guarded(skin: &mut Skin, base_bad: usize, pass: impl FnOnce(&mut Skin) -> usize) -> usize {
    let saved = skin.clone();
    let changed = pass(skin);
    if changed > 0 && bad_edge_count(&skin.faces) > base_bad {
        *skin = saved;
        return 0;
    }
    changed
}

pub(crate) fn clean_coplanar(skin: &mut Skin, sag: f64) {
    let plane_tol = (sag * 1e-2).max(1e-5);
    let twin_tol = (sag * 0.2).clamp(1e-5, 0.01);
    for _ in 0..4 {
        let base_bad = bad_edge_count(&skin.faces);
        let changed = run_guarded(skin, base_bad, |s| peel_pancakes(s, plane_tol))
            + run_guarded(skin, base_bad, flip_and_cancel)
            + run_guarded(skin, base_bad, |s| weld_folded_twins(s, twin_tol));
        if changed == 0 {
            break;
        }
    }
}

pub(crate) fn sweep_shells(skin: &mut Skin, sag: f64) {
    let face_count = skin.faces.len();
    if face_count == 0 {
        return;
    }
    let edges = edge_map(&skin.faces);
    let mut links: Vec<usize> = (0..face_count).collect();
    for list in edges.values() {
        let Some(&first) = list.first() else {
            continue;
        };
        for &other in list.iter().skip(1) {
            unite(&mut links, first, other);
        }
    }
    let mut vols: HashMap<usize, f64> = HashMap::new();
    let mut areas: HashMap<usize, f64> = HashMap::new();
    let mut bases: HashMap<usize, V3> = HashMap::new();
    for (ti, &[a, b, c]) in skin.faces.iter().enumerate() {
        let shell = root(&mut links, ti);
        let pa = point_at(&skin.points, a);
        let pb = point_at(&skin.points, b);
        let pc = point_at(&skin.points, c);
        let base = *bases.entry(shell).or_insert(pa);
        let (ra, rb, rc) = (pa - base, pb - base, pc - base);
        *vols.entry(shell).or_default() += ra.dot(rb.cross(rc)) / 6.0;
        *areas.entry(shell).or_default() += (pb - pa).cross(pc - pa).size() * 0.5;
    }
    let largest = vols.values().fold(0.0_f64, |acc, &v| acc.max(v.abs()));
    let mut keep = Vec::with_capacity(face_count);
    for ti in 0..face_count {
        let shell = root(&mut links, ti);
        let vol = vols.get(&shell).copied().unwrap_or(0.0);
        let area = areas.get(&shell).copied().unwrap_or(0.0);
        let crumb = vol.abs() <= CRUMB;
        let micro_void = largest > 0.0
            && vol < 0.0
            && vol.abs() <= largest * VOID_SHARE
            && 2.0 * vol.abs() <= area * sag;
        keep.push(!crumb && !micro_void);
    }
    drop_flagged(skin, &keep);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peel_pancakes_removes_opposite_diagonal_zero_thickness_sheet() {
        let mut skin = Skin {
            points: vec![
                V3::new(0.0, 0.0, 0.0),
                V3::new(10.0, 0.0, 0.0),
                V3::new(10.0, 10.0, 0.0),
                V3::new(0.0, 10.0, 0.0),
                V3::new(10.0, 10.0, 0.0),
                V3::new(0.0, 10.0, 0.0),
                V3::new(10.0, 10.0, 5.0),
                V3::new(0.0, 10.0, 5.0),
                V3::new(10.0, 10.0, -5.0),
                V3::new(0.0, 10.0, -5.0),
            ],
            faces: vec![
                [0, 1, 2],
                [0, 2, 3],
                [1, 0, 5],
                [1, 5, 4],
                [2, 6, 7],
                [2, 7, 3],
                [4, 5, 9],
                [4, 9, 8],
            ],
            on: vec![0; 8],
            surfaces: Vec::new(),
        };
        let removed = peel_pancakes(&mut skin, 5e-4);
        assert_eq!(removed, 4);
        assert_eq!(skin.faces.len(), 4);
    }

    #[test]
    fn flip_and_cancel_resolves_quad_diagonal_crease() {
        let mut skin = Skin {
            points: vec![
                V3::new(0.0, 0.0, 0.0),
                V3::new(10.0, 0.0, 0.0),
                V3::new(10.0, 5.0, 0.0),
                V3::new(0.0, 5.0, 0.0),
            ],
            faces: vec![[0, 1, 2], [0, 2, 3], [1, 3, 2]],
            on: vec![0; 3],
            surfaces: Vec::new(),
        };
        let changed = flip_and_cancel(&mut skin);
        assert_eq!(changed, 1);
        assert_eq!(skin.faces.len(), 1);
    }
}
