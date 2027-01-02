use std::collections::BTreeSet;

use arc_kernel::mesh::earcut_polygon;
use arc_kernel::solid::V3;

use crate::mcad::step::read_env::FastMap;

fn pt_at(points: &[V3], idx1: usize) -> V3 {
    points.get(idx1.saturating_sub(1)).copied().unwrap_or_default()
}

fn canon_tri(a: usize, b: usize, c: usize) -> [usize; 3] {
    if a < b && a < c {
        [a, b, c]
    } else if b < c {
        [b, c, a]
    } else {
        [c, a, b]
    }
}

pub(crate) fn dedup_exact_nm_tris(
    tris: &mut Vec<[usize; 3]>,
    nm_set: &FastMap<(usize, usize), u32>,
) -> bool {
    if tris.is_empty() || nm_set.is_empty() {
        return false;
    }
    let mut seen: FastMap<[usize; 3], bool> = FastMap::default();
    let before = tris.len();
    tris.retain(|&[a, b, c]| {
        let all_nm = [(a, b), (b, c), (c, a)]
            .iter()
            .all(|&(u, v)| nm_set.contains_key(&(u.min(v), u.max(v))));
        if !all_nm {
            return true;
        }
        let k = canon_tri(a, b, c);
        if seen.contains_key(&k) {
            return false;
        }
        let _ = seen.insert(k, true);
        true
    });
    tris.len() != before
}

pub(crate) fn cap_small_holes(
    tris: &mut Vec<[usize; 3]>,
    points: &[V3],
    open_edges: &[(usize, usize, bool, usize)],
    unbalanced_nm: &[(usize, usize, bool)],
) -> bool {
    if tris.is_empty() || open_edges.is_empty() {
        return false;
    }
    let mut open_set: FastMap<(usize, usize), bool> = FastMap::default();
    open_set.reserve(open_edges.len() + unbalanced_nm.len());
    let mut next_map: FastMap<usize, Vec<usize>> = FastMap::default();
    let mut in_deg: FastMap<usize, usize> = FastMap::default();
    for &(a, b, fwd, _) in open_edges {
        let _ = open_set.insert((a, b), fwd);
        let (src, dst) = if fwd { (b, a) } else { (a, b) };
        next_map.entry(src).or_default().push(dst);
        *in_deg.entry(dst).or_insert(0) += 1;
    }
    for &(a, b, fwd) in unbalanced_nm {
        let _ = open_set.insert((a, b), fwd);
        let (src, dst) = if fwd { (b, a) } else { (a, b) };
        next_map.entry(src).or_default().push(dst);
        *in_deg.entry(dst).or_insert(0) += 1;
    }
    if next_map.is_empty() {
        return false;
    }
    let mut visited: BTreeSet<usize> = BTreeSet::new();
    let mut added: Vec<[usize; 3]> = Vec::new();
    let starts: Vec<usize> = next_map.keys().copied().collect();
    for start in starts {
        if visited.contains(&start) {
            continue;
        }
        if next_map.get(&start).map_or(0, Vec::len) != 1
            || in_deg.get(&start).copied().unwrap_or(0) != 1
        {
            continue;
        }
        let mut ring = Vec::new();
        let mut cur = start;
        let mut ok = true;
        loop {
            if ring.len() > 48 {
                ok = false;
                break;
            }
            if !visited.insert(cur) {
                if cur != start {
                    ok = false;
                }
                break;
            }
            ring.push(cur);
            let Some(outs) = next_map.get(&cur) else {
                ok = false;
                break;
            };
            if outs.len() != 1 || in_deg.get(&cur).copied().unwrap_or(0) != 1 {
                ok = false;
                break;
            }
            let Some(&nxt) = outs.first() else {
                ok = false;
                break;
            };
            cur = nxt;
            if cur == start {
                break;
            }
        }
        if !ok || ring.len() < 3 {
            continue;
        }
        if ring.len() == 3 {
            if let (Some(&a), Some(&b), Some(&c)) = (ring.first(), ring.get(1), ring.get(2))
                && a != b
                && b != c
                && c != a
            {
                added.push([a, b, c]);
            }
            continue;
        }
        let pts: Vec<V3> = ring.iter().map(|&id| pt_at(points, id)).collect();
        let mut n = V3::default();
        for i in 0..pts.len() {
            if let (Some(&a), Some(&b)) = (pts.get(i), pts.get((i + 1) % pts.len())) {
                n = n + a.cross(b);
            }
        }
        let origin = pts.first().copied().unwrap_or_default();
        let normal = if n.size() > 1e-12 {
            n.unit()
        } else {
            let mut fallback = None;
            for i in 1..pts.len() {
                if let Some(&b) = pts.get(i) {
                    let e1 = b - origin;
                    if e1.size() <= 1e-9 { continue; }
                    for j in (i + 1)..pts.len() {
                        if let Some(&c) = pts.get(j) {
                            let cr = e1.cross(c - origin);
                            if cr.size() > 1e-9 {
                                fallback = Some(cr.unit());
                                break;
                            }
                        }
                    }
                    if fallback.is_some() { break; }
                }
            }
            let Some(fnorm) = fallback else {
                continue;
            };
            fnorm
        };
        let mut lo = origin;
        let mut hi = origin;
        for &p in &pts {
            lo = V3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            hi = V3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        }
        let diag = (hi - lo).size();
        if diag <= 1e-9 || diag > 5.0 {
            continue;
        }
        let max_off = pts.iter().map(|&p| (p - origin).dot(normal).abs()).fold(0.0_f64, f64::max);
        if max_off > diag * 0.25 {
            continue;
        }
        let u = normal.normal();
        let v = normal.cross(u).unit();
        let coords: Vec<[f64; 2]> = pts
            .iter()
            .map(|&p| {
                let d = p - origin;
                [d.dot(u), d.dot(v)]
            })
            .collect();
        let local_tris: Vec<[usize; 3]> = earcut_polygon(&coords, &[]).as_chunks::<3>().0.to_vec();
        if local_tris.len() + 2 != ring.len() {
            continue;
        }
        let mut loop_tris = Vec::with_capacity(local_tris.len());
        let mut valid = true;
        for [i0, i1, i2] in local_tris {
            let (Some(&a), Some(&b), Some(&c)) = (ring.get(i0), ring.get(i1), ring.get(i2)) else {
                valid = false;
                break;
            };
            if a == b || b == c || c == a {
                valid = false;
                break;
            }
            loop_tris.push([a, b, c]);
        }
        if !valid {
            continue;
        }
        let mut edge_ok = true;
        let mut loop_edges: FastMap<(usize, usize), bool> = FastMap::default();
        for idx in 0..ring.len() {
            if let (Some(&r0), Some(&r1)) = (ring.get(idx), ring.get((idx + 1) % ring.len())) {
                let _ = loop_edges.insert((r0.min(r1), r0.max(r1)), true);
            }
        }
        let mut interior_keys: Vec<(usize, usize)> = Vec::new();
        for &[a, b, c] in &loop_tris {
            for (x, y) in [(a, b), (b, c), (c, a)] {
                let key = (x.min(y), x.max(y));
                if !loop_edges.contains_key(&key) {
                    if open_set.contains_key(&key) {
                        edge_ok = false;
                        break;
                    }
                    interior_keys.push(key);
                }
            }
            if !edge_ok { break; }
        }
        if edge_ok && !interior_keys.is_empty() {
            for &[a, b, c] in tris.iter() {
                for (x, y) in [(a, b), (b, c), (c, a)] {
                    let key = (x.min(y), x.max(y));
                    if interior_keys.contains(&key) {
                        edge_ok = false;
                        break;
                    }
                }
                if !edge_ok { break; }
            }
        }
        if edge_ok {
            added.extend(loop_tris);
        }
    }
    if added.is_empty() {
        return cap_undirected_tiny_holes(tris, points, open_edges, unbalanced_nm);
    }
    tris.extend(added);
    true
}

