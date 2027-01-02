use std::collections::BTreeSet;

use arc_kernel::mesh::earcut_polygon;
use arc_kernel::solid::V3;

use crate::mcad::step::read_env::FastMap;

#[derive(Clone, Copy)]
enum EdgeAdj {
    One(bool),
    Many,
}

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

pub(crate) fn dedup_exact_nm_tris(tris: &mut Vec<[usize; 3]>) -> bool {
    if tris.is_empty() {
        return false;
    }
    let mut e2c: FastMap<(usize, usize), u8> = FastMap::default();
    e2c.reserve(tris.len().saturating_mul(2));
    for &[a, b, c] in tris.iter() {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let e = e2c.entry((u.min(v), u.max(v))).or_insert(0);
            *e = e.saturating_add(1);
        }
    }
    if e2c.values().all(|&c| c <= 2) {
        return false;
    }
    let mut seen: FastMap<[usize; 3], bool> = FastMap::default();
    let before = tris.len();
    tris.retain(|&[a, b, c]| {
        let all_nm = [(a, b), (b, c), (c, a)]
            .iter()
            .all(|&(u, v)| e2c.get(&(u.min(v), u.max(v))).copied().unwrap_or(0) >= 3);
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

pub(crate) fn cap_small_holes(tris: &mut Vec<[usize; 3]>, points: &[V3]) -> bool {
    if tris.is_empty() {
        return false;
    }
    let mut edge_dir: FastMap<(usize, usize), EdgeAdj> = FastMap::default();
    edge_dir.reserve(tris.len().saturating_mul(2));
    for &[a, b, c] in tris.iter() {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let key = (u.min(v), u.max(v));
            let fwd = u < v;
            edge_dir
                .entry(key)
                .and_modify(|s| *s = EdgeAdj::Many)
                .or_insert(EdgeAdj::One(fwd));
        }
    }
    let mut next_map: FastMap<usize, Vec<usize>> = FastMap::default();
    let mut in_deg: FastMap<usize, usize> = FastMap::default();
    for (&(a, b), &adj) in &edge_dir {
        let EdgeAdj::One(fwd) = adj else { continue };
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
        for &[a, b, c] in &loop_tris {
            for (x, y) in [(a, b), (b, c), (c, a)] {
                let key = (x.min(y), x.max(y));
                let on_ring = (0..ring.len()).any(|idx| {
                    let (Some(&r0), Some(&r1)) = (ring.get(idx), ring.get((idx + 1) % ring.len())) else {
                        return false;
                    };
                    (r0 == x && r1 == y) || (r0 == y && r1 == x)
                });
                if !on_ring && edge_dir.contains_key(&key) {
                    edge_ok = false;
                    break;
                }
            }
            if !edge_ok { break; }
        }
        if edge_ok {
            added.extend(loop_tris);
        }
    }
    if added.is_empty() {
        return false;
    }
    tris.extend(added);
    true
}
