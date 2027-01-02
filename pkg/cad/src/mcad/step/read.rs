use std::collections::BTreeMap;

use arc_kernel::geom::{Aabb3, TopoId, Vec3};
use arc_kernel::mesh::{Surface, TriMesh};
use arc_kernel::solid::V3;

use crate::mcad::error::StepError;
use crate::mcad::step::assembly::expand_assembly;
use crate::mcad::step::curves::stitch_open_fragments;
use crate::mcad::step::parse::{parse_entity_ref, parse_step, split_top_level_csv, strip_parens, unquote_step_str};
pub use crate::mcad::step::read_env::StepSurfaceCounts;
use crate::mcad::step::read_env::{
    parse_bool, parse_ref_list, parse_usize_list, strip_comments, Env, FastMap, Pool,
};
use crate::mcad::step::read_env_geom::StepSurface;
use crate::mcad::step::surfaces_tess::{triangulate_freeform_face, triangulate_freeform_face_with_uvs};
use crate::mcad::step::tess::triangulate_face_with_hints;
use crate::mcad::step::repair::{harmonize_winding, split_t_junctions, weld_open_vertices};
use crate::mcad::step::repair_holes::{cap_small_holes, dedup_exact_nm_tris};
use crate::mcad::step::tess_refine::{sphere_tris, torus_tris};
use crate::mcad::step::units::UnitTable;

#[derive(Debug, Clone)]
pub struct StepReadPart {
    pub name: String,
    pub mesh: TriMesh,
    pub volume: f64,
    pub bounds: Option<Aabb3>,
    pub surfaces: StepSurfaceCounts,
    pub is_tessellated: bool,
}

#[derive(Debug, Clone)]
pub struct StepReadResult {
    pub schema: String,
    pub file_name: String,
    pub parts: Vec<StepReadPart>,
    pub total_volume: f64,
    pub bounds: Option<Aabb3>,
    pub surfaces: StepSurfaceCounts,
    pub entity_count: usize,
}

fn push_tris(mesh: &mut TriMesh, pool: &Pool, tris: &[[usize; 3]], tag: TopoId) -> Result<(), StepError> {
    let mut remap: Vec<u32> = vec![u32::MAX; pool.points.len().saturating_add(1)];
    for &[a, b, c] in tris {
        if a == b || b == c || c == a {
            continue;
        }
        let mut idx = [0_u32; 3];
        for (slot, id1) in idx.iter_mut().zip([a, b, c]) {
            let vi = match remap.get(id1).copied() {
                Some(v) if v != u32::MAX => v,
                Some(_) => {
                    let p = pool.get(id1);
                    let v = mesh.push_vertex(Vec3::new(p.x, p.y, p.z))?;
                    if let Some(cell) = remap.get_mut(id1) {
                        *cell = v;
                    }
                    v
                }
                None => {
                    let p = pool.get(id1);
                    mesh.push_vertex(Vec3::new(p.x, p.y, p.z))?
                }
            };
            *slot = vi;
        }
        mesh.push_triangle(idx, tag)?;
    }
    Ok(())
}

fn signed_volume(mesh: &TriMesh) -> f64 {
    let mut sum = 0.0;
    for tri in &mesh.indices {
        let (Ok(a), Ok(b), Ok(c)) = (mesh.vertex(tri[0]), mesh.vertex(tri[1]), mesh.vertex(tri[2])) else {
            continue;
        };
        sum += a.dot(b.cross(c));
    }
    sum / 6.0
}

fn mesh_bounds(mesh: &TriMesh) -> Option<Aabb3> {
    let mut pts = Vec::with_capacity(mesh.vertex_count());
    for i in 0..mesh.vertex_count() {
        let Ok(vi) = u32::try_from(i) else { break };
        if let Ok(p) = mesh.vertex(vi) {
            pts.push(p);
        }
    }
    if pts.is_empty() { None } else { Aabb3::from_points(&pts).ok() }
}

