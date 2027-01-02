use arc_kernel::mesh::earcut_polygon;
use arc_kernel::solid::V3;
use crate::mcad::step::read_env::FastMap;
use crate::mcad::step::surfaces::FreeformSurface;
use crate::mcad::step::tess_refine::{restore_collinear, zip_open_band};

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

fn orient_freeform_indices(
    mut tris: Vec<[usize; 3]>,
    ids: &[usize],
    uvs: &[(f64, f64)],
    surf: &FreeformSurface,
    outward: bool,
    points: &[V3],
) -> Vec<[usize; 3]> {
    let sign = if outward { 1.0 } else { -1.0 };
    let stride = (tris.len() / 64).max(1);
    let score: f64 = tris.iter().step_by(stride).map(|&[i0, i1, i2]| {
        let (Some(&a), Some(&b), Some(&c)) = (ids.get(i0), ids.get(i1), ids.get(i2)) else { return 0.0 };
        let (Some(&u0), Some(&u1), Some(&u2)) = (uvs.get(i0), uvs.get(i1), uvs.get(i2)) else { return 0.0 };
        let (pa, pb, pc) = (pt_at(points, a), pt_at(points, b), pt_at(points, c));
        let (mu, mv) = ((u0.0 + u1.0 + u2.0) / 3.0, (u0.1 + u1.1 + u2.1) / 3.0);
        (pb - pa).cross(pc - pa).dot(surf.normal(mu, mv) * sign)
    }).sum();
    if score < 0.0 { for tri in &mut tris { tri.swap(1, 2); } }
    tris
}

