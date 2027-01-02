use crate::mcad::step::read_env::FastMap;

pub(crate) struct EdgeSummary {
    pub(crate) open_edges: Vec<(usize, usize, bool, usize)>,
    pub(crate) unbalanced_nm: Vec<(usize, usize, bool)>,
    pub(crate) nm_count: usize,
    pub(crate) nm_set: FastMap<(usize, usize), u32>,
}

fn max_vert(tris: &[[usize; 3]]) -> usize {
    let mut m = 0_usize;
    for &[a, b, c] in tris {
        m = m.max(a).max(b).max(c);
    }
    m
}

fn build_csr(tris: &[[usize; 3]], n_verts: usize) -> (Vec<usize>, Vec<(u32, u32)>) {
    let mut deg = vec![0_u32; n_verts];
    for &[a, b, c] in tris {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let lo = u.min(v);
            if let Some(d) = deg.get_mut(lo) {
                *d = d.saturating_add(1);
            }
        }
    }
    let mut off = Vec::with_capacity(n_verts + 1);
    let mut acc = 0_usize;
    off.push(0);
    for &d in &deg {
        acc += usize::try_from(d).unwrap_or(0);
        off.push(acc);
    }
    let mut cur = off.clone();
    let mut adj = vec![(0_u32, 0_u32); acc];
    for (ti, &[a, b, c]) in tris.iter().enumerate() {
        let ti_u = u32::try_from(ti).unwrap_or(0);
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let (lo, hi, fwd) = if u < v { (u, v, 1_u32) } else { (v, u, 0_u32) };
            let hi_u = u32::try_from(hi).unwrap_or(0);
            let payload = (ti_u << 1) | fwd;
            if let Some(pos) = cur.get_mut(lo) {
                if let Some(slot) = adj.get_mut(*pos) {
                    *slot = (hi_u, payload);
                }
                *pos += 1;
            }
        }
    }
    (off, adj)
}

fn sort_slice(slice: &mut [(u32, u32)]) {
    let len = slice.len();
    if len <= 1 {
        return;
    }
    if len <= 16 {
        for i in 1..len {
            let key = slice.get(i).copied().unwrap_or((0, 0));
            let mut j = i;
            while j > 0 && slice.get(j - 1).is_some_and(|x| x.0 > key.0) {
                let src = slice.get(j - 1).copied();
                if let (Some(dst), Some(s)) = (slice.get_mut(j), src) {
                    *dst = s;
                }
                j -= 1;
            }
            if let Some(dst) = slice.get_mut(j) {
                *dst = key;
            }
        }
    } else {
        slice.sort_unstable_by_key(|x| x.0);
    }
}

pub(crate) fn scan_edges(tris: &[[usize; 3]], collect_nm: bool) -> EdgeSummary {
    let mut open_edges = Vec::new();
    let mut unbalanced_nm = Vec::new();
    let mut nm_count = 0_usize;
    let mut nm_set: FastMap<(usize, usize), u32> = FastMap::default();
    if tris.is_empty() {
        return EdgeSummary { open_edges, unbalanced_nm, nm_count, nm_set };
    }
    let m = max_vert(tris);
    if m >= (1_usize << 31) || tris.len() >= (1_usize << 31) {
        let mut counts: FastMap<(usize, usize), (u32, u32, usize)> = FastMap::default();
        counts.reserve(tris.len().saturating_mul(2));
        for (ti, &[a, b, c]) in tris.iter().enumerate() {
            for (u, v) in [(a, b), (b, c), (c, a)] {
                let key = (u.min(v), u.max(v));
                let fwd = u32::from(u < v);
                counts
                    .entry(key)
                    .and_modify(|e| {
                        e.0 = e.0.saturating_add(fwd);
                        e.1 = e.1.saturating_add(1 - fwd);
                    })
                    .or_insert((fwd, 1 - fwd, ti));
            }
        }
        for (&(u, v), &(fc, bc, ti)) in &counts {
            let cnt = fc + bc;
            if cnt == 1 {
                open_edges.push((u, v, fc == 1, ti));
            } else if cnt >= 3 {
                nm_count += 1;
                if collect_nm {
                    let _ = nm_set.insert((u, v), cnt);
                    if fc == bc + 1 {
                        unbalanced_nm.push((u, v, true));
                    } else if bc == fc + 1 {
                        unbalanced_nm.push((u, v, false));
                    }
                }
            }
        }
        return EdgeSummary { open_edges, unbalanced_nm, nm_count, nm_set };
    }
    let n_verts = m + 1;
    let (off, mut adj) = build_csr(tris, n_verts);
    for a in 0..n_verts {
        let (Some(&s), Some(&e)) = (off.get(a), off.get(a + 1)) else { continue };
        if s >= e {
            continue;
        }
        let Some(slice) = adj.get_mut(s..e) else { continue };
        sort_slice(slice);
        let mut i = 0_usize;
        while let Some(&(b, payload)) = slice.get(i) {
            let mut j = i + 1;
            let mut fwd_cnt = usize::from((payload & 1) == 1);
            while let Some(&(_, pj)) = slice.get(j)
                && slice.get(j).is_some_and(|x| x.0 == b)
            {
                fwd_cnt += usize::from((pj & 1) == 1);
                j += 1;
            }
            let cnt = j - i;
            let b_u = usize::try_from(b).unwrap_or(0);
            if cnt == 1 {
                open_edges.push((
                    a,
                    b_u,
                    fwd_cnt == 1,
                    usize::try_from(payload >> 1).unwrap_or(0),
                ));
            } else if cnt >= 3 {
                nm_count += 1;
                if collect_nm {
                    let _ = nm_set.insert((a, b_u), u32::try_from(cnt).unwrap_or(3));
                    let bwd_cnt = cnt - fwd_cnt;
                    if fwd_cnt == bwd_cnt + 1 {
                        unbalanced_nm.push((a, b_u, true));
                    } else if bwd_cnt == fwd_cnt + 1 {
                        unbalanced_nm.push((a, b_u, false));
                    }
                }
            }
            i = j;
        }
    }
    EdgeSummary { open_edges, unbalanced_nm, nm_count, nm_set }
}

