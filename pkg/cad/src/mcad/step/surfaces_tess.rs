use std::collections::HashMap;
use arc_kernel::mesh::earcut_polygon;
use arc_kernel::solid::V3;
use crate::mcad::step::surfaces::FreeformSurface;

const EPS: f64 = 1e-9;

fn pt_at(points: &[V3], idx1: usize) -> V3 {
    points.get(idx1.saturating_sub(1)).copied().unwrap_or_default()
}

fn signed_area_2d(poly: &[(f64, f64)]) -> f64 {
    let n = poly.len();
    if n < 3 { return 0.0; }
    let mut s = 0.0;
    for i in 0..n {
        if let (Some(a), Some(b)) = (poly.get(i), poly.get((i + 1) % n)) { s += a.0.mul_add(b.1, -(b.0 * a.1)); }
    }
    s * 0.5
}

fn unwrap_period(mut a: f64, prev: f64, period: f64) -> f64 {
    if period <= EPS { return a; }
    let half = period * 0.5;
    while a - prev > half { a -= period; }
    while a - prev < -half { a += period; }
    a
}

fn wrap_signed(mut d: f64, period: f64) -> f64 {
    let half = period * 0.5;
    while d > half { d -= period; }
    while d < -half { d += period; }
    d
}

fn ordered_ring(ring: &[usize], uvs: &[(f64, f64)], period: f64) -> Option<Vec<(f64, f64, usize)>> {
    if ring.len() < 3 || ring.len() != uvs.len() { return None; }
    let first_u = uvs.first()?.0;
    let (mut total_du, mut prev_u) = (0.0_f64, first_u);
    for &(u, _) in uvs.iter().skip(1) { let uw = unwrap_period(u, prev_u, period); total_du += uw - prev_u; prev_u = uw; }
    total_du += unwrap_period(first_u, prev_u, period) - prev_u;
    let rev = total_du < 0.0;
    let n = ring.len();
    let mut out = Vec::with_capacity(n);
    let (mut cur, mut prev_raw) = (0.0_f64, if rev { uvs.last()?.0 } else { first_u });
    for step in 0..n {
        let idx = if rev { n - 1 - step } else { step };
        let id = *ring.get(idx)?;
        let (raw_u, v) = *uvs.get(idx)?;
        if step == 0 { cur = raw_u; } else { let d = wrap_signed(raw_u - prev_raw, period); cur = (cur + d).max(cur); prev_raw = raw_u; }
        out.push((cur, v, id));
    }
    Some(out)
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

pub(crate) type ClosedBand = (Vec<[usize; 3]>, Vec<usize>, Vec<(f64, f64)>);

pub(crate) fn zip_closed_band_ordered(
    r0: &[usize], p0: &[(f64, f64)], r1: &[usize], p1: &[(f64, f64)], period: f64,
) -> Option<ClosedBand> {
    let a0 = ordered_ring(r0, p0, period)?;
    let b0 = ordered_ring(r1, p1, period)?;
    let (na, nb, u_ref) = (a0.len(), b0.len(), a0.first()?.0);
    let (mut best_j, mut best_d) = (0_usize, f64::INFINITY);
    for (j, &(bu, _, _)) in b0.iter().enumerate() {
        let d = wrap_signed(bu - u_ref, period).abs();
        if d < best_d { best_d = d; best_j = j; }
    }
    let a: Vec<(f64, f64, usize)> = a0.into_iter().map(|(u, v, id)| (u - u_ref, v, id)).collect();
    let b_raw = b0.get(best_j)?.0;
    let b_off = wrap_signed(b_raw - u_ref, period) - b_raw;
    let (mut b, mut cur) = (Vec::with_capacity(nb), 0.0_f64);
    for step in 0..nb {
        let (raw_u, v, id) = *b0.get((best_j + step) % nb)?;
        if step == 0 { cur = raw_u + b_off; } else {
            let prev = b0.get((best_j + step - 1) % nb)?.0;
            let d = if (best_j + step) % nb == 0 { wrap_signed(raw_u - prev, period) } else { raw_u - prev };
            cur = (cur + d.max(0.0)).max(cur);
        }
        b.push((cur, v, id));
    }
    let (mut ids, mut uvs) = (Vec::with_capacity(na + nb), Vec::with_capacity(na + nb));
    for &(u, v, id) in &a { ids.push(id); uvs.push((u + u_ref, v)); }
    for &(u, v, id) in &b { ids.push(id); uvs.push((u + u_ref, v)); }
    let mut tris = Vec::with_capacity(na + nb);
    let (mut i, mut j) = (0_usize, 0_usize);
    while i < na || j < nb {
        let (ia, ib, nia, nib) = (i % na, na + (j % nb), (i + 1) % na, na + ((j + 1) % nb));
        let da = if i < na { a.get(nia)?.0 + if i + 1 == na { period } else { 0.0 } } else { f64::INFINITY };
        let db = if j < nb { b.get(nib - na)?.0 + if j + 1 == nb { period } else { 0.0 } } else { f64::INFINITY };
        if da <= db { tris.push([ia, nia, ib]); i += 1; } else { tris.push([ia, nib, ib]); j += 1; }
    }
    Some((tris, ids, uvs))
}

pub(crate) fn open_ordered_ring(
    ring: &[usize], uvs: &[(f64, f64)], cut: f64, period: f64,
) -> Option<Vec<(f64, f64, usize)>> {
    let ord = ordered_ring(ring, uvs, period)?;
    let n = ord.len();
    let shifted: Vec<_> = ord.into_iter().map(|(u, v, id)| ((u - cut).rem_euclid(period), v, id)).collect();
    let start = shifted.iter().enumerate().min_by(|a, b| a.1.0.total_cmp(&b.1.0))?.0;
    let (mut out, mut cur) = (Vec::with_capacity(n + 1), 0.0_f64);
    for step in 0..n {
        let (su, v, id) = *shifted.get((start + step) % n)?;
        if step == 0 { cur = su; } else {
            let prev = shifted.get((start + step - 1) % n)?.0;
            cur = (cur + wrap_signed(su - prev, period).max(0.0)).max(cur);
        }
        out.push((cur, v, id));
    }
    let first = *out.first()?;
    out.push((first.0 + period, first.1, first.2));
    Some(out)
}

fn split_tri_mids([a, b, c]: [usize; 3], mids: [Option<usize>; 3], out: &mut Vec<[usize; 3]>) {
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

fn orient_freeform(mut tris: Vec<[usize; 3]>, surf: &FreeformSurface, outward: bool, points: &[V3]) -> Vec<[usize; 3]> {
    let sign = if outward { 1.0 } else { -1.0 };
    let score: f64 = tris.iter().map(|&[a, b, c]| {
        let (pa, pb, pc) = (pt_at(points, a), pt_at(points, b), pt_at(points, c));
        let (u, v) = surf.project_uv((pa + pb + pc) * (1.0 / 3.0));
        (pb - pa).cross(pc - pa).dot(surf.normal(u, v) * sign)
    }).sum();
    if score < 0.0 { for tri in &mut tris { tri.swap(1, 2); } }
    tris
}

fn refine_freeform_tris(
    mut tris: Vec<[usize; 3]>, ids: &mut Vec<usize>, uvs: &mut Vec<(f64, f64)>,
    surf: &FreeformSurface, swap_uv: bool, points: &mut Vec<V3>,
) -> Vec<[usize; 3]> {
    let per_opt = if swap_uv { surf.v_period() } else { surf.u_period() };
    let max_du = per_opt.map_or(f64::INFINITY, |p| p * 0.05);
    let du_of = |a: f64, b: f64| per_opt.map_or(b - a, |p| wrap_signed(b - a, p));
    let mut diag = 0.0_f64;
    for &[a, b, c] in &tris {
        let (Some(&ia), Some(&ib), Some(&ic)) = (ids.get(a), ids.get(b), ids.get(c)) else { continue };
        let (pa, pb, pc) = (pt_at(points, ia), pt_at(points, ib), pt_at(points, ic));
        diag = diag.max((pb - pa).size()).max((pc - pb).size()).max((pa - pc).size());
    }
    let max_edge = (diag * 0.25).max(0.25);
    for _ in 0..4 {
        if tris.len() > 8192 { break; }
        let mut counts: HashMap<(usize, usize), usize> = HashMap::new();
        for &[a, b, c] in &tris {
            for (x, y) in [(a, b), (b, c), (c, a)] { *counts.entry((x.min(y), x.max(y))).or_insert(0) += 1; }
        }
        let mut mids: HashMap<(usize, usize), usize> = HashMap::new();
        for (&(x, y), &cnt) in &counts {
            if cnt != 2 { continue; }
            let (Some(&ux), Some(&uy)) = (uvs.get(x), uvs.get(y)) else { continue };
            let (Some(&ix), Some(&iy)) = (ids.get(x), ids.get(y)) else { continue };
            let (px, py) = (pt_at(points, ix), pt_at(points, iy));
            let len = (py - px).size();
            let du = du_of(ux.0, uy.0);
            if len <= max_edge && du.abs() <= max_du { continue; }
            let (mu, mv) = (ux.0 + du * 0.5, (ux.1 + uy.1) * 0.5);
            let Some(p) = (if swap_uv { surf.eval(mv, mu) } else { surf.eval(mu, mv) }) else { continue };
            if (p - (px + py) * 0.5).size() <= len * 0.01 && du.abs() <= max_du { continue; }
            let new_pool_id = points.len() + 1; points.push(p);
            let new_idx = ids.len(); ids.push(new_pool_id); uvs.push((mu, mv));
            let _ = mids.insert((x, y), new_idx);
        }
        if mids.is_empty() { break; }
        let mut next = Vec::with_capacity(tris.len() + mids.len() * 2);
        for tri in tris {
            let m = |x: usize, y: usize| mids.get(&(x.min(y), x.max(y))).copied();
            split_tri_mids(tri, [m(tri[0], tri[1]), m(tri[1], tri[2]), m(tri[2], tri[0])], &mut next);
        }
        tris = next;
    }
    tris
}

fn subdivide_span(tris: Vec<[usize; 3]>, start: usize, end: usize) -> Vec<[usize; 3]> {
    let mut out = Vec::with_capacity(tris.len());
    let in_span = |i: usize| i >= start && i < end;
    for [a, b, c] in tris {
        if in_span(a) && in_span(b) && in_span(c) { continue; }
        let split = [(a, b, c), (b, c, a), (c, a, b)].into_iter().find(|&(u, v, _)| in_span(u) && in_span(v) && u.abs_diff(v) > 1);
        let Some((u, v, opp)) = split else { out.push([a, b, c]); continue; };
        if u < v { for k in u..v { out.push([k, k + 1, opp]); } }
        else { let mut k = u; while k > v { out.push([k, k - 1, opp]); k -= 1; } }
    }
    out
}

fn map_tris(tris: Vec<[usize; 3]>, ids: &[usize]) -> Vec<[usize; 3]> {
    let mut out = Vec::with_capacity(tris.len());
    for [i0, i1, i2] in tris {
        if let (Some(&a), Some(&b), Some(&c)) = (ids.get(i0), ids.get(i1), ids.get(i2)) && a != b && b != c && c != a { out.push([a, b, c]); }
    }
    out
}

fn band_with_holes(
    rings: &[Vec<usize>], projected: &[(Vec<(f64, f64)>, f64)], pair: (usize, usize),
    per: f64, surf: &FreeformSurface, swap_uv: bool, points: &mut Vec<V3>,
) -> Option<Vec<[usize; 3]>> {
    let (w0, w1) = pair;
    let mut holes = Vec::new();
    for (idx, (pts, _)) in projected.iter().enumerate() {
        if idx == w0 || idx == w1 { continue; }
        let umin = pts.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let umax = pts.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        holes.push((umin.rem_euclid(per), umax.rem_euclid(per), idx));
    }
    let cut = (0..64_u32).map(|k| f64::from(k) * (per / 64.0)).max_by(|&a, &b| {
        let gap = |c: f64| holes.iter().map(|&(lo, hi, _)| {
            if lo <= hi {
                if c >= lo && c <= hi { -(c - lo).min(hi - c) } else { (c - lo).abs().min((c - hi).abs()).min((c + per - hi).abs()).min((lo + per - c).abs()) }
            } else if c >= lo || c <= hi {
                -((if c >= lo { c - lo } else { c + per - lo }).min(if c <= hi { hi - c } else { hi + per - c }))
            } else { (lo - c).min(c - hi) }
        }).fold(f64::INFINITY, f64::min);
        gap(a).total_cmp(&gap(b))
    }).unwrap_or(0.0);
    let shift = |u: f64| (u - cut).rem_euclid(per);
    let a = open_ordered_ring(rings.get(w0)?, &projected.get(w0)?.0, cut, per)?;
    let b = open_ordered_ring(rings.get(w1)?, &projected.get(w1)?.0, cut, per)?;
    let va = a.iter().map(|p| p.1).sum::<f64>() / f64::from(u32::try_from(a.len()).unwrap_or(1));
    let vb = b.iter().map(|p| p.1).sum::<f64>() / f64::from(u32::try_from(b.len()).unwrap_or(1));
    let (lo, hi) = if va <= vb { (a, b) } else { (b, a) };
    let (n_lo, n_hi) = (lo.len(), hi.len());
    let (mut ids, mut uvs) = (Vec::with_capacity(n_lo + n_hi), Vec::with_capacity(n_lo + n_hi));
    for &(u, v, id) in &lo { ids.push(id); uvs.push((u + cut, v)); }
    for &(u, v, id) in hi.iter().rev() { ids.push(id); uvs.push((u + cut, v)); }
    let mut coords: Vec<[f64; 2]> = uvs.iter().map(|&(u, v)| [u - cut, v]).collect();
    let mut hole_indices = Vec::with_capacity(holes.len());
    for (_, _, idx) in holes {
        let r = rings.get(idx)?;
        if r.len() < 3 { continue; }
        let (pts, _) = projected.get(idx)?;
        let mean_u = pts.iter().map(|p| p.0).sum::<f64>() / u32::try_from(pts.len()).map_or(1.0, f64::from);
        let du = shift(mean_u) - mean_u;
        let (mut h_ids, mut h_pts): (Vec<_>, Vec<_>) = (r.clone(), pts.iter().map(|&(u, v)| (u + du, v)).collect());
        if signed_area_2d(&h_pts) > 0.0 { h_ids.reverse(); h_pts.reverse(); }
        hole_indices.push(coords.len()); ids.extend(h_ids);
        uvs.extend(h_pts.iter().map(|&(u, v)| (u + cut, v)));
        coords.extend(h_pts.into_iter().map(|(u, v)| [u, v]));
    }
    let raw_tris: Vec<[usize; 3]> = earcut_polygon(&coords, &hole_indices).as_chunks::<3>().0.to_vec();
    let split = subdivide_span(subdivide_span(raw_tris, 0, n_lo), n_lo, n_lo + n_hi);
    let out = map_tris(refine_freeform_tris(split, &mut ids, &mut uvs, surf, swap_uv, points), &ids);
    (!out.is_empty()).then_some(out)
}

pub(crate) fn triangulate_freeform_face(
    surf: &FreeformSurface, outward: bool, rings: &[Vec<usize>], points: &mut Vec<V3>,
) -> Option<Vec<[usize; 3]>> {
    if rings.is_empty() { return None; }
    let (u_per, v_per) = (surf.u_period(), surf.v_period());
    let swap_uv = u_per.is_none() && v_per.is_some();
    let period = if swap_uv { v_per } else { u_per };
    let mut projected = Vec::with_capacity(rings.len());
    for ring in rings {
        let (mut uv_ring, mut prev_u, mut total_du) = (Vec::with_capacity(ring.len()), None, 0.0);
        for &id in ring {
            let (ru, rv) = surf.project_uv(pt_at(points, id));
            let (raw_u, v) = if swap_uv { (rv, ru) } else { (ru, rv) };
            let u = match (prev_u, period) {
                (Some(pu), Some(per)) => { let uw = unwrap_period(raw_u, pu, per); total_du += uw - pu; uw }
                _ => raw_u,
            };
            prev_u = Some(u); uv_ring.push((u, v));
        }
        if let (Some(per), Some(first), Some(last)) = (period, uv_ring.first(), uv_ring.last()) {
            total_du += unwrap_period(first.0, last.0, per) - last.0;
        }
        projected.push((uv_ring, total_du));
    }
    if let Some(per) = period {
        let wraps: Vec<usize> = projected.iter().enumerate().filter(|(_, (_, du))| du.abs() > per * 0.5).map(|(i, _)| i).collect();
        if let [w0, w1] = wraps.as_slice() && let (Some(r0), Some(r1), Some((p0, _)), Some((p1, _))) = (rings.get(*w0), rings.get(*w1), projected.get(*w0), projected.get(*w1)) {
            if rings.len() == 2 {
                if let Some((tris, mut ids, mut uvs)) = zip_closed_band_ordered(r0, p0, r1, p1, per) {
                    let out = map_tris(refine_freeform_tris(tris, &mut ids, &mut uvs, surf, swap_uv, points), &ids);
                    if !out.is_empty() { return Some(orient_freeform(out, surf, outward, points)); }
                }
            } else if let Some(out) = band_with_holes(rings, &projected, (*w0, *w1), per, surf, swap_uv, points) {
                return Some(orient_freeform(out, surf, outward, points));
            }
        }
    }
    let best = projected.iter().enumerate().max_by(|a, b| signed_area_2d(&a.1.0).abs().total_cmp(&signed_area_2d(&b.1.0).abs()))?.0;
    let (mut ids, mut uvs) = (rings.get(best)?.clone(), projected.get(best)?.0.clone());
    if signed_area_2d(&uvs) < 0.0 { ids.reverse(); uvs.reverse(); }
    let raw_tris = if rings.len() == 1 && let Some(zt) = zip_open_band(&ids, &uvs) { zt } else {
        let mut coords: Vec<[f64; 2]> = uvs.iter().map(|&(u, v)| [u, v]).collect();
        let mut hole_indices = Vec::with_capacity(rings.len().saturating_sub(1));
        for (idx, (r, (p, _))) in rings.iter().zip(&projected).enumerate() {
            if idx == best || r.len() < 3 { continue; }
            hole_indices.push(coords.len());
            let (mut h_ids, mut h_uvs) = (r.clone(), p.clone());
            if signed_area_2d(&h_uvs) > 0.0 { h_ids.reverse(); h_uvs.reverse(); }
            ids.extend(h_ids); coords.extend(h_uvs.iter().map(|&(u, v)| [u, v])); uvs.extend(h_uvs);
        }
        earcut_polygon(&coords, &hole_indices).as_chunks::<3>().0.to_vec()
    };
    let out = map_tris(refine_freeform_tris(raw_tris, &mut ids, &mut uvs, surf, swap_uv, points), &ids);
    (!out.is_empty()).then(|| orient_freeform(out, surf, outward, points))
}