fn fan_fallback(ring: &[usize], surface: &StepSurface, outward: bool, pool: &Pool) -> Vec<[usize; 3]> {
    let Some(&a) = ring.first() else { return Vec::new() };
    let mut tris = Vec::with_capacity(ring.len().saturating_sub(2));
    for k in 1..ring.len().saturating_sub(1) {
        if let (Some(&b), Some(&c)) = (ring.get(k), ring.get(k + 1)) {
            tris.push([a, b, c]);
        }
    }
    let sign = if outward { 1.0 } else { -1.0 };
    if let StepSurface::Analytic(s) = surface {
        let score: f64 = tris
            .iter()
            .map(|&[i0, i1, i2]| {
                let (pa, pb, pc) = (pool.get(i0), pool.get(i1), pool.get(i2));
                (pb - pa).cross(pc - pa).dot(s.off((pa + pb + pc) * (1.0 / 3.0)).1 * sign)
            })
            .sum();
        if score < 0.0 {
            for tri in &mut tris { tri.swap(1, 2); }
        }
    }
    tris
}

fn read_edge_loop(env: &mut Env<'_>, items: &[u64], pool: &mut Pool) -> (Vec<Vec<usize>>, bool, Vec<V3>) {
    let mut ec_counts: BTreeMap<u64, usize> = BTreeMap::new();
    let mut parsed = Vec::with_capacity(items.len());
    for &oe_id in items {
        let Some(oe) = env.entity(oe_id) else { continue };
        let Ok(oef) = split_top_level_csv(&oe.args) else { continue };
        let Some(ec_id) = oef.get(3).and_then(|s| parse_entity_ref(s)) else { continue };
        let along = oef.get(4).and_then(|s| parse_bool(s)).unwrap_or(true);
        *ec_counts.entry(ec_id).or_insert(0) += 1;
        parsed.push((ec_id, along));
    }
    let has_seam = ec_counts.values().any(|&c| c >= 2);
    let seam_only = !parsed.is_empty()
        && parsed.iter().all(|(ec_id, _)| ec_counts.get(ec_id).copied().unwrap_or(0) >= 2);
    if seam_only {
        return (Vec::new(), true, Vec::new());
    }
    let mut frags = Vec::new();
    let mut cur = Vec::new();
    let mut seam_hints = Vec::new();
    let mut seen_seam: BTreeMap<u64, bool> = BTreeMap::new();
    let flush = |cur: &mut Vec<usize>, frags: &mut Vec<Vec<usize>>| {
        if cur.len() >= 2 {
            frags.push(std::mem::take(cur));
        } else {
            cur.clear();
        }
    };
    for (ec_id, along) in parsed {
        if has_seam && ec_counts.get(&ec_id).copied().unwrap_or(0) >= 2 {
            flush(&mut cur, &mut frags);
            if !seen_seam.contains_key(&ec_id)
                && let Some(pts) = env.sample_edge(ec_id, along)
            {
                let _ = seen_seam.insert(ec_id, true);
                if pts.len() >= 3 {
                    let mid = pts.len() / 2;
                    if let Some(&p) = pts.get(mid) {
                        seam_hints.push(p);
                    }
                    if let Some(&p) = pts.get(pts.len() / 4) {
                        seam_hints.push(p);
                    }
                    if let Some(&p) = pts.get(pts.len() * 3 / 4) {
                        seam_hints.push(p);
                    }
                }
            }
            continue;
        }
        if let Some(pts) = env.sample_edge(ec_id, along) {
            for p in pts {
                let id = pool.intern(p);
                if cur.last().copied() != Some(id) {
                    cur.push(id);
                }
            }
        }
    }
    flush(&mut cur, &mut frags);
    (stitch_open_fragments(frags), false, seam_hints)
}

type UvLoop = (Vec<usize>, Vec<(f64, f64)>);
type PcurveEdge = (u64, Vec<V3>, Vec<Vec<(f64, f64)>>);

