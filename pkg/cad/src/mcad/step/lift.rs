use std::collections::{BTreeMap, BTreeSet};

use arc_kernel::geom::{Aabb3, TopoId, Vec3};
use arc_kernel::mesh::TriMesh;

use crate::mcad::error::StepError;
use crate::mcad::num::{parse_finite_f64, parse_topo_hex};
use crate::mcad::pmi::bundle::is_pmi_entity_name;
use crate::mcad::step::model::{LiftReport, StepDocument, StepEntity, StepInspection, StepLiftResult};
use crate::mcad::step::parse::{
    parse_entity_ref, parse_step, split_top_level_csv, strip_parens, unquote_step_str,
};

fn parse_cartesian_point(entity: &StepEntity) -> Result<Option<(String, Vec3)>, StepError> {
    let fields = split_top_level_csv(&entity.args)?;
    let label = fields.first().and_then(|s| unquote_step_str(s)).unwrap_or_default();
    let coords_raw = fields
        .get(1)
        .and_then(|s| strip_parens(s))
        .ok_or_else(|| StepError::MalformedStep { reason: format!("invalid coords in #{}", entity.id) })?;
    let coords = split_top_level_csv(coords_raw)?;
    if coords.len() == 2 {
        return Ok(None);
    }
    if coords.len() < 3 {
        return Err(StepError::MalformedStep { reason: format!("expected 3 coords in #{}", entity.id) });
    }
    let x = parse_finite_f64(coords.first().map_or("", String::as_str), "step.pt.x")?;
    let y = parse_finite_f64(coords.get(1).map_or("", String::as_str), "step.pt.y")?;
    let z = parse_finite_f64(coords.get(2).map_or("", String::as_str), "step.pt.z")?;
    Ok(Some((label, Vec3::new(x, y, z))))
}

fn extract_topo_from_label(label: &str) -> Option<TopoId> {
    let candidate = label.rsplit('.').next()?;
    parse_topo_hex(candidate)
}

fn inspect_doc(doc: &StepDocument) -> Result<StepInspection, StepError> {
    let mut entity_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut points = Vec::new();
    let mut solid_names = Vec::new();
    for entity in doc.entities.values() {
        let count = entity_counts.entry(entity.name.clone()).or_insert(0);
        *count = count.saturating_add(1);
        if entity.name == "CARTESIAN_POINT" {
            if let Some((_label, p)) = parse_cartesian_point(entity)? {
                points.push(p);
            }
        } else if entity.name == "MANIFOLD_SOLID_BREP"
            || entity.name == "FACETED_BREP"
            || entity.name == "BREP_WITH_VOIDS"
            || entity.name == "TESSELLATED_SOLID"
        {
            let fields = split_top_level_csv(&entity.args)?;
            if let Some(name) = fields.first().and_then(|s| unquote_step_str(s)) {
                solid_names.push(name);
            }
        }
    }
    let bounds = if points.is_empty() {
        None
    } else {
        Some(Aabb3::from_points(&points)?)
    };
    Ok(StepInspection {
        schema: doc.header.schema.clone(),
        entity_count: doc.entities.len(),
        entity_counts,
        cartesian_point_count: points.len(),
        bounds,
        solid_names,
    })
}

pub fn look_step(input: &str) -> Result<StepInspection, StepError> {
    let doc = parse_step(input)?;
    inspect_doc(&doc)
}

fn lift_vertex_index(
    pt_id: u64,
    points: &BTreeMap<u64, Vec3>,
    vertex_map: &mut BTreeMap<u64, u32>,
    mesh: &mut TriMesh,
) -> Result<u32, StepError> {
    if let Some(&idx) = vertex_map.get(&pt_id) {
        return Ok(idx);
    }
    let pos = points
        .get(&pt_id)
        .copied()
        .ok_or(StepError::MissingStepEntity { id: pt_id })?;
    let idx = mesh.push_vertex(pos)?;
    let _ = vertex_map.insert(pt_id, idx);
    Ok(idx)
}

fn lift_ref_list(raw: &str) -> Result<Vec<u64>, StepError> {
    let inner = strip_parens(raw)
        .ok_or_else(|| StepError::MalformedStep { reason: format!("expected ref list: {raw}") })?;
    let mut out = Vec::new();
    for item in split_top_level_csv(inner)? {
        let id = parse_entity_ref(&item)
            .ok_or_else(|| StepError::MalformedStep { reason: format!("bad ref '{item}'") })?;
        out.push(id);
    }
    Ok(out)
}

