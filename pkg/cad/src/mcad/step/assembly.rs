use std::collections::{BTreeMap, BTreeSet};

use arc_kernel::geom::{Aabb3, Vec3};
use arc_kernel::mesh::TriMesh;
use arc_kernel::solid::V3;

use crate::mcad::error::StepError;
use crate::mcad::step::curves::extract_sub_entity;
use crate::mcad::step::parse::{parse_entity_ref, split_top_level_csv, unquote_step_str};
use crate::mcad::step::read::StepReadPart;
use crate::mcad::step::read_env::{parse_ref_list, Env, Frame3};
use crate::mcad::step::units::{is_shape_repr_name, UnitTable};

#[derive(Clone, Copy)]
struct Affine3 {
    ox: V3,
    oy: V3,
    oz: V3,
    t: V3,
}

impl Affine3 {
    const IDENTITY: Self = Self {
        ox: V3::X,
        oy: V3::Y,
        oz: V3::Z,
        t: V3::new(0.0, 0.0, 0.0),
    };

    fn from_frames(from: Frame3, to: Frame3) -> Self {
        let fu = from.ortho_up();
        let tu = to.ortho_up();
        let col = |e: V3| {
            let lx = e.dot(from.side);
            let ly = e.dot(fu);
            let lz = e.dot(from.axis);
            to.side * lx + tu * ly + to.axis * lz
        };
        let ox = col(V3::X);
        let oy = col(V3::Y);
        let oz = col(V3::Z);
        let d = V3::new(0.0, 0.0, 0.0) - from.origin;
        let t = to.origin
            + to.side * d.dot(from.side)
            + tu * d.dot(fu)
            + to.axis * d.dot(from.axis);
        Self { ox, oy, oz, t }
    }

    fn apply(self, p: V3) -> V3 {
        self.t + self.ox * p.x + self.oy * p.y + self.oz * p.z
    }

    fn compose(self, inner: Self) -> Self {
        let lin = |v: V3| self.ox * v.x + self.oy * v.y + self.oz * v.z;
        Self {
            ox: lin(inner.ox),
            oy: lin(inner.oy),
            oz: lin(inner.oz),
            t: self.apply(inner.t),
        }
    }

    fn inverse(self) -> Self {
        let row = |e: V3| V3::new(self.ox.dot(e), self.oy.dot(e), self.oz.dot(e));
        let ox = row(V3::X);
        let oy = row(V3::Y);
        let oz = row(V3::Z);
        let nt = V3::new(0.0, 0.0, 0.0) - self.t;
        let t = ox * nt.x + oy * nt.y + oz * nt.z;
        Self { ox, oy, oz, t }
    }
}

fn transform_mesh(mesh: &TriMesh, xf: Affine3) -> Result<TriMesh, StepError> {
    let mut out = TriMesh::default();
    for i in 0..mesh.vertex_count() {
        let vi = u32::try_from(i)
            .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
        let p = mesh.vertex(vi)?;
        let q = xf.apply(V3::new(p.x, p.y, p.z));
        let _ = out.push_vertex(Vec3::new(q.x, q.y, q.z))?;
    }
    out.indices = mesh.indices.clone();
    out.topo_tags = mesh.topo_tags.clone();
    Ok(out)
}

