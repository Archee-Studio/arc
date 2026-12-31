use std::collections::{BTreeMap, BTreeSet};

use arc_kernel::mesh::{Brep, Edge, Face, Shell};
use arc_kernel::solid::V3;

use crate::mcad::step::seam::insert_periodic_seams;
use crate::mcad::step::unify_geom::{
    EPS_MATCH, EPS_THETA, RadialFace, aabbs_touch, aligned_outward, exact_poly_match,
    plane_world_normal, radial_face, same_domain,
};

const MAX_PASSES: usize = 64;

fn resolve_remap(remap: &BTreeMap<usize, (usize, bool)>, mut ei: usize) -> (usize, bool) {
    let mut flip = false;
    let mut seen = BTreeSet::new();
    while let Some(&(next, f)) = remap.get(&ei) {
        if !seen.insert(ei) {
            break;
        }
        ei = next;
        flip ^= f;
    }
    (ei, flip)
}

fn apply_remap(shell: &mut Shell, remap: &BTreeMap<usize, (usize, bool)>) {
    if remap.is_empty() {
        return;
    }
    for face in &mut shell.faces {
        for ring in &mut face.loops {
            for item in ring {
                let (ne, flip) = resolve_remap(remap, item.0);
                *item = (ne, item.1 ^ flip);
            }
        }
    }
}

#[derive(Default)]
struct ContactEdit {
    drop_a: BTreeSet<usize>,
    drop_b: BTreeSet<usize>,
    replace_a: BTreeMap<usize, Vec<Vec<(usize, bool)>>>,
    replace_b: BTreeMap<usize, Vec<Vec<(usize, bool)>>>,
    add_faces: Vec<Face>,
    remap: BTreeMap<usize, (usize, bool)>,
    matched: usize,
}

fn record_weld(remap: &mut BTreeMap<usize, (usize, bool)>, from: usize, to: usize, flip: bool) {
    if from != to {
        let (rt, ft) = resolve_remap(remap, to);
        if from != rt {
            remap.insert(from, (rt, flip ^ ft));
        }
    }
}