fn read_edge_loop_uvs(
    env: &mut Env<'_>,
    items: &[u64],
    surf_id: u64,
    surf: &crate::mcad::step::surfaces::FreeformSurface,
    pool: &mut Pool,
) -> Option<UvLoop> {
    let mut edges: Vec<PcurveEdge> = Vec::with_capacity(items.len());
    for &oe_id in items {
        let oe = env.entity(oe_id)?;
        let oef = split_top_level_csv(&oe.args).ok()?;
        let ec_id = oef.get(3).and_then(|s| parse_entity_ref(s))?;
        let along = oef.get(4).and_then(|s| parse_bool(s)).unwrap_or(true);
        let pts = env.sample_edge(ec_id, along)?;
        let cands = env.edge_pcurve_candidates(ec_id, surf_id, &pts, surf);
        if cands.is_empty() {
            return None;
        }
        edges.push((ec_id, pts, cands));
    }
    let n = edges.len();
    if n == 0 {
        return None;
    }
    let mut chosen: Vec<Option<usize>> = vec![None; n];
    for (i, (_, _, cands)) in edges.iter().enumerate() {
        if cands.len() == 1
            && let Some(slot) = chosen.get_mut(i)
        {
            *slot = Some(0);
        }
    }
    let uv_d2 = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).powi(2) + (a.1 - b.1).powi(2);
    let mut used_seam: BTreeMap<u64, usize> = BTreeMap::new();
    for i in 0..n {
        if chosen.get(i).and_then(|x| *x).is_some() {
            continue;
        }
        let (ec_id, _, cands) = edges.get(i)?;
        let prev_end = chosen
            .get((i + n - 1) % n)
            .and_then(|x| *x)
            .and_then(|ci| edges.get((i + n - 1) % n)?.2.get(ci)?.last().copied());
        let next_start = chosen
            .get((i + 1) % n)
            .and_then(|x| *x)
            .and_then(|ci| edges.get((i + 1) % n)?.2.get(ci)?.first().copied());
        let skip = used_seam.get(ec_id).copied();
        let best = (0..cands.len())
            .filter(|&ci| Some(ci) != skip || cands.len() == 1)
            .min_by(|&a, &b| {
                let score = |ci: usize| {
                    let Some(uvs) = cands.get(ci) else { return f64::INFINITY };
                    let mut s = 0.0;
                    if let (Some(pe), Some(&f)) = (prev_end, uvs.first()) { s += uv_d2(pe, f); }
                    if let (Some(ns), Some(&l)) = (next_start, uvs.last()) { s += uv_d2(ns, l); }
                    s
                };
                score(a).total_cmp(&score(b))
            })?;
        let _ = used_seam.insert(*ec_id, best);
        if let Some(slot) = chosen.get_mut(i) {
            *slot = Some(best);
        }
    }
    let mut ring_ids = Vec::new();
    let mut ring_uvs: Vec<(f64, f64)> = Vec::new();
    let mut umin = f64::INFINITY;
    let mut umax = f64::NEG_INFINITY;
    let mut vmin = f64::INFINITY;
    let mut vmax = f64::NEG_INFINITY;
    for (_, _, cands) in &edges {
        for cand in cands {
            for &(u, v) in cand {
                umin = umin.min(u); umax = umax.max(u); vmin = vmin.min(v); vmax = vmax.max(v);
            }
        }
    }
    let diag2 = ((umax - umin).powi(2) + (vmax - vmin).powi(2)).max(1e-6);
    let join_tol2 = (diag2 * 1e-4).max(1e-4);
    for (i, (_, pts, cands)) in edges.iter().enumerate() {
        let ci = chosen.get(i).and_then(|x| *x)?;
        let uvs = cands.get(ci)?;
        if pts.len() != uvs.len() {
            return None;
        }
        for (&p, &uv) in pts.iter().zip(uvs) {
            let id = pool.intern(p);
            if ring_ids.last().copied() == Some(id)
                && ring_uvs.last().is_some_and(|&last| uv_d2(last, uv) < join_tol2)
            {
                continue;
            }
            ring_ids.push(id);
            ring_uvs.push(uv);
        }
    }
    if ring_ids.len() >= 2 && ring_ids.first() == ring_ids.last() {
        let (Some(&f), Some(&l)) = (ring_uvs.first(), ring_uvs.last()) else { return None };
        if uv_d2(f, l) >= join_tol2 {
            return None;
        }
        ring_ids.pop();
        ring_uvs.pop();
    }
    if ring_ids.len() < 3 {
        return None;
    }
    if (umax - umin).abs() * (vmax - vmin).abs() <= 1e-9 {
        return None;
    }
    for i in 0..edges.len() {
        let ci = chosen.get(i).and_then(|x| *x)?;
        let ni = (i + 1) % edges.len();
        let nci = chosen.get(ni).and_then(|x| *x)?;
        let (Some(&end_uv), Some(&start_uv)) = (
            edges.get(i)?.2.get(ci)?.last(),
            edges.get(ni)?.2.get(nci)?.first(),
        ) else {
            return None;
        };
        if uv_d2(end_uv, start_uv) > join_tol2 {
            return None;
        }
    }
    Some((ring_ids, ring_uvs))
}

