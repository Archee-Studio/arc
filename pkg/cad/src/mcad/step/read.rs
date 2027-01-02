use std::collections::BTreeMap;

use arc_kernel::geom::{Aabb3, TopoId, Vec3};
use arc_kernel::mesh::{Surface, TriMesh};
use arc_kernel::solid::V3;

use crate::mcad::error::StepError;
use crate::mcad::step::curves::stitch_open_fragments;
use crate::mcad::step::parse::{parse_entity_ref, parse_step, split_top_level_csv, strip_parens, unquote_step_str};
pub use crate::mcad::step::read_env::StepSurfaceCounts;
use crate::mcad::step::read_env::{
    parse_bool, parse_ref_list, parse_usize_list, sphere_tris, strip_comments, torus_tris, Env,
    Frame3, Pool,
};
use crate::mcad::step::tess::triangulate_face;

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
    let mut remap: BTreeMap<usize, u32> = BTreeMap::new();
    for &[a, b, c] in tris {
        if a == b || b == c || c == a {
            continue;
        }
        let mut idx = [0_u32; 3];
        for (slot, id1) in idx.iter_mut().zip([a, b, c]) {
            let vi = match remap.get(&id1).copied() {
                Some(v) => v,
                None => {
                    let p = pool.get(id1);
                    let v = mesh.push_vertex(Vec3::new(p.x, p.y, p.z))?;
                    let _ = remap.insert(id1, v);
                    v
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

fn transform_mesh(mesh: &TriMesh, from: Frame3, to: Frame3) -> Result<TriMesh, StepError> {
    let mut out = TriMesh::default();
    for i in 0..mesh.vertex_count() {
        let vi = u32::try_from(i).map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
        let p = mesh.vertex(vi)?;
        let q = from.map_point(to, V3::new(p.x, p.y, p.z));
        let _ = out.push_vertex(Vec3::new(q.x, q.y, q.z))?;
    }
    out.indices = mesh.indices.clone();
    out.topo_tags = mesh.topo_tags.clone();
    Ok(out)
}

fn fan_fallback(ring: &[usize], surface: Surface, outward: bool, pool: &Pool) -> Vec<[usize; 3]> {
    let Some(&a) = ring.first() else { return Vec::new() };
    let mut tris = Vec::with_capacity(ring.len().saturating_sub(2));
    for k in 1..ring.len().saturating_sub(1) {
        if let (Some(&b), Some(&c)) = (ring.get(k), ring.get(k + 1)) {
            tris.push([a, b, c]);
        }
    }
    let sign = if outward { 1.0 } else { -1.0 };
    let score: f64 = tris
        .iter()
        .map(|&[i0, i1, i2]| {
            let (pa, pb, pc) = (pool.get(i0), pool.get(i1), pool.get(i2));
            (pb - pa).cross(pc - pa).dot(surface.off((pa + pb + pc) * (1.0 / 3.0)).1 * sign)
        })
        .sum();
    if score < 0.0 {
        for tri in &mut tris { tri.swap(1, 2); }
    }
    tris
}

fn read_edge_loop(env: &mut Env<'_>, items: &[u64], pool: &mut Pool) -> (Vec<Vec<usize>>, bool) {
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
        return (Vec::new(), true);
    }
    let mut frags = Vec::new();
    let mut cur = Vec::new();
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
    (stitch_open_fragments(frags), false)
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

        let mut is_vloop = false;
        let mut rings: Vec<Vec<usize>> = Vec::new();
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
                let (loop_rings, seam_only) = read_edge_loop(env, &items, pool);
                if seam_only {
                    is_vloop = true;
                }
                rings.extend(loop_rings);
            }
        }
        if is_vloop && rings.is_empty() {
            match surface {
                Surface::Sphere { at, radius } => tris.extend(sphere_tris(at, radius, outward, pool)),
                Surface::Torus { at, axis, major, minor } => {
                    tris.extend(torus_tris(at, axis, major, minor, outward, pool));
                }
                _ => {}
            }
            continue;
        }
        if rings.is_empty() {
            continue;
        }
        if let Some(ft) = triangulate_face(surface, outward, &rings, &mut pool.points) {
            tris.extend(ft);
        } else if let Some(outer) = rings.first() {
            tris.extend(fan_fallback(outer, surface, outward, pool));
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

fn read_brep_solid(env: &mut Env<'_>, solid_id: u64, name: &str) -> Result<Option<StepReadPart>, StepError> {
    let Some(ent) = env.entity(solid_id) else { return Ok(None) };
    let fields = split_top_level_csv(&ent.args)?;
    let Some(outer_shell_id) = fields.get(1).and_then(|s| parse_entity_ref(s)) else { return Ok(None) };
    let mut pool = Pool::new();
    let mut counts = StepSurfaceCounts::default();
    let mut tris = read_shell(env, outer_shell_id, false, &mut pool, &mut counts).unwrap_or_default();
    if ent.name == "BREP_WITH_VOIDS"
        && let Some(voids_raw) = fields.get(2)
    {
        for oid in parse_ref_list(voids_raw)? {
            if let Some(oent) = env.entity(oid)
                && let Ok(of) = split_top_level_csv(&oent.args)
                && let Some(vshell) = of.get(2).and_then(|s| parse_entity_ref(s))
            {
                let orient = of.get(3).and_then(|s| parse_bool(s)).unwrap_or(true);
                tris.extend(read_shell(env, vshell, !orient, &mut pool, &mut counts).unwrap_or_default());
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

fn expand_occurrences(env: &mut Env<'_>, repr_parts: &BTreeMap<u64, Vec<StepReadPart>>) -> Result<Vec<StepReadPart>, StepError> {
    let mut out = Vec::new();
    for ent in env.doc.entities.values() {
        if ent.name != "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION" {
            continue;
        }
        let Ok(fields) = split_top_level_csv(&ent.args) else { continue };
        let Some(rel) = fields.first().and_then(|s| parse_entity_ref(s)).and_then(|id| env.entity(id)) else { continue };
        let Some(pds) = fields.get(1).and_then(|s| parse_entity_ref(s)).and_then(|id| env.entity(id)) else { continue };
        let Ok(pdsf) = split_top_level_csv(&pds.args) else { continue };
        let Some(nauo) = pdsf.get(2).and_then(|s| parse_entity_ref(s)).and_then(|id| env.entity(id)) else { continue };
        let Ok(nauof) = split_top_level_csv(&nauo.args) else { continue };
        let occ_name = nauof.get(1).and_then(|s| unquote_step_str(s)).unwrap_or_default();
        let Some(rp) = rel.args.find("REPRESENTATION_RELATIONSHIP(") else { continue };
        let Some(rest) = rel.args.get(rp + "REPRESENTATION_RELATIONSHIP(".len()..) else { continue };
        let Some(rr_inner) = rest.find(')').and_then(|end| rest.get(..end)) else { continue };
        let Ok(rrf) = split_top_level_csv(rr_inner) else { continue };
        let Some(protos) = rrf.get(2).and_then(|s| parse_entity_ref(s)).and_then(|id| repr_parts.get(&id)) else { continue };
        let mut xform = None;
        if let Some(tp) = rel.args.find("REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(")
            && let Some(tr) = rel.args.get(tp + "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(".len()..)
            && let Some(tid) = tr.find(')').and_then(|e| tr.get(..e)).and_then(parse_entity_ref)
            && let Some(tent) = env.entity(tid)
            && let Ok(tf) = split_top_level_csv(&tent.args)
            && let (Some(f1), Some(f2)) = (
                tf.get(2).and_then(|s| parse_entity_ref(s)).and_then(|id| env.frame(id)),
                tf.get(3).and_then(|s| parse_entity_ref(s)).and_then(|id| env.frame(id)),
            )
        {
            xform = Some((f1, f2));
        }
        for proto in protos {
            let mesh = match xform {
                Some((from, to)) => transform_mesh(&proto.mesh, from, to)?,
                None => proto.mesh.clone(),
            };
            out.push(StepReadPart {
                name: if occ_name.is_empty() { proto.name.clone() } else { occ_name.clone() },
                volume: signed_volume(&mesh),
                bounds: mesh_bounds(&mesh),
                mesh,
                surfaces: proto.surfaces,
                is_tessellated: proto.is_tessellated,
            });
        }
    }
    Ok(out)
}

pub fn read_step(input: &str) -> Result<StepReadResult, StepError> {
    let doc = parse_step(&strip_comments(input))?;
    let mut env = Env::new(&doc);
    let mut solid_parts: BTreeMap<u64, StepReadPart> = BTreeMap::new();
    for ent in doc.entities.values() {
        let name = split_top_level_csv(&ent.args)
            .ok()
            .and_then(|f| f.first().and_then(|s| unquote_step_str(s)))
            .unwrap_or_default();
        let part = match ent.name.as_str() {
            "MANIFOLD_SOLID_BREP" | "FACETED_BREP" | "BREP_WITH_VOIDS" => {
                read_brep_solid(&mut env, ent.id, &name)?
            }
            "TESSELLATED_SOLID" => read_tessellated_solid(&mut env, ent.id, &name)?,
            _ => None,
        };
        if let Some(p) = part {
            let _ = solid_parts.insert(ent.id, p);
        }
    }
    let mut repr_parts: BTreeMap<u64, Vec<StepReadPart>> = BTreeMap::new();
    for ent in doc.entities.values() {
        if ent.name != "ADVANCED_BREP_SHAPE_REPRESENTATION"
            && ent.name != "FACETED_BREP_SHAPE_REPRESENTATION"
            && ent.name != "TESSELLATED_SHAPE_REPRESENTATION"
        {
            continue;
        }
        let Ok(fields) = split_top_level_csv(&ent.args) else { continue };
        let Ok(items) = fields.get(1).map_or(Ok(Vec::new()), |s| parse_ref_list(s)) else { continue };
        let group: Vec<_> = items.into_iter().filter_map(|id| solid_parts.get(&id).cloned()).collect();
        if !group.is_empty() {
            let _ = repr_parts.insert(ent.id, group);
        }
    }
    let occ_parts = expand_occurrences(&mut env, &repr_parts)?;
    let parts = if occ_parts.is_empty() { solid_parts.into_values().collect() } else { occ_parts };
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