fn radial_edit(
    fi: usize,
    fj: usize,
    fa: &Face,
    fb: &Face,
    ra: RadialFace,
    rb: RadialFace,
    edit: &mut ContactEdit,
) -> bool {
    if (ra.origin - rb.origin).cross(ra.normal).size() > EPS_MATCH {
        return false;
    }
    let (a_lo, a_hi) = (ra.r_in(), ra.r_out());
    let (b_lo, b_hi) = (rb.r_in(), rb.r_out());
    if a_lo.max(b_lo) + EPS_MATCH >= a_hi.min(b_hi) {
        return false;
    }
    let same_out = (a_hi - b_hi).abs() <= EPS_MATCH;
    let same_in = (a_lo - b_lo).abs() <= EPS_MATCH;

    if same_out && same_in {
        record_weld(&mut edit.remap, rb.outer.0, ra.outer.0, ra.outer.1 == rb.outer.1);
        if let (Some(ia), Some(ib)) = (ra.inner, rb.inner) {
            record_weld(&mut edit.remap, ib.0, ia.0, ia.1 == ib.1);
        }
        edit.drop_a.insert(fi);
        edit.drop_b.insert(fj);
        edit.matched += 1;
        return true;
    }
    if same_out {
        record_weld(&mut edit.remap, rb.outer.0, ra.outer.0, ra.outer.1 == rb.outer.1);
        let (keep_a, outer_opt, inner_opt) = if a_lo < b_lo {
            (true, rb.inner, ra.inner)
        } else {
            (false, ra.inner, rb.inner)
        };
        let Some((oe, os, _)) = outer_opt else { return false };
        let mut loops = vec![vec![(oe, os)]];
        if let Some((ie, is, _)) = inner_opt {
            loops.push(vec![(ie, is)]);
        }
        if keep_a {
            edit.replace_a.insert(fi, loops);
            edit.drop_b.insert(fj);
        } else {
            edit.replace_b.insert(fj, loops);
            edit.drop_a.insert(fi);
        }
        edit.matched += 1;
        return true;
    }
    if same_in {
        if let (Some(ia), Some(ib)) = (ra.inner, rb.inner) {
            record_weld(&mut edit.remap, ib.0, ia.0, ia.1 == ib.1);
        }
        let pair = vec![vec![(ra.outer.0, ra.outer.1)], vec![(rb.outer.0, rb.outer.1)]];
        if a_hi > b_hi {
            edit.replace_a.insert(fi, pair);
            edit.drop_b.insert(fj);
        } else {
            edit.replace_b.insert(fj, pair);
            edit.drop_a.insert(fi);
        }
        edit.matched += 1;
        return true;
    }
    let outer_pair = vec![vec![(ra.outer.0, ra.outer.1)], vec![(rb.outer.0, rb.outer.1)]];
    if a_lo < b_lo && a_hi > b_hi {
        let Some((ib_e, ib_s, _)) = rb.inner else { return false };
        edit.replace_a.insert(fi, outer_pair);
        let mut inner_loops = vec![vec![(ib_e, ib_s)]];
        if let Some((ia_e, ia_s, _)) = ra.inner {
            inner_loops.push(vec![(ia_e, ia_s)]);
        }
        edit.add_faces.push(Face { surface: fa.surface, outward: fa.outward, loops: inner_loops });
        edit.drop_b.insert(fj);
        edit.matched += 1;
        return true;
    }
    if b_lo < a_lo && b_hi > a_hi {
        let Some((ia_e, ia_s, _)) = ra.inner else { return false };
        edit.replace_b.insert(fj, outer_pair);
        let mut inner_loops = vec![vec![(ia_e, ia_s)]];
        if let Some((ib_e, ib_s, _)) = rb.inner {
            inner_loops.push(vec![(ib_e, ib_s)]);
        }
        edit.add_faces.push(Face { surface: fb.surface, outward: fb.outward, loops: inner_loops });
        edit.drop_a.insert(fi);
        edit.matched += 1;
        return true;
    }
    if a_hi > b_hi && a_lo > b_lo {
        let Some((ia_e, ia_s, _)) = ra.inner else { return false };
        edit.replace_a.insert(fi, outer_pair);
        let mut b_loops = vec![vec![(ia_e, ia_s)]];
        if let Some((ib_e, ib_s, _)) = rb.inner {
            b_loops.push(vec![(ib_e, ib_s)]);
        }
        edit.replace_b.insert(fj, b_loops);
        edit.matched += 1;
        return true;
    }
    if b_hi > a_hi && b_lo > a_lo {
        let Some((ib_e, ib_s, _)) = rb.inner else { return false };
        edit.replace_b.insert(fj, outer_pair);
        let mut a_loops = vec![vec![(ib_e, ib_s)]];
        if let Some((ia_e, ia_s, _)) = ra.inner {
            a_loops.push(vec![(ia_e, ia_s)]);
        }
        edit.replace_a.insert(fi, a_loops);
        edit.matched += 1;
        return true;
    }
    false
}