fn read_shell(
    env: &mut Env<'_>,
    shell_id: u64,
    flip_shell: bool,
    pool: &mut Pool,
    counts: &mut StepSurfaceCounts,
) -> Option<Vec<[usize; 3]>> {
    let shell_ent = env.entity(shell_id)?;
    let face_ids = parse_ref_list(split_top_level_csv(&shell_ent.args).ok()?.get(1)?).ok()?;
    let mut tris = Vec::new();
    for fid in face_ids {
        let Some(fent) = env.entity(fid) else { continue };
        if fent.name != "ADVANCED_FACE" && fent.name != "FACE_SURFACE" {
            continue;
        }
        let Ok(fields) = split_top_level_csv(&fent.args) else { continue };
        let Ok(bounds) = fields.get(1).map_or(Ok(Vec::new()), |s| parse_ref_list(s)) else { continue };
        let Some(surf_id) = fields.get(2).and_then(|s| parse_entity_ref(s)) else { continue };
        let outward = fields.get(3).and_then(|s| parse_bool(s)).unwrap_or(true) ^ flip_shell;
        let Some(surface) = env.surface(surf_id, counts) else { continue };

        let use_pcurve = matches!(&surface, StepSurface::Freeform(ff) if ff.uv_bounds().is_some());
        let mut is_vloop = false;
        let mut rings: Vec<Vec<usize>> = Vec::new();
        let mut pcurve_rings: Vec<Vec<usize>> = Vec::new();
        let mut pcurve_uvs: Vec<Vec<(f64, f64)>> = Vec::new();
        let mut pcurve_ok = use_pcurve;
        let mut edge_bounds: Vec<Vec<u64>> = Vec::new();
        for bid in bounds {
            let Some(bent) = env.entity(bid) else { continue };
            let Ok(bf) = split_top_level_csv(&bent.args) else { continue };
            let Some(lent) = bf.get(1).and_then(|s| parse_entity_ref(s)).and_then(|id| env.entity(id)) else { continue };
            if lent.name == "VERTEX_LOOP" {
                is_vloop = true;
                continue;
            }
            let Ok(lf) = split_top_level_csv(&lent.args) else { continue };
            let Some(Ok(items)) = lf.get(1).map(|s| parse_ref_list(s)) else { continue };
            if lent.name == "POLY_LOOP" {
                pcurve_ok = false;
                let mut ring_ids = Vec::new();
                for pid in items {
                    if let Some(p) = env.point(pid) {
                        let id = pool.intern(p);
                        if ring_ids.last().copied() != Some(id) {
                            ring_ids.push(id);
                        }
                    }
                }
                if ring_ids.len() >= 2 && ring_ids.first() == ring_ids.last() {
                    ring_ids.pop();
                }
                if ring_ids.len() >= 3 {
                    rings.push(ring_ids);
                }
            } else {
                if pcurve_ok
                    && let StepSurface::Freeform(ff) = &surface
                {
                    if let Some((r_ids, r_uvs)) = read_edge_loop_uvs(env, &items, surf_id, ff, pool) {
                        pcurve_rings.push(r_ids);
                        pcurve_uvs.push(r_uvs);
                    } else {
                        pcurve_ok = false;
                    }
                }
                edge_bounds.push(items);
            }
        }
        if pcurve_ok && !pcurve_rings.is_empty()
            && let StepSurface::Freeform(ff) = &surface
            && let Some(ft) = triangulate_freeform_face_with_uvs(ff, outward, &pcurve_rings, &pcurve_uvs, &mut pool.points)
        {
            tris.extend(ft);
            continue;
        }
        let mut seam_hints: Vec<V3> = Vec::new();
        for items in edge_bounds {
            let (loop_rings, seam_only, hints) = read_edge_loop(env, &items, pool);
            if seam_only {
                is_vloop = true;
            }
            seam_hints.extend(hints);
            rings.extend(loop_rings);
        }
        if is_vloop && rings.is_empty() {
            if let StepSurface::Analytic(s) = &surface {
                match *s {
                    Surface::Sphere { at, radius } => tris.extend(sphere_tris(at, radius, outward, pool)),
                    Surface::Torus { at, axis, major, minor } => {
                        tris.extend(torus_tris(at, axis, major, minor, outward, pool));
                    }
                    _ => {}
                }
            }
            continue;
        }
        if rings.is_empty() {
            continue;
        }
        let face_tris = match &surface {
            StepSurface::Analytic(s) => triangulate_face_with_hints(*s, outward, &rings, &seam_hints, &mut pool.points),
            StepSurface::Freeform(ff) => triangulate_freeform_face(ff, outward, &rings, &mut pool.points),
        };
        if let Some(ft) = face_tris {
            tris.extend(ft);
        } else if let Some(outer) = rings.first() {
            tris.extend(fan_fallback(outer, &surface, outward, pool));
        }
    }
    Some(tris)
}