fn lift_fan(
    refs: &[u64],
    tag: TopoId,
    points: &BTreeMap<u64, Vec3>,
    vertex_map: &mut BTreeMap<u64, u32>,
    mesh: &mut TriMesh,
) -> Result<(), StepError> {
    let first = *refs.first().ok_or(StepError::EmptyGeometry)?;
    let i0 = lift_vertex_index(first, points, vertex_map, mesh)?;
    for k in 1..refs.len().saturating_sub(1) {
        let r1 = *refs.get(k).ok_or(StepError::EmptyGeometry)?;
        let r2 = *refs.get(k.saturating_add(1)).ok_or(StepError::EmptyGeometry)?;
        let i1 = lift_vertex_index(r1, points, vertex_map, mesh)?;
        let i2 = lift_vertex_index(r2, points, vertex_map, mesh)?;
        mesh.push_triangle([i0, i1, i2], tag)?;
    }
    Ok(())
}

pub fn lift_step(input: &str) -> Result<StepLiftResult, StepError> {
    let doc = parse_step(input)?;
    let inspection = inspect_doc(&doc)?;
    let mut points: BTreeMap<u64, Vec3> = BTreeMap::new();
    let mut lifted_ids: BTreeSet<u64> = BTreeSet::new();
    let mut bound_to_loop: BTreeMap<u64, u64> = BTreeMap::new();
    let mut loop_refs: BTreeMap<u64, (String, Vec<u64>)> = BTreeMap::new();

    for entity in doc.entities.values() {
        match entity.name.as_str() {
            "CARTESIAN_POINT" => {
                if let Some((_label, p)) = parse_cartesian_point(entity)? {
                    let _ = points.insert(entity.id, p);
                }
                let _ = lifted_ids.insert(entity.id);
            }
            "VERTEX_POINT" => {
                let fields = split_top_level_csv(&entity.args)?;
                if let Some(pt_ref) = fields.get(1).and_then(|s| parse_entity_ref(s))
                    && doc.entities.contains_key(&pt_ref)
                {
                    let _ = lifted_ids.insert(entity.id);
                }
            }
            "POLY_LOOP" => {
                let fields = split_top_level_csv(&entity.args)?;
                let label = fields.first().and_then(|s| unquote_step_str(s)).unwrap_or_default();
                if let Some(raw_list) = fields.get(1) {
                    let refs = lift_ref_list(raw_list)?;
                    let _ = loop_refs.insert(entity.id, (label, refs));
                }
            }
            "FACE_OUTER_BOUND" => {
                let fields = split_top_level_csv(&entity.args)?;
                if let Some(loop_id) = fields.get(1).and_then(|s| parse_entity_ref(s)) {
                    let _ = bound_to_loop.insert(entity.id, loop_id);
                    let _ = lifted_ids.insert(entity.id);
                }
            }
            "DIRECTION"
            | "AXIS2_PLACEMENT_3D"
            | "PLANE"
            | "CLOSED_SHELL"
            | "ORIENTED_CLOSED_SHELL"
            | "MANIFOLD_SOLID_BREP"
            | "FACETED_BREP"
            | "BREP_WITH_VOIDS"
            | "TESSELLATED_SOLID"
            | "APPLICATION_CONTEXT"
            | "APPLICATION_PROTOCOL_DEFINITION"
            | "PRODUCT_CONTEXT"
            | "PRODUCT_DEFINITION_CONTEXT"
            | "UNCERTAINTY_MEASURE_WITH_UNIT"
            | "PRODUCT"
            | "PRODUCT_RELATED_PRODUCT_CATEGORY"
            | "PRODUCT_DEFINITION_FORMATION"
            | "PRODUCT_DEFINITION"
            | "PRODUCT_DEFINITION_SHAPE"
            | "SHAPE_DEFINITION_REPRESENTATION"
            | "FACETED_BREP_SHAPE_REPRESENTATION"
            | "ADVANCED_BREP_SHAPE_REPRESENTATION"
            | "TESSELLATED_SHAPE_REPRESENTATION" => {
                let _ = lifted_ids.insert(entity.id);
            }
            "COMPLEX_INSTANCE"
                if entity.args.contains("LENGTH_UNIT")
                    || entity.args.contains("PLANE_ANGLE_UNIT")
                    || entity.args.contains("SOLID_ANGLE_UNIT")
                    || entity.args.contains("GEOMETRIC_REPRESENTATION_CONTEXT") =>
            {
                let _ = lifted_ids.insert(entity.id);
            }
            name if is_pmi_entity_name(name) => {
                let _ = lifted_ids.insert(entity.id);
            }
            _ => {}
        }
    }

    let mut mesh = TriMesh::default();
    let mut vertex_map: BTreeMap<u64, u32> = BTreeMap::new();
    let mut consumed_loops: BTreeSet<u64> = BTreeSet::new();

    for entity in doc.entities.values() {
        if entity.name == "ADVANCED_FACE" || entity.name == "FACE_SURFACE" {
            let fields = split_top_level_csv(&entity.args)?;
            let label = fields.first().and_then(|s| unquote_step_str(s)).unwrap_or_default();
            let topo = extract_topo_from_label(&label)
                .map_or_else(|| TopoId::derive("arc.step.lift.0.1.0", "step.face", &format!("{}", entity.id)), Ok)?;
            if let Some(bounds_raw) = fields.get(1) {
                for bound_id in lift_ref_list(bounds_raw)? {
                    if let Some(&loop_id) = bound_to_loop.get(&bound_id)
                        && let Some((loop_label, refs)) = loop_refs.get(&loop_id)
                        && refs.len() >= 3
                    {
                        let tag = extract_topo_from_label(loop_label).unwrap_or(topo);
                        lift_fan(refs, tag, &points, &mut vertex_map, &mut mesh)?;
                        let _ = consumed_loops.insert(loop_id);
                        let _ = lifted_ids.insert(loop_id);
                        let _ = lifted_ids.insert(entity.id);
                    }
                }
            }
        } else if entity.name == "TRIANGULATED_FACE" {
            let fields = split_top_level_csv(&entity.args)?;
            let label = fields.first().and_then(|s| unquote_step_str(s)).unwrap_or_default();
            let topo = extract_topo_from_label(&label)
                .map_or_else(|| TopoId::derive("arc.step.lift.0.1.0", "step.triface", &format!("{}", entity.id)), Ok)?;
            if let Some(raw_refs) = fields.get(1) {
                let refs = lift_ref_list(raw_refs)?;
                if refs.len() >= 3 && refs.len() % 3 == 0 {
                    let mut k = 0_usize;
                    while k.saturating_add(2) < refs.len() {
                        let r0 = *refs.get(k).ok_or(StepError::EmptyGeometry)?;
                        let r1 = *refs.get(k.saturating_add(1)).ok_or(StepError::EmptyGeometry)?;
                        let r2 = *refs.get(k.saturating_add(2)).ok_or(StepError::EmptyGeometry)?;
                        let i0 = lift_vertex_index(r0, &points, &mut vertex_map, &mut mesh)?;
                        let i1 = lift_vertex_index(r1, &points, &mut vertex_map, &mut mesh)?;
                        let i2 = lift_vertex_index(r2, &points, &mut vertex_map, &mut mesh)?;
                        mesh.push_triangle([i0, i1, i2], topo)?;
                        k = k.saturating_add(3);
                    }
                    let _ = lifted_ids.insert(entity.id);
                }
            }
        }
    }

    for (&loop_id, (loop_label, refs)) in &loop_refs {
        if !consumed_loops.contains(&loop_id) && refs.len() >= 3 {
            let tag = extract_topo_from_label(loop_label)
                .map_or_else(|| TopoId::derive("arc.step.lift.0.1.0", "step.loop", &format!("{loop_id}")), Ok)?;
            lift_fan(refs, tag, &points, &mut vertex_map, &mut mesh)?;
            let _ = lifted_ids.insert(loop_id);
        }
    }

    let mut skipped_entities = Vec::new();
    for entity in doc.entities.values() {
        if !lifted_ids.contains(&entity.id) {
            skipped_entities.push((entity.id, entity.name.clone()));
        }
    }

    if mesh.triangle_count() == 0 {
        return Err(StepError::EmptyGeometry);
    }

    let report = LiftReport {
        lifted_entities: lifted_ids.len(),
        skipped_entities,
    };
    report.verify_accounting(doc.entities.len())?;
    Ok(StepLiftResult { mesh, report, inspection })
}