fn try_merge_pair(sa: &Shell, sb: &Shell, edges: &[Edge], corners: &[V3]) -> Option<Shell> {
    if sa.volume <= 0.0 || sb.volume <= 0.0 || !aabbs_touch(sa.low, sa.high, sb.low, sb.high) {
        return None;
    }
    let mut edit = ContactEdit::default();
    for (fi, fa) in sa.faces.iter().enumerate() {
        let Some(wn_a) = plane_world_normal(fa) else {
            continue;
        };
        for (fj, fb) in sb.faces.iter().enumerate() {
            if edit.drop_a.contains(&fi) || edit.drop_b.contains(&fj) || !same_domain(fa.surface, fb.surface) {
                continue;
            }
            let Some(wn_b) = plane_world_normal(fb) else {
                continue;
            };
            if wn_a.dot(wn_b) > -(1.0 - EPS_THETA) {
                continue;
            }
            if let (Some(ra), Some(rb)) = (radial_face(fa, edges), radial_face(fb, edges)) {
                let _ = radial_edit(fi, fj, fa, fb, ra, rb, &mut edit);
            } else if let Some(welds) = exact_poly_match(fa, fb, edges, corners) {
                for (from, to, flip) in welds {
                    record_weld(&mut edit.remap, from, to, flip);
                }
                edit.drop_a.insert(fi);
                edit.drop_b.insert(fj);
                edit.matched += 1;
            }
        }
    }
    if edit.matched == 0 {
        return None;
    }
    let mut faces = Vec::with_capacity(sa.faces.len() + sb.faces.len());
    for (fi, fa) in sa.faces.iter().enumerate() {
        if !edit.drop_a.contains(&fi) {
            let loops = edit.replace_a.remove(&fi).unwrap_or_else(|| fa.loops.clone());
            faces.push(Face { surface: fa.surface, outward: fa.outward, loops });
        }
    }
    for (fj, fb) in sb.faces.iter().enumerate() {
        if !edit.drop_b.contains(&fj) {
            let loops = edit.replace_b.remove(&fj).unwrap_or_else(|| fb.loops.clone());
            faces.push(Face { surface: fb.surface, outward: fb.outward, loops });
        }
    }
    faces.extend(edit.add_faces);
    let low = V3::new(sa.low.x.min(sb.low.x), sa.low.y.min(sb.low.y), sa.low.z.min(sb.low.z));
    let high = V3::new(sa.high.x.max(sb.high.x), sa.high.y.max(sb.high.y), sa.high.z.max(sb.high.z));
    let mut merged = Shell { faces, volume: sa.volume + sb.volume, low, high };
    apply_remap(&mut merged, &edit.remap);
    unify_same_domain_faces(&mut merged, edges);
    Some(merged)
}

fn shared_opposite_edges(fa: &Face, fb: &Face) -> Vec<usize> {
    let mut counts: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
    for ring in &fa.loops {
        for &(ei, s) in ring {
            let entry = counts.entry(ei).or_insert((0, 0));
            entry.0 += if s { 1 } else { 100 };
        }
    }
    for ring in &fb.loops {
        for &(ei, s) in ring {
            let entry = counts.entry(ei).or_insert((0, 0));
            entry.1 += if s { 1 } else { 100 };
        }
    }
    counts
        .into_iter()
        .filter_map(|(ei, (a, b))| ((a == 1 && b == 100) || (a == 100 && b == 1)).then_some(ei))
        .collect()
}

fn stitch_loops(directed: &[(usize, bool)], edges: &[Edge]) -> Option<Vec<Vec<(usize, bool)>>> {
    let mut remaining: Vec<Option<(usize, bool)>> = directed.iter().copied().map(Some).collect();
    let mut loops = Vec::new();
    while let Some(start_idx) = remaining.iter().position(Option::is_some) {
        let Some((first_e, first_s)) = remaining.get_mut(start_idx).and_then(Option::take) else {
            break;
        };
        let e0 = edges.get(first_e)?;
        let (start_v, mut cur_v) = if first_s { e0.ends } else { (e0.ends.1, e0.ends.0) };
        let mut ring = vec![(first_e, first_s)];
        while cur_v != start_v {
            let next_pos = remaining.iter().position(|item| {
                item.and_then(|(ei, s)| {
                    let e = edges.get(ei)?;
                    let head = if s { e.ends.0 } else { e.ends.1 };
                    (head == cur_v).then_some(())
                })
                .is_some()
            })?;
            let (ne, ns) = remaining.get_mut(next_pos).and_then(Option::take)?;
            let e = edges.get(ne)?;
            cur_v = if ns { e.ends.1 } else { e.ends.0 };
            ring.push((ne, ns));
        }
        loops.push(ring);
    }
    Some(loops)
}

fn merge_two_faces(fa: &Face, fb: &Face, edges: &[Edge]) -> Option<Face> {
    if !same_domain(fa.surface, fb.surface) || !aligned_outward(fa, fb) {
        return None;
    }
    let shared = shared_opposite_edges(fa, fb);
    if shared.is_empty() {
        return None;
    }
    let drop_set: BTreeSet<usize> = shared.into_iter().collect();
    let mut kept_loops = Vec::new();
    let mut open_edges = Vec::new();
    for ring in fa.loops.iter().chain(&fb.loops) {
        if ring.len() == 1 && drop_set.contains(&ring.first()?.0) {
            continue;
        }
        if ring.iter().all(|(ei, _)| !drop_set.contains(ei)) {
            kept_loops.push(ring.clone());
        } else {
            open_edges.extend(ring.iter().copied().filter(|(ei, _)| !drop_set.contains(ei)));
        }
    }
    if !open_edges.is_empty() {
        kept_loops.extend(stitch_loops(&open_edges, edges)?);
    }
    (!kept_loops.is_empty()).then_some(Face {
        surface: fa.surface,
        outward: fa.outward,
        loops: kept_loops,
    })
}