fn read_tessellated_solid(env: &mut Env<'_>, solid_id: u64, name: &str) -> Result<Option<StepReadPart>, StepError> {
    let Some(ent) = env.entity(solid_id) else { return Ok(None) };
    let fields = split_top_level_csv(&ent.args)?;
    let Some(face_ids) = fields.get(1).map(|s| parse_ref_list(s)).transpose()? else { return Ok(None) };
    let mut mesh = TriMesh::default();
    let tag = TopoId::derive("arc.step.read.0.1.0", "tess", name)?;
    for fid in face_ids {
        let Some(fent) = env.entity(fid) else { continue };
        if fent.name != "TRIANGULATED_FACE" && fent.name != "COMPLEX_TRIANGULATED_FACE" {
            continue;
        }
        let Ok(ff) = split_top_level_csv(&fent.args) else { continue };
        let Some(pts) = ff.get(1).and_then(|s| parse_entity_ref(s)).and_then(|id| env.coords_list(id)) else { continue };
        let pnindex = ff
            .get(5)
            .filter(|s| s.trim() != "$" && s.trim() != "()")
            .and_then(|s| parse_usize_list(s).ok())
            .filter(|v| !v.is_empty());
        let Some(tris_raw) = ff.get(6).and_then(|s| strip_parens(s)) else { continue };
        let mut base = Vec::with_capacity(pts.len());
        for p in pts {
            base.push(mesh.push_vertex(Vec3::new(p.x, p.y, p.z))?);
        }
        for item in split_top_level_csv(tris_raw)? {
            let Ok(idx1) = parse_usize_list(&item) else { continue };
            if idx1.len() < 3 {
                continue;
            }
            let mut tri = [0_u32; 3];
            let mut ok = true;
            for (slot, raw1) in tri.iter_mut().zip(idx1.iter().take(3)) {
                let mapped1 = pnindex
                    .as_ref()
                    .and_then(|pi| pi.get(raw1.saturating_sub(1)).copied())
                    .unwrap_or(*raw1);
                if let Some(&v) = base.get(mapped1.saturating_sub(1)) {
                    *slot = v;
                } else {
                    ok = false;
                    break;
                }
            }
            if ok && tri[0] != tri[1] && tri[1] != tri[2] && tri[2] != tri[0] {
                mesh.push_triangle(tri, tag)?;
            }
        }
    }
    if mesh.triangle_count() == 0 {
        return Ok(None);
    }
    Ok(Some(StepReadPart {
        name: name.to_owned(),
        volume: signed_volume(&mesh),
        bounds: mesh_bounds(&mesh),
        mesh,
        surfaces: StepSurfaceCounts::default(),
        is_tessellated: true,
    }))
}

enum TriSlot {
    One(usize),
    Many(Vec<usize>),
}

fn remove_opposite_twins(tris: &mut Vec<[usize; 3]>) {
    let mut map: FastMap<[usize; 3], TriSlot> = FastMap::default();
    map.reserve(tris.len());
    let mut drop = vec![false; tris.len()];
    let mut any_drop = false;
    for (ti, &[a, b, c]) in tris.iter().enumerate() {
        let (k0, k1, k2) = if a < b && a < c {
            (a, b, c)
        } else if b < c {
            (b, c, a)
        } else {
            (c, a, b)
        };
        let rev = [k0, k2, k1];
        let popped = match map.get_mut(&rev) {
            Some(TriSlot::One(pair)) => {
                let p = *pair;
                let _ = map.remove(&rev);
                Some(p)
            }
            Some(TriSlot::Many(list)) => {
                let p = list.pop();
                if list.is_empty() {
                    let _ = map.remove(&rev);
                }
                p
            }
            None => None,
        };
        if let Some(pair) = popped {
            if let Some(s) = drop.get_mut(pair) { *s = true; }
            if let Some(s) = drop.get_mut(ti) { *s = true; }
            any_drop = true;
            continue;
        }
        let key = [k0, k1, k2];
        match map.get_mut(&key) {
            Some(TriSlot::Many(list)) => list.push(ti),
            Some(slot @ TriSlot::One(_)) => {
                if let TriSlot::One(first) = *slot {
                    *slot = TriSlot::Many(vec![first, ti]);
                }
            }
            None => {
                let _ = map.insert(key, TriSlot::One(ti));
            }
        }
    }
    if !any_drop {
        return;
    }
    let mut idx = 0_usize;
    tris.retain(|_| {
        let keep = !drop.get(idx).copied().unwrap_or(false);
        idx += 1;
        keep
    });
}