fn signed_volume(mesh: &TriMesh) -> f64 {
    let mut sum = 0.0;
    for tri in &mesh.indices {
        let (Ok(a), Ok(b), Ok(c)) = (mesh.vertex(tri[0]), mesh.vertex(tri[1]), mesh.vertex(tri[2]))
        else {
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
    if pts.is_empty() {
        None
    } else {
        Aabb3::from_points(&pts).ok()
    }
}

#[derive(Clone)]
struct ChildEdge {
    child_repr: u64,
    xform: Affine3,
    name: String,
}

fn extract_item_xform(env: &mut Env<'_>, tid: u64, from_scale: f64, to_scale: f64) -> Option<Affine3> {
    let tent = env.entity(tid)?;
    if tent.name != "ITEM_DEFINED_TRANSFORMATION" {
        return None;
    }
    let tf = split_top_level_csv(&tent.args).ok()?;
    let f1_id = tf.get(2).and_then(|s| parse_entity_ref(s))?;
    let f2_id = tf.get(3).and_then(|s| parse_entity_ref(s))?;
    let f1 = env.frame_scaled(f1_id, from_scale)?;
    let f2 = env.frame_scaled(f2_id, to_scale)?;
    Some(Affine3::from_frames(f1, f2))
}

fn extract_rel_parts(
    env: &mut Env<'_>,
    rel_id: u64,
    units: &UnitTable,
) -> Option<(u64, u64, Affine3)> {
    let rel = env.entity(rel_id)?;
    let rr_inner = if rel.name == "SHAPE_REPRESENTATION_RELATIONSHIP"
        || rel.name == "REPRESENTATION_RELATIONSHIP"
    {
        rel.args.as_str()
    } else if rel.name == "COMPLEX_INSTANCE" {
        extract_sub_entity(&rel.args, "REPRESENTATION_RELATIONSHIP")?
    } else {
        return None;
    };
    let rrf = split_top_level_csv(rr_inner).ok()?;
    let rep1 = parse_entity_ref(rrf.get(2)?)?;
    let rep2 = parse_entity_ref(rrf.get(3)?)?;
    let s1 = units.for_repr(rep1).length_to_mm;
    let s2 = units.for_repr(rep2).length_to_mm;
    let mut xform = Affine3::IDENTITY;
    if rel.name == "COMPLEX_INSTANCE"
        && let Some(wt) = extract_sub_entity(&rel.args, "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION")
        && let Some(tid) = parse_entity_ref(wt.trim())
        && let Some(xf) = extract_item_xform(env, tid, s1, s2)
    {
        xform = xf;
    }
    Some((rep1, rep2, xform))
}

struct AssemblyGraph<'a> {
    repr_solids: &'a BTreeMap<u64, Vec<StepReadPart>>,
    children: &'a BTreeMap<u64, Vec<ChildEdge>>,
    mapped_children: &'a BTreeMap<u64, Vec<ChildEdge>>,
}

fn collect_instances(
    repr_id: u64,
    parent_xf: Affine3,
    label_hint: &str,
    depth: usize,
    graph: &AssemblyGraph<'_>,
    out: &mut Vec<StepReadPart>,
    visited_solids: &mut BTreeSet<u64>,
) -> Result<(), StepError> {
    if depth > 32 {
        return Ok(());
    }
    if let Some(solids) = graph.repr_solids.get(&repr_id) {
        let _ = visited_solids.insert(repr_id);
        for proto in solids {
            let mesh = transform_mesh(&proto.mesh, parent_xf)?;
            let name = if label_hint.is_empty() {
                proto.name.clone()
            } else {
                label_hint.to_owned()
            };
            out.push(StepReadPart {
                name,
                volume: signed_volume(&mesh),
                bounds: mesh_bounds(&mesh),
                mesh,
                surfaces: proto.surfaces,
                is_tessellated: proto.is_tessellated,
            });
        }
    }
    if let Some(edges) = graph.mapped_children.get(&repr_id) {
        for edge in edges {
            let next_xf = parent_xf.compose(edge.xform);
            let next_name = if edge.name.is_empty() {
                label_hint
            } else {
                edge.name.as_str()
            };
            collect_instances(
                edge.child_repr,
                next_xf,
                next_name,
                depth + 1,
                graph,
                out,
                visited_solids,
            )?;
        }
    }
    if let Some(edges) = graph.children.get(&repr_id) {
        for edge in edges {
            let next_xf = parent_xf.compose(edge.xform);
            let next_name = if edge.name.is_empty() {
                label_hint
            } else {
                edge.name.as_str()
            };
            collect_instances(
                edge.child_repr,
                next_xf,
                next_name,
                depth + 1,
                graph,
                out,
                visited_solids,
            )?;
        }
    }
    Ok(())
}

pub(crate) fn expand_assembly(
    env: &mut Env<'_>,
    solid_parts: &BTreeMap<u64, StepReadPart>,
    units: &UnitTable,
) -> Result<Vec<StepReadPart>, StepError> {
    let mut repr_solids: BTreeMap<u64, Vec<StepReadPart>> = BTreeMap::new();
    let mut mapped_children: BTreeMap<u64, Vec<ChildEdge>> = BTreeMap::new();
    let mut all_reprs: BTreeSet<u64> = BTreeSet::new();
    let mut placed_solid_ids: BTreeSet<u64> = BTreeSet::new();

    let mut repr_entries: Vec<(u64, String, String)> = env
        .doc
        .entities
        .values()
        .filter(|e| is_shape_repr_name(&e.name))
        .map(|e| (e.id, e.name.clone(), e.args.clone()))
        .collect();
    repr_entries.sort_by_key(|(_, name, _)| usize::from(name == "SHAPE_REPRESENTATION"));

    for (rid, rname, rargs) in repr_entries {
        let _ = all_reprs.insert(rid);
        let Ok(fields) = split_top_level_csv(&rargs) else {
            continue;
        };
        let Ok(items) = fields
            .get(1)
            .map_or(Ok(Vec::new()), |s| parse_ref_list(s))
        else {
            continue;
        };
        let r_scale = units.for_repr(rid).length_to_mm;
        let mut group = Vec::new();
        for item_id in items {
            if let Some(p) = solid_parts.get(&item_id) {
                if rname == "SHAPE_REPRESENTATION" && placed_solid_ids.contains(&item_id) {
                    continue;
                }
                group.push(p.clone());
                let _ = placed_solid_ids.insert(item_id);
                continue;
            }
            if let Some(item_ent) = env.entity(item_id)
                && item_ent.name == "MAPPED_ITEM"
                && let Ok(mf) = split_top_level_csv(&item_ent.args)
                && let (Some(map_id), Some(target_id)) = (
                    mf.get(1).and_then(|s| parse_entity_ref(s)),
                    mf.get(2).and_then(|s| parse_entity_ref(s)),
                )
                && let Some(map_ent) = env.entity(map_id)
                && map_ent.name == "REPRESENTATION_MAP"
                && let Ok(rmf) = split_top_level_csv(&map_ent.args)
                && let (Some(origin_id), Some(mapped_repr)) = (
                    rmf.first().and_then(|s| parse_entity_ref(s)),
                    rmf.get(1).and_then(|s| parse_entity_ref(s)),
                )
            {
                let m_scale = units.for_repr(mapped_repr).length_to_mm;
                let xf = match (
                    env.frame_scaled(origin_id, m_scale),
                    env.frame_scaled(target_id, r_scale),
                ) {
                    (Some(from), Some(to)) => Affine3::from_frames(from, to),
                    _ => Affine3::IDENTITY,
                };
                let mname = mf
                    .first()
                    .and_then(|s| unquote_step_str(s))
                    .unwrap_or_default();
                mapped_children
                    .entry(rid)
                    .or_default()
                    .push(ChildEdge {
                        child_repr: mapped_repr,
                        xform: xf,
                        name: mname,
                    });
            }
        }
        if !group.is_empty() {
            let _ = repr_solids.insert(rid, group);
        }
    }

    let mut children: BTreeMap<u64, Vec<ChildEdge>> = BTreeMap::new();
    let mut has_parent: BTreeSet<u64> = BTreeSet::new();

    let srr_ids: Vec<u64> = env
        .doc
        .entities
        .values()
        .filter(|e| e.name == "SHAPE_REPRESENTATION_RELATIONSHIP")
        .map(|e| e.id)
        .collect();
    for srr_id in srr_ids {
        if let Some((rep1, rep2, xform)) = extract_rel_parts(env, srr_id, units)
            && all_reprs.contains(&rep1)
            && all_reprs.contains(&rep2)
            && rep1 != rep2
        {
            let r1_has_geom = repr_solids.contains_key(&rep1) || mapped_children.contains_key(&rep1);
            let r2_has_geom = repr_solids.contains_key(&rep2) || mapped_children.contains_key(&rep2);
            let (child, parent) = if r1_has_geom && !r2_has_geom {
                (rep1, rep2)
            } else {
                (rep2, rep1)
            };
            children.entry(parent).or_default().push(ChildEdge {
                child_repr: child,
                xform,
                name: String::new(),
            });
            let _ = has_parent.insert(child);
        }
    }

    let mut pd_to_reprs: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    let mut pds_to_pd: BTreeMap<u64, u64> = BTreeMap::new();
    for ent in env.doc.entities.values() {
        if ent.name == "PRODUCT_DEFINITION_SHAPE"
            && let Ok(f) = split_top_level_csv(&ent.args)
            && let Some(pd_id) = f.get(2).and_then(|s| parse_entity_ref(s))
        {
            let _ = pds_to_pd.insert(ent.id, pd_id);
        }
    }
    for ent in env.doc.entities.values() {
        if ent.name == "SHAPE_DEFINITION_REPRESENTATION"
            && let Ok(f) = split_top_level_csv(&ent.args)
            && let (Some(pds_id), Some(rep_id)) = (
                f.first().and_then(|s| parse_entity_ref(s)),
                f.get(1).and_then(|s| parse_entity_ref(s)),
            )
            && let Some(&pd_id) = pds_to_pd.get(&pds_id)
        {
            let _ = pd_to_reprs.entry(pd_id).or_default().insert(rep_id);
        }
    }

    let cdsr_entries: Vec<(u64, String)> = env
        .doc
        .entities
        .values()
        .filter(|e| e.name == "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION")
        .map(|e| (e.id, e.args.clone()))
        .collect();

    let mut saw_cdsr = false;
    for (_cid, cargs) in cdsr_entries {
        let Ok(fields) = split_top_level_csv(&cargs) else {
            continue;
        };
        let Some(rel_id) = fields.first().and_then(|s| parse_entity_ref(s)) else {
            continue;
        };
        let nauo_info = fields
            .get(1)
            .and_then(|s| parse_entity_ref(s))
            .and_then(|id| env.entity(id))
            .and_then(|pds| split_top_level_csv(&pds.args).ok())
            .and_then(|pdsf| pdsf.get(2).and_then(|s| parse_entity_ref(s)))
            .and_then(|id| env.entity(id))
            .and_then(|nauo| split_top_level_csv(&nauo.args).ok())
            .map(|nf| {
                let name = nf.get(1).and_then(|s| unquote_step_str(s)).unwrap_or_default();
                let parent_pd = nf.get(3).and_then(|s| parse_entity_ref(s));
                let child_pd = nf.get(4).and_then(|s| parse_entity_ref(s));
                (name, parent_pd, child_pd)
            });
        let (occ_name, parent_pd, child_pd) = nauo_info.unwrap_or_default();
        if let Some((rep1, rep2, xform)) = extract_rel_parts(env, rel_id, units) {
            saw_cdsr = true;
            let parent_is_rep1 = match (parent_pd, child_pd) {
                (Some(ppd), Some(cpd)) => {
                    let p_has_1 = pd_to_reprs.get(&ppd).is_some_and(|s| s.contains(&rep1));
                    let c_has_2 = pd_to_reprs.get(&cpd).is_some_and(|s| s.contains(&rep2));
                    let p_has_2 = pd_to_reprs.get(&ppd).is_some_and(|s| s.contains(&rep2));
                    let c_has_1 = pd_to_reprs.get(&cpd).is_some_and(|s| s.contains(&rep1));
                    (p_has_1 || c_has_2) && !(p_has_2 || c_has_1)
                }
                _ => false,
            };
            let (child_repr, parent_repr, xf) = if parent_is_rep1 {
                (rep2, rep1, xform.inverse())
            } else {
                (rep1, rep2, xform)
            };
            children.entry(parent_repr).or_default().push(ChildEdge {
                child_repr,
                xform: xf,
                name: occ_name,
            });
            let _ = has_parent.insert(child_repr);
        }
    }

    if !saw_cdsr && mapped_children.is_empty() {
        return Ok(solid_parts.values().cloned().collect());
    }

    let mut roots: Vec<u64> = Vec::new();
    for &rid in children.keys() {
        if !has_parent.contains(&rid) {
            roots.push(rid);
        }
    }
    for &rid in mapped_children.keys() {
        if !has_parent.contains(&rid) && !roots.contains(&rid) {
            roots.push(rid);
        }
    }
    if roots.is_empty() {
        return Ok(solid_parts.values().cloned().collect());
    }

    let graph = AssemblyGraph {
        repr_solids: &repr_solids,
        children: &children,
        mapped_children: &mapped_children,
    };
    let mut out = Vec::new();
    let mut visited_reprs = BTreeSet::new();
    for root in roots {
        collect_instances(
            root,
            Affine3::IDENTITY,
            "",
            0,
            &graph,
            &mut out,
            &mut visited_reprs,
        )?;
    }

    for (&rid, solids) in &repr_solids {
        if !visited_reprs.contains(&rid) && !has_parent.contains(&rid) && !saw_cdsr {
            out.extend(solids.iter().cloned());
        }
    }
    for (&sid, part) in solid_parts {
        if !placed_solid_ids.contains(&sid) {
            out.push(part.clone());
        }
    }
    if out.is_empty() {
        Ok(solid_parts.values().cloned().collect())
    } else {
        Ok(out)
    }
}
