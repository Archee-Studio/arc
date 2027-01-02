use std::collections::BTreeSet;

use arc_kernel::solid::V3;

use crate::mcad::step::read_env::FastMap;
use crate::mcad::step::repair_csr::scan_edges;

fn pt_at(points: &[V3], idx1: usize) -> V3 {
    points.get(idx1.saturating_sub(1)).copied().unwrap_or_default()
}

fn edge_pair_angle(
    tri: [usize; 3],
    u: usize,
    v: usize,
    axis: V3,
    e1: V3,
    e2: V3,
    points: &[V3],
) -> f64 {
    let opp = if tri[0] != u && tri[0] != v {
        tri[0]
    } else if tri[1] != u && tri[1] != v {
        tri[1]
    } else {
        tri[2]
    };
    let d = pt_at(points, opp) - pt_at(points, u);
    let proj = d - axis * d.dot(axis);
    proj.dot(e2).atan2(proj.dot(e1))
}

fn pair_balanced_edge(
    u: usize,
    v: usize,
    inc: &[(usize, bool)],
    tris: &[[usize; 3]],
    points: &[V3],
    phase: usize,
) -> Option<Vec<(usize, usize)>> {
    let n = inc.len();
    if n < 4 || !n.is_multiple_of(2) || n > 128 {
        return None;
    }
    let fwd_cnt = inc.iter().filter(|x| x.1).count();
    if fwd_cnt * 2 != n {
        return None;
    }
    let pu = pt_at(points, u);
    let pv = pt_at(points, v);
    let diff = pv - pu;
    let axis = if diff.size() > 1e-12 { diff.unit() } else { V3::Z };
    let e1 = axis.normal();
    let e2 = axis.cross(e1).unit();
    let mut ring: Vec<(f64, usize, bool)> = inc
        .iter()
        .filter_map(|&(ti, fwd)| {
            let tri = *tris.get(ti)?;
            let ang = edge_pair_angle(tri, u, v, axis, e1, e2, points);
            Some((ang, ti, fwd))
        })
        .collect();
    if ring.len() != n {
        return None;
    }
    ring.sort_by(|a, b| a.0.total_cmp(&b.0));
    if phase > 0 {
        ring.rotate_left(phase % n);
    }
    let mut pairs = Vec::with_capacity(n / 2);
    let mut stack: Vec<(usize, bool)> = Vec::new();
    for &(_, ti, fwd) in &ring {
        if let Some(&(_, prev_fwd)) = stack.last()
            && prev_fwd != fwd
            && let Some((prev_ti, _)) = stack.pop()
        {
            pairs.push((prev_ti, ti));
            continue;
        }
        stack.push((ti, fwd));
    }
    if pairs.len() * 2 != n {
        pairs.clear();
        let mut rem = ring;
        while !rem.is_empty() {
            let mut matched = false;
            for i in 0..rem.len() {
                let j = (i + 1) % rem.len();
                if i == j {
                    break;
                }
                if let (Some(&(_, ti, fi)), Some(&(_, tj, fj))) = (rem.get(i), rem.get(j))
                    && fi != fj
                {
                    pairs.push((ti, tj));
                    let (hi, lo) = (i.max(j), i.min(j));
                    let _ = rem.remove(hi);
                    let _ = rem.remove(lo);
                    matched = true;
                    break;
                }
            }
            if !matched {
                return None;
            }
        }
    }
    (pairs.len() * 2 == n).then_some(pairs)
}

pub(crate) fn prune_nm_fins(tris: &mut Vec<[usize; 3]>) -> bool {
    let sum = scan_edges(tris, true);
    if sum.open_edges.is_empty() || sum.nm_count == 0 {
        return false;
    }
    let mut open_set: FastMap<(usize, usize), bool> = FastMap::default();
    for &(a, b, _, _) in &sum.open_edges {
        let _ = open_set.insert((a, b), true);
    }
    let mut drop = vec![false; tris.len()];
    let mut any_drop = false;
    let mut diag_inc: FastMap<(usize, usize), Vec<usize>> = FastMap::default();
    for (ti, &[a, b, c]) in tris.iter().enumerate() {
        let (mut n_open, mut n_nm, mut reg_edge) = (0_u8, 0_u8, None);
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let k = (u.min(v), u.max(v));
            if open_set.contains_key(&k) {
                n_open += 1;
            } else if sum.nm_set.get(&k).copied() == Some(3) {
                n_nm += 1;
            } else if !sum.nm_set.contains_key(&k) {
                reg_edge = Some(k);
            }
        }
        if n_open == 2 && n_nm == 1 {
            if let Some(d) = drop.get_mut(ti) {
                *d = true;
                any_drop = true;
            }
        } else if n_open == 1
            && n_nm == 1
            && let Some(re) = reg_edge
        {
            diag_inc.entry(re).or_default().push(ti);
        }
    }
    for group in diag_inc.values() {
        if group.len() == 2
            && let (Some(&t0), Some(&t1)) = (group.first(), group.get(1))
        {
            if let Some(d) = drop.get_mut(t0) { *d = true; }
            if let Some(d) = drop.get_mut(t1) { *d = true; }
            any_drop = true;
        }
    }
    if !any_drop {
        return false;
    }
    let mut idx = 0_usize;
    tris.retain(|_| {
        let keep = !drop.get(idx).copied().unwrap_or(false);
        idx += 1;
        keep
    });
    true
}