fn is_closed_two_manifold(tris: &[[usize; 3]]) -> bool {
    let mut e2c: FastMap<(usize, usize), u8> = FastMap::default();
    e2c.reserve(tris.len().saturating_mul(2));
    for &[a, b, c] in tris {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let entry = e2c.entry((u.min(v), u.max(v))).or_insert(0);
            *entry = entry.saturating_add(1);
        }
    }
    e2c.values().all(|&c| c == 2)
}

fn orient_closed_tris(tris: &mut [[usize; 3]], pool: &Pool, positive: bool) {
    let vol: f64 = tris
        .iter()
        .map(|&[a, b, c]| pool.get(a).dot(pool.get(b).cross(pool.get(c))))
        .sum();
    if (positive && vol < 0.0) || (!positive && vol > 0.0) {
        for tri in tris.iter_mut() {
            tri.swap(1, 2);
        }
    }
}

fn repair_shell_tris(tris: &mut Vec<[usize; 3]>, points: &[V3]) -> bool {
    remove_opposite_twins(tris);
    if is_closed_two_manifold(tris) {
        harmonize_winding(tris);
        return true;
    }
    let _ = dedup_exact_nm_tris(tris);
    if is_closed_two_manifold(tris) {
        harmonize_winding(tris);
        return true;
    }
    if weld_open_vertices(tris, points) {
        remove_opposite_twins(tris);
        let _ = dedup_exact_nm_tris(tris);
    }
    if !is_closed_two_manifold(tris) && split_t_junctions(tris, points) {
        let _ = weld_open_vertices(tris, points);
        remove_opposite_twins(tris);
        let _ = dedup_exact_nm_tris(tris);
    }
    for _ in 0..2 {
        if is_closed_two_manifold(tris) {
            break;
        }
        if !cap_small_holes(tris, points) {
            break;
        }
        remove_opposite_twins(tris);
        let _ = dedup_exact_nm_tris(tris);
    }
    harmonize_winding(tris);
    is_closed_two_manifold(tris)
}

fn read_brep_solid(env: &mut Env<'_>, solid_id: u64, name: &str) -> Result<Option<StepReadPart>, StepError> {
    let Some(ent) = env.entity(solid_id) else { return Ok(None) };
    let fields = split_top_level_csv(&ent.args)?;
    let Some(outer_shell_id) = fields.get(1).and_then(|s| parse_entity_ref(s)) else { return Ok(None) };
    let mut pool = Pool::new();
    let mut counts = StepSurfaceCounts::default();
    let mut tris = read_shell(env, outer_shell_id, false, &mut pool, &mut counts).unwrap_or_default();
    if repair_shell_tris(&mut tris, &pool.points) {
        orient_closed_tris(&mut tris, &pool, true);
    }
    if ent.name == "BREP_WITH_VOIDS"
        && let Some(voids_raw) = fields.get(2)
    {
        for oid in parse_ref_list(voids_raw)? {
            if let Some(oent) = env.entity(oid)
                && let Ok(of) = split_top_level_csv(&oent.args)
                && let Some(vshell) = of.get(2).and_then(|s| parse_entity_ref(s))
            {
                let orient = of.get(3).and_then(|s| parse_bool(s)).unwrap_or(true);
                let mut vtris = read_shell(env, vshell, !orient, &mut pool, &mut counts).unwrap_or_default();
                if repair_shell_tris(&mut vtris, &pool.points) {
                    orient_closed_tris(&mut vtris, &pool, false);
                }
                tris.extend(vtris);
            }
        }
    }
    if tris.is_empty() {
        return Ok(None);
    }
    let mut mesh = TriMesh::default();
    push_tris(&mut mesh, &pool, &tris, TopoId::derive("arc.step.read.0.1.0", "brep", name)?)?;
    Ok(Some(StepReadPart {
        name: name.to_owned(),
        volume: signed_volume(&mesh),
        bounds: mesh_bounds(&mesh),
        mesh,
        surfaces: counts,
        is_tessellated: false,
    }))
}