fn cap_undirected_tiny_holes(
    tris: &mut Vec<[usize; 3]>,
    points: &[V3],
    open_edges: &[(usize, usize, bool, usize)],
    unbalanced_nm: &[(usize, usize, bool)],
) -> bool {
    let mut adj: FastMap<usize, Vec<usize>> = FastMap::default();
    let mut edge_set: FastMap<(usize, usize), bool> = FastMap::default();
    for &(a, b, _, _) in open_edges {
        adj.entry(a).or_default().push(b);
        adj.entry(b).or_default().push(a);
        let _ = edge_set.insert((a.min(b), a.max(b)), true);
    }
    for &(a, b, _) in unbalanced_nm {
        adj.entry(a).or_default().push(b);
        adj.entry(b).or_default().push(a);
        let _ = edge_set.insert((a.min(b), a.max(b)), true);
    }
    let mut visited: BTreeSet<usize> = BTreeSet::new();
    let mut added: Vec<[usize; 3]> = Vec::new();
    let mut all_interior: Vec<(usize, usize)> = Vec::new();
    let mut pending_loops: Vec<Vec<[usize; 3]>> = Vec::new();
    let starts: Vec<usize> = adj.keys().copied().collect();
    for start in starts {
        if visited.contains(&start) || adj.get(&start).map_or(0, Vec::len) != 2 {
            continue;
        }
        let mut ring = Vec::new();
        let mut prev = usize::MAX;
        let mut cur = start;
        let mut ok = true;
        loop {
            if ring.len() > 24 {
                ok = false;
                break;
            }
            if !visited.insert(cur) {
                if cur != start {
                    ok = false;
                }
                break;
            }
            ring.push(cur);
            let Some(nbs) = adj.get(&cur) else {
                ok = false;
                break;
            };
            if nbs.len() != 2 {
                ok = false;
                break;
            }
            let (Some(&n0), Some(&n1)) = (nbs.first(), nbs.get(1)) else {
                ok = false;
                break;
            };
            let nxt = if n0 == prev { n1 } else { n0 };
            prev = cur;
            cur = nxt;
            if cur == start {
                break;
            }
        }
        if !ok || ring.len() < 3 {
            continue;
        }
        let pts: Vec<V3> = ring.iter().map(|&id| pt_at(points, id)).collect();
        let origin = pts.first().copied().unwrap_or_default();
        let (mut lo, mut hi) = (origin, origin);
        for &p in &pts {
            lo = V3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            hi = V3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        }
        let diag = (hi - lo).size();
        if diag <= 1e-9 || diag > 5.0 {
            continue;
        }
        if ring.len() == 3 {
            if let (Some(&a), Some(&b), Some(&c)) = (ring.first(), ring.get(1), ring.get(2))
                && a != b
                && b != c
                && c != a
            {
                added.push([a, b, c]);
            }
            continue;
        }
        let mut n = V3::default();
        for i in 0..pts.len() {
            if let (Some(&a), Some(&b)) = (pts.get(i), pts.get((i + 1) % pts.len())) {
                n = n + a.cross(b);
            }
        }
        let normal = if n.size() > 1e-12 { n.unit() } else { continue };
        let max_off = pts.iter().map(|&p| (p - origin).dot(normal).abs()).fold(0.0_f64, f64::max);
        if max_off > diag * 0.35 {
            continue;
        }
        let u = normal.normal();
        let v = normal.cross(u).unit();
        let coords: Vec<[f64; 2]> = pts
            .iter()
            .map(|&p| {
                let d = p - origin;
                [d.dot(u), d.dot(v)]
            })
            .collect();
        let local_tris: Vec<[usize; 3]> = earcut_polygon(&coords, &[]).as_chunks::<3>().0.to_vec();
        if local_tris.len() + 2 != ring.len() {
            continue;
        }
        let mut loop_tris = Vec::with_capacity(local_tris.len());
        let mut valid = true;
        for [i0, i1, i2] in local_tris {
            let (Some(&a), Some(&b), Some(&c)) = (ring.get(i0), ring.get(i1), ring.get(i2)) else {
                valid = false;
                break;
            };
            if a == b || b == c || c == a {
                valid = false;
                break;
            }
            loop_tris.push([a, b, c]);
        }
        if !valid {
            continue;
        }
        let mut loop_edges: FastMap<(usize, usize), bool> = FastMap::default();
        for idx in 0..ring.len() {
            if let (Some(&r0), Some(&r1)) = (ring.get(idx), ring.get((idx + 1) % ring.len())) {
                let _ = loop_edges.insert((r0.min(r1), r0.max(r1)), true);
            }
        }
        let mut ok_e = true;
        let mut cur_int = Vec::new();
        for &[a, b, c] in &loop_tris {
            for (x, y) in [(a, b), (b, c), (c, a)] {
                let key = (x.min(y), x.max(y));
                if !loop_edges.contains_key(&key) {
                    if edge_set.contains_key(&key) {
                        ok_e = false;
                        break;
                    }
                    cur_int.push(key);
                }
            }
            if !ok_e {
                break;
            }
        }
        if ok_e {
            all_interior.extend(cur_int);
            pending_loops.push(loop_tris);
        }
    }
    if !all_interior.is_empty() {
        let mut blocked: FastMap<(usize, usize), bool> = FastMap::default();
        for k in &all_interior {
            let _ = blocked.insert(*k, false);
        }
        for &[a, b, c] in tris.iter() {
            for (x, y) in [(a, b), (b, c), (c, a)] {
                let key = (x.min(y), x.max(y));
                if let Some(slot) = blocked.get_mut(&key) {
                    *slot = true;
                }
            }
        }
        for lt in pending_loops {
            let ok_l = lt.iter().all(|&[a, b, c]| {
                [(a, b), (b, c), (c, a)]
                    .iter()
                    .all(|&(x, y)| !blocked.get(&(x.min(y), x.max(y))).copied().unwrap_or(false))
            });
            if ok_l {
                added.extend(lt);
            }
        }
    } else {
        for lt in pending_loops {
            added.extend(lt);
        }
    }
    if added.is_empty() {
        return false;
    }
    tris.extend(added);
    true
}