pub(crate) fn remove_opposite_twins_csr(tris: &mut Vec<[usize; 3]>) {
    if tris.len() < 2 {
        return;
    }
    let m = max_vert(tris);
    if m >= (1_usize << 31) {
        return;
    }
    let n_verts = m + 1;
    let mut deg = vec![0_u32; n_verts];
    for &[a, b, c] in tris.iter() {
        let k0 = a.min(b).min(c);
        if let Some(d) = deg.get_mut(k0) {
            *d = d.saturating_add(1);
        }
    }
    let mut off = Vec::with_capacity(n_verts + 1);
    let mut acc = 0_usize;
    off.push(0);
    for &d in &deg {
        acc += usize::try_from(d).unwrap_or(0);
        off.push(acc);
    }
    let mut cur = off.clone();
    let mut buckets = vec![(0_u32, 0_u32, 0_u32, false); acc];
    for (ti, &[a, b, c]) in tris.iter().enumerate() {
        let (k0, k1, k2) = if a < b && a < c {
            (a, b, c)
        } else if b < c {
            (b, c, a)
        } else {
            (c, a, b)
        };
        let (lo, hi, rev) = if k1 < k2 { (k1, k2, false) } else { (k2, k1, true) };
        if let Some(pos) = cur.get_mut(k0) {
            if let Some(slot) = buckets.get_mut(*pos) {
                *slot = (
                    u32::try_from(lo).unwrap_or(0),
                    u32::try_from(hi).unwrap_or(0),
                    u32::try_from(ti).unwrap_or(0),
                    rev,
                );
            }
            *pos += 1;
        }
    }
    let mut drop_flags = vec![false; tris.len()];
    let mut any_drop = false;
    for k0 in 0..n_verts {
        let (Some(&s), Some(&e)) = (off.get(k0), off.get(k0 + 1)) else { continue };
        if e - s < 2 {
            continue;
        }
        let Some(slice) = buckets.get_mut(s..e) else { continue };
        if slice.len() > 8 {
            slice.sort_unstable_by_key(|x| (x.0, x.1));
        }
        let len = slice.len();
        for i in 0..len {
            let (lo_i, hi_i, ti_i, rev_i) = slice.get(i).copied().unwrap_or((0, 0, 0, false));
            let ti_iu = usize::try_from(ti_i).unwrap_or(0);
            if drop_flags.get(ti_iu).copied().unwrap_or(true) {
                continue;
            }
            for j in (i + 1)..len {
                let (lo_j, hi_j, ti_j, rev_j) = slice.get(j).copied().unwrap_or((0, 0, 0, false));
                if slice.len() > 8 && (lo_j != lo_i || hi_j != hi_i) {
                    break;
                }
                if lo_j == lo_i && hi_j == hi_i && rev_j != rev_i {
                    let ti_ju = usize::try_from(ti_j).unwrap_or(0);
                    if !drop_flags.get(ti_ju).copied().unwrap_or(true) {
                        if let Some(d) = drop_flags.get_mut(ti_iu) { *d = true; }
                        if let Some(d) = drop_flags.get_mut(ti_ju) { *d = true; }
                        any_drop = true;
                        break;
                    }
                }
            }
        }
    }
    if !any_drop {
        return;
    }
    let mut idx = 0_usize;
    tris.retain(|_| {
        let keep = !drop_flags.get(idx).copied().unwrap_or(false);
        idx += 1;
        keep
    });
}