fn read_shell_model(env: &mut Env<'_>, model_id: u64, name: &str) -> Result<Option<StepReadPart>, StepError> {
    let Some(ent) = env.entity(model_id) else { return Ok(None) };
    let fields = split_top_level_csv(&ent.args)?;
    let Some(shell_ids) = fields.get(1).map(|s| parse_ref_list(s)).transpose()? else { return Ok(None) };
    let mut pool = Pool::new();
    let mut counts = StepSurfaceCounts::default();
    let mut tris = Vec::new();
    for sid in shell_ids {
        if let Some(st) = read_shell(env, sid, false, &mut pool, &mut counts) {
            tris.extend(st);
        }
    }
    if tris.is_empty() {
        return Ok(None);
    }
    if repair_shell_tris(&mut tris, &pool.points) {
        orient_closed_tris(&mut tris, &pool, true);
    }
    let mut mesh = TriMesh::default();
    push_tris(&mut mesh, &pool, &tris, TopoId::derive("arc.step.read.0.1.0", "shell", name)?)?;
    Ok(Some(StepReadPart {
        name: name.to_owned(),
        volume: signed_volume(&mesh),
        bounds: mesh_bounds(&mesh),
        mesh,
        surfaces: counts,
        is_tessellated: false,
    }))
}

pub fn read_step(input: &str) -> Result<StepReadResult, StepError> {
    let stripped;
    let clean = if input.contains("/*") {
        stripped = strip_comments(input);
        stripped.as_str()
    } else {
        input
    };
    let doc = parse_step(clean)?;
    let units = UnitTable::build(&doc);
    let mut env = Env::new(&doc);
    let mut solid_parts: BTreeMap<u64, StepReadPart> = BTreeMap::new();
    let mut shell_model_ids: Vec<(u64, String)> = Vec::new();
    for ent in doc.entities.values() {
        let name = split_top_level_csv(&ent.args)
            .ok()
            .and_then(|f| f.first().and_then(|s| unquote_step_str(s)))
            .unwrap_or_default();
        env.set_units(units.for_solid(ent.id));
        let part = match ent.name.as_str() {
            "MANIFOLD_SOLID_BREP" | "FACETED_BREP" | "BREP_WITH_VOIDS" => {
                read_brep_solid(&mut env, ent.id, &name)?
            }
            "TESSELLATED_SOLID" => read_tessellated_solid(&mut env, ent.id, &name)?,
            "SHELL_BASED_SURFACE_MODEL" => {
                shell_model_ids.push((ent.id, name));
                None
            }
            _ => None,
        };
        if let Some(p) = part {
            let _ = solid_parts.insert(ent.id, p);
        }
    }
    if solid_parts.is_empty() {
        for (sid, name) in shell_model_ids {
            env.set_units(units.for_solid(sid));
            if let Some(p) = read_shell_model(&mut env, sid, &name)? {
                let _ = solid_parts.insert(sid, p);
            }
        }
    }
    let parts = expand_assembly(&mut env, &solid_parts, &units)?;
    if parts.is_empty() {
        return Err(StepError::EmptyGeometry);
    }
    let mut total_volume = 0.0;
    let mut surfaces = StepSurfaceCounts::default();
    let mut all_pts = Vec::new();
    for p in &parts {
        total_volume += p.volume;
        surfaces.add_assign(p.surfaces);
        if let Some(b) = p.bounds {
            all_pts.push(b.min);
            all_pts.push(b.max);
        }
    }
    Ok(StepReadResult {
        schema: doc.header.schema.clone(),
        file_name: doc.header.file_name.clone(),
        parts,
        total_volume,
        bounds: if all_pts.is_empty() { None } else { Aabb3::from_points(&all_pts).ok() },
        surfaces,
        entity_count: doc.entities.len(),
    })
}