pub(crate) fn split_pinched_nm_edges(
    tris: &mut Vec<[usize; 3]>,
    points: &mut Vec<V3>,
) -> bool {
    let mut any_global = false;
    for _pass in 0..3 {
        let mut improved = false;
        for phase in 0..2 {
            if split_pinched_pass(tris, points, phase) {
                any_global = true;
                improved = true;
                break;
            }
        }
        if !improved {
            break;
        }
    }
    any_global
}

fn split_pinched_pass(
    tris: &mut Vec<[usize; 3]>,
    points: &mut Vec<V3>,
    phase: usize,
) -> bool {
    let sum = scan_edges(tris, true);
    if !sum.open_edges.is_empty() || sum.nm_count == 0 {
        return false;
    }
    let nm_edges = sum.nm_set;
    let mut inc_map: FastMap<(usize, usize), Vec<(usize, bool)>> = FastMap::default();
    for (ti, &[a, b, c]) in tris.iter().enumerate() {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let key = (u.min(v), u.max(v));
            if nm_edges.contains_key(&key) {
                inc_map.entry(key).or_default().push((ti, u < v));
            }
        }
    }
    let mut nm_partner: FastMap<(usize, usize, usize), usize> = FastMap::default();
    let mut touched_verts: BTreeSet<usize> = BTreeSet::new();
    for (&(u, v), inc) in &inc_map {
        let Some(pairs) = pair_balanced_edge(u, v, inc, tris, points, phase) else {
            continue;
        };
        let _ = touched_verts.insert(u);
        let _ = touched_verts.insert(v);
        for (ta, tb) in pairs {
            let _ = nm_partner.insert((u, v, ta), tb);
            let _ = nm_partner.insert((u, v, tb), ta);
        }
    }
    if touched_verts.is_empty() {
        return false;
    }
    let mut vert_tris: FastMap<usize, Vec<usize>> = FastMap::default();
    for (ti, &[a, b, c]) in tris.iter().enumerate() {
        for v in [a, b, c] {
            if touched_verts.contains(&v) {
                vert_tris.entry(v).or_default().push(ti);
            }
        }
    }
    let mut new_tris = tris.clone();
    let mut new_points = points.clone();
    let mut any_split = false;
    for &v in &touched_verts {
        let Some(tlist) = vert_tris.get(&v) else { continue };
        if tlist.len() < 4 {
            continue;
        }
        let mut adj: FastMap<usize, Vec<usize>> = FastMap::default();
        let mut regular_inc: FastMap<(usize, usize), Vec<usize>> = FastMap::default();
        for &ti in tlist {
            let Some(&[a, b, c]) = tris.get(ti) else { continue };
            for (x, y) in [(a, b), (b, c), (c, a)] {
                if x != v && y != v {
                    continue;
                }
                let key = (x.min(y), x.max(y));
                if let Some(&nb) = nm_partner.get(&(key.0, key.1, ti)) {
                    adj.entry(ti).or_default().push(nb);
                } else {
                    regular_inc.entry(key).or_default().push(ti);
                }
            }
        }
        for group in regular_inc.values() {
            if group.len() == 2
                && let (Some(&t0), Some(&t1)) = (group.first(), group.get(1))
            {
                adj.entry(t0).or_default().push(t1);
                adj.entry(t1).or_default().push(t0);
            } else if group.len() > 2
                && let Some(&t0) = group.first()
            {
                for &tk in group.iter().skip(1) {
                    adj.entry(t0).or_default().push(tk);
                    adj.entry(tk).or_default().push(t0);
                }
            }
        }
        let mut seen: BTreeSet<usize> = BTreeSet::new();
        let mut comps: Vec<Vec<usize>> = Vec::new();
        for &start in tlist {
            if !seen.insert(start) {
                continue;
            }
            let mut stack = vec![start];
            let mut comp = vec![start];
            while let Some(cur) = stack.pop() {
                if let Some(nbs) = adj.get(&cur) {
                    for &nb in nbs {
                        if seen.insert(nb) {
                            stack.push(nb);
                            comp.push(nb);
                        }
                    }
                }
            }
            comps.push(comp);
        }
        if comps.len() <= 1 {
            continue;
        }
        let pv = pt_at(points, v);
        for comp in comps.into_iter().skip(1) {
            let new_id = new_points.len() + 1;
            new_points.push(pv);
            any_split = true;
            for ti in comp {
                if let Some(tri) = new_tris.get_mut(ti) {
                    for slot in tri.iter_mut() {
                        if *slot == v {
                            *slot = new_id;
                        }
                    }
                }
            }
        }
    }
    if !any_split {
        return false;
    }
    let after = scan_edges(&new_tris, false);
    if after.open_edges.is_empty() && after.nm_count < sum.nm_count {
        *tris = new_tris;
        *points = new_points;
        return true;
    }
    false
}