pub(crate) fn harmonize_winding_csr(tris: &mut [[usize; 3]]) {
    if tris.is_empty() {
        return;
    }
    let m = max_vert(tris);
    if m >= (1_usize << 31) || tris.len() >= (1_usize << 31) {
        return;
    }
    let n_verts = m + 1;
    let (off, mut adj) = build_csr(tris, n_verts);
    let mut t_adj = vec![[usize::MAX; 3]; tris.len()];
    let mut t_same = vec![[false; 3]; tris.len()];
    for a in 0..n_verts {
        let (Some(&s), Some(&e)) = (off.get(a), off.get(a + 1)) else { continue };
        if s >= e {
            continue;
        }
        let Some(slice) = adj.get_mut(s..e) else { continue };
        sort_slice(slice);
        let mut i = 0_usize;
        while let Some(&(b, p0)) = slice.get(i) {
            let mut j = i + 1;
            while slice.get(j).is_some_and(|x| x.0 == b) {
                j += 1;
            }
            if j - i == 2
                && let Some(&(_, p1)) = slice.get(i + 1)
            {
                let t0 = usize::try_from(p0 >> 1).unwrap_or(0);
                let d0 = (p0 & 1) == 1;
                let t1 = usize::try_from(p1 >> 1).unwrap_or(0);
                let d1 = (p1 & 1) == 1;
                let same = d0 == d1;
                if let (Some(n0), Some(s0)) = (t_adj.get_mut(t0), t_same.get_mut(t0)) {
                    for slot in 0..3 {
                        if n0.get(slot).copied() == Some(usize::MAX) {
                            if let Some(c) = n0.get_mut(slot) { *c = t1; }
                            if let Some(c) = s0.get_mut(slot) { *c = same; }
                            break;
                        }
                    }
                }
                if let (Some(n1), Some(s1)) = (t_adj.get_mut(t1), t_same.get_mut(t1)) {
                    for slot in 0..3 {
                        if n1.get(slot).copied() == Some(usize::MAX) {
                            if let Some(c) = n1.get_mut(slot) { *c = t0; }
                            if let Some(c) = s1.get_mut(slot) { *c = same; }
                            break;
                        }
                    }
                }
            }
            i = j;
        }
    }
    let mut visited = vec![false; tris.len()];
    let mut stack = Vec::new();
    let mut comp = Vec::new();
    for start in 0..tris.len() {
        if visited.get(start).copied().unwrap_or(true) {
            continue;
        }
        if let Some(v) = visited.get_mut(start) { *v = true; }
        stack.clear();
        comp.clear();
        stack.push((start, false));
        comp.push((start, false));
        let mut comp_open = false;
        while let Some((ti, flip)) = stack.pop() {
            let (Some(&nbs), Some(&sames)) = (t_adj.get(ti), t_same.get(ti)) else { continue };
            for slot in 0..3 {
                let nb = nbs.get(slot).copied().unwrap_or(usize::MAX);
                if nb == usize::MAX {
                    comp_open = true;
                    continue;
                }
                if visited.get(nb).copied().unwrap_or(true) {
                    continue;
                }
                let nb_flip = flip ^ sames.get(slot).copied().unwrap_or(false);
                if let Some(v) = visited.get_mut(nb) { *v = true; }
                stack.push((nb, nb_flip));
                comp.push((nb, nb_flip));
            }
        }
        if !comp_open && comp.iter().any(|&(_, f)| f) {
            let flipped = comp.iter().filter(|&&(_, f)| f).count();
            let invert_all = flipped * 2 > comp.len();
            for &(ti, f) in &comp {
                if (f ^ invert_all)
                    && let Some(t) = tris.get_mut(ti)
                {
                    t.swap(1, 2);
                }
            }
        }
    }
}