fn refine_freeform_tris(
    mut tris: Vec<[usize; 3]>, ids: &mut Vec<usize>, uvs: &mut Vec<(f64, f64)>,
    surf: &FreeformSurface, swap_uv: bool, exact_uv: bool, points: &mut Vec<V3>,
) -> Vec<[usize; 3]> {
    let per_opt = if exact_uv { None } else if swap_uv { surf.v_period() } else { surf.u_period() };
    let max_du = per_opt.map_or(f64::INFINITY, |p| p * 0.05);
    let du_of = |a: f64, b: f64| per_opt.map_or(b - a, |p| wrap_signed(b - a, p));
    let seam_u = exact_uv.then(|| surf.u_period()).flatten().map(|p| p * 0.5);
    let seam_v = exact_uv.then(|| surf.v_period()).flatten().map(|p| p * 0.5);
    let mut diag = 0.0_f64;
    for &[a, b, c] in &tris {
        let (Some(&ia), Some(&ib), Some(&ic)) = (ids.get(a), ids.get(b), ids.get(c)) else { continue };
        let (pa, pb, pc) = (pt_at(points, ia), pt_at(points, ib), pt_at(points, ic));
        diag = diag.max((pb - pa).size()).max((pc - pb).size()).max((pa - pc).size());
    }
    let n_orig = ids.len();
    let max_edge = (diag * 0.25).max(0.25);
    let max_tris = 2_048_usize;
    for _ in 0..3 {
        if tris.len() >= max_tris { break; }
        let mut counts: FastMap<(usize, usize), u8> = FastMap::default();
        counts.reserve(tris.len().saturating_mul(2));
        for &[a, b, c] in &tris {
            for (x, y) in [(a, b), (b, c), (c, a)] {
                let e = counts.entry((x.min(y), x.max(y))).or_insert(0);
                *e = e.saturating_add(1);
            }
        }
        let mut mids: FastMap<(usize, usize), usize> = FastMap::default();
        for (&(x, y), &cnt) in &counts {
            if cnt != 2 { continue; }
            let (Some(&ux), Some(&uy)) = (uvs.get(x), uvs.get(y)) else { continue };
            let (Some(&ix), Some(&iy)) = (ids.get(x), ids.get(y)) else { continue };
            let (px, py) = (pt_at(points, ix), pt_at(points, iy));
            let len = (py - px).size();
            let du = du_of(ux.0, uy.0);
            let dv = uy.1 - ux.1;
            let bnd_chord = exact_uv && x < n_orig && y < n_orig && (x.abs_diff(y) > 1);
            let crosses_seam = seam_u.is_some_and(|h| du.abs() >= h) || seam_v.is_some_and(|h| dv.abs() >= h);
            if !crosses_seam && !bnd_chord && len <= max_edge && du.abs() <= max_du { continue; }
            let (mu, mv) = (ux.0 + du * 0.5, (ux.1 + uy.1) * 0.5);
            let Some(p) = (if swap_uv { surf.eval(mv, mu) } else { surf.eval(mu, mv) }) else { continue };
            if !crosses_seam && !bnd_chord && (p - (px + py) * 0.5).size() <= len * 0.01 && du.abs() <= max_du { continue; }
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
    per: f64, surf: &FreeformSurface, flags: (bool, bool), points: &mut Vec<V3>,
) -> Option<Vec<[usize; 3]>> {
    let (swap_uv, outward) = flags;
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
    let refined = refine_freeform_tris(split, &mut ids, &mut uvs, surf, swap_uv, false, points);
    let oriented = if swap_uv {
        let suvs: Vec<(f64, f64)> = uvs.iter().map(|&(u, v)| (v, u)).collect();
        orient_freeform_indices(refined, &ids, &suvs, surf, outward, points)
    } else {
        orient_freeform_indices(refined, &ids, &uvs, surf, outward, points)
    };
    let out = map_tris(oriented, &ids);
    (!out.is_empty()).then_some(out)
}

pub(crate) fn triangulate_freeform_face_with_uvs(
    surf: &FreeformSurface,
    outward: bool,
    rings: &[Vec<usize>],
    ring_uvs: &[Vec<(f64, f64)>],
    points: &mut Vec<V3>,
) -> Option<Vec<[usize; 3]>> {
    if rings.is_empty() || rings.len() != ring_uvs.len() { return None; }
    let best = ring_uvs.iter().enumerate().max_by(|a, b| signed_area_2d(a.1).abs().total_cmp(&signed_area_2d(b.1).abs()))?.0;
    let best_area = signed_area_2d(ring_uvs.get(best)?).abs();
    let (mut umin, mut umax, mut vmin, mut vmax) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    for &(u, v) in ring_uvs.get(best)? { umin = umin.min(u); umax = umax.max(u); vmin = vmin.min(v); vmax = vmax.max(v); }
    if best_area <= ((umax - umin) * (vmax - vmin)).max(1e-12) * 1e-4 { return None; }
    let (mut ids, mut uvs) = (rings.get(best)?.clone(), ring_uvs.get(best)?.clone());
    if signed_area_2d(&uvs) < 0.0 { ids.reverse(); uvs.reverse(); }
    let mut ring_spans = vec![(0_usize, ids.len())];
    let mut coords: Vec<[f64; 2]> = uvs.iter().map(|&(u, v)| [u, v]).collect();
    let mut hole_indices = Vec::with_capacity(rings.len().saturating_sub(1));
    for (idx, (r, p)) in rings.iter().zip(ring_uvs).enumerate() {
        if idx == best || r.len() < 3 { continue; }
        let start = coords.len();
        hole_indices.push(start);
        ring_spans.push((start, r.len()));
        let (mut h_ids, mut h_uvs) = (r.clone(), p.clone());
        if signed_area_2d(&h_uvs) > 0.0 { h_ids.reverse(); h_uvs.reverse(); }
        ids.extend(h_ids); coords.extend(h_uvs.iter().map(|&(u, v)| [u, v])); uvs.extend(h_uvs);
    }
    let mut raw_tris: Vec<[usize; 3]> = earcut_polygon(&coords, &hole_indices).as_chunks::<3>().0.to_vec();
    restore_collinear(&mut raw_tris, ids.len(), &ring_spans);
    let expected_open: usize = ring_spans.iter().map(|&(_, l)| l).sum();
    let mut bcounts: FastMap<(usize, usize), u8> = FastMap::default();
    for &[a, b, c] in &raw_tris {
        for (x, y) in [(a, b), (b, c), (c, a)] {
            let e = bcounts.entry((x.min(y), x.max(y))).or_insert(0);
            *e = e.saturating_add(1);
        }
    }
    let actual_open = bcounts.values().filter(|&&c| c == 1).count();
    if actual_open != expected_open {
        return None;
    }
    let refined = refine_freeform_tris(raw_tris, &mut ids, &mut uvs, surf, false, true, points);
    let oriented = orient_freeform_indices(refined, &ids, &uvs, surf, outward, points);
    let out = map_tris(oriented, &ids);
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
                    let refined = refine_freeform_tris(tris, &mut ids, &mut uvs, surf, swap_uv, false, points);
                    let oriented = if swap_uv {
                        let suvs: Vec<(f64, f64)> = uvs.iter().map(|&(u, v)| (v, u)).collect();
                        orient_freeform_indices(refined, &ids, &suvs, surf, outward, points)
                    } else {
                        orient_freeform_indices(refined, &ids, &uvs, surf, outward, points)
                    };
                    let out = map_tris(oriented, &ids);
                    if !out.is_empty() { return Some(out); }
                }
            } else if let Some(out) = band_with_holes(rings, &projected, (*w0, *w1), per, surf, (swap_uv, outward), points) {
                return Some(out);
            }
        }
    }
    let best = projected.iter().enumerate().max_by(|a, b| signed_area_2d(&a.1.0).abs().total_cmp(&signed_area_2d(&b.1.0).abs()))?.0;
    let (mut ids, mut uvs) = (rings.get(best)?.clone(), projected.get(best)?.0.clone());
    if signed_area_2d(&uvs) < 0.0 { ids.reverse(); uvs.reverse(); }
    let raw_tris = if rings.len() == 1 && let Some(zt) = zip_open_band(&ids, &uvs) { zt } else {
        let mut ring_spans = vec![(0_usize, ids.len())];
        let mut coords: Vec<[f64; 2]> = uvs.iter().map(|&(u, v)| [u, v]).collect();
        let mut hole_indices = Vec::with_capacity(rings.len().saturating_sub(1));
        for (idx, (r, (p, _))) in rings.iter().zip(&projected).enumerate() {
            if idx == best || r.len() < 3 { continue; }
            let start = coords.len();
            hole_indices.push(start);
            ring_spans.push((start, r.len()));
            let (mut h_ids, mut h_uvs) = (r.clone(), p.clone());
            if signed_area_2d(&h_uvs) > 0.0 { h_ids.reverse(); h_uvs.reverse(); }
            ids.extend(h_ids); coords.extend(h_uvs.iter().map(|&(u, v)| [u, v])); uvs.extend(h_uvs);
        }
        let mut rt: Vec<[usize; 3]> = earcut_polygon(&coords, &hole_indices).as_chunks::<3>().0.to_vec();
        restore_collinear(&mut rt, ids.len(), &ring_spans);
        rt
    };
    let refined = refine_freeform_tris(raw_tris, &mut ids, &mut uvs, surf, swap_uv, false, points);
    let oriented = if swap_uv {
        let suvs: Vec<(f64, f64)> = uvs.iter().map(|&(u, v)| (v, u)).collect();
        orient_freeform_indices(refined, &ids, &suvs, surf, outward, points)
    } else {
        orient_freeform_indices(refined, &ids, &uvs, surf, outward, points)
    };
    let out = map_tris(oriented, &ids);
    (!out.is_empty()).then_some(out)
}