fn unify_same_domain_faces(shell: &mut Shell, edges: &[Edge]) {
    let mut changed = true;
    let mut passes = 0;
    while changed && passes < MAX_PASSES {
        changed = false;
        passes += 1;
        let n = shell.faces.len();
        'search: for i in 0..n {
            for j in (i + 1)..n {
                let (Some(fa), Some(fb)) = (shell.faces.get(i), shell.faces.get(j)) else {
                    continue;
                };
                if let Some(merged) = merge_two_faces(fa, fb, edges) {
                    if let Some(slot) = shell.faces.get_mut(i) {
                        *slot = merged;
                    }
                    let _ = shell.faces.remove(j);
                    changed = true;
                    break 'search;
                }
            }
        }
    }
}

fn shell_is_manifold_euler(shell: &Shell, brep_template: &Brep, expected_vol: f64) -> bool {
    if expected_vol > 0.0 && (shell.volume - expected_vol).abs() / expected_vol.max(1e-9) >= 1e-4 {
        return false;
    }
    let mut trial = Brep {
        corners: brep_template.corners.clone(),
        edges: brep_template.edges.clone(),
        shells: vec![shell.clone()],
    };
    insert_periodic_seams(&mut trial);
    let Some(checked) = trial.shells.first() else {
        return false;
    };
    if checked.faces.is_empty() {
        return false;
    }
    let mut uses: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
    let mut verts: BTreeSet<usize> = BTreeSet::new();
    let mut total_loops = 0_usize;
    for face in &checked.faces {
        if face.loops.is_empty() {
            return false;
        }
        total_loops += face.loops.len();
        for ring in &face.loops {
            if ring.is_empty() {
                return false;
            }
            for &(ei, sense) in ring {
                let Some(edge) = trial.edges.get(ei) else {
                    return false;
                };
                verts.insert(edge.ends.0);
                verts.insert(edge.ends.1);
                let entry = uses.entry(ei).or_insert((0, 0));
                if sense { entry.0 += 1; } else { entry.1 += 1; }
            }
        }
    }
    if uses.values().any(|&(t, f)| t != 1 || f != 1) {
        return false;
    }
    let v = i64::try_from(verts.len()).unwrap_or(0);
    let e = i64::try_from(uses.len()).unwrap_or(0);
    let f = i64::try_from(checked.faces.len()).unwrap_or(0);
    let l = i64::try_from(total_loops).unwrap_or(0);
    let chi = v - e + 2 * f - l;
    chi <= 2 && chi.rem_euclid(2) == 0
}

pub(crate) fn unify_shells(brep: &mut Brep) -> usize {
    let mut merges = 0_usize;
    let mut changed = true;
    while changed && brep.shells.len() >= 2 {
        changed = false;
        let count = brep.shells.len();
        'outer: for i in 0..count {
            for j in (i + 1)..count {
                let (Some(sa), Some(sb)) = (brep.shells.get(i), brep.shells.get(j)) else {
                    continue;
                };
                let Some(candidate) = try_merge_pair(sa, sb, &brep.edges, &brep.corners) else {
                    continue;
                };
                let expected_vol = sa.volume + sb.volume;
                if !shell_is_manifold_euler(&candidate, brep, expected_vol) {
                    continue;
                }
                if let Some(slot) = brep.shells.get_mut(i) {
                    *slot = candidate;
                }
                let _ = brep.shells.remove(j);
                merges += 1;
                changed = true;
                break 'outer;
            }
        }
    }
    for shell in &mut brep.shells {
        unify_same_domain_faces(shell, &brep.edges);
    }
    merges
}
