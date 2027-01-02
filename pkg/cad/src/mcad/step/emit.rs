use std::collections::HashMap;
use std::fmt::Write as _;

use arc_kernel::geom::{BrepArena, SolidId, Vec3};
use arc_kernel::mesh::{tessellate_solid, validate_watertight, TessOptions, TriMesh};

use crate::mcad::error::StepError;
use crate::mcad::num::format_real_step;
use crate::mcad::{GENERATOR, STEP_SCHEMA_AP242};

const FIXED_TIMESTAMP: &str = "2026-01-01T00:00:00";

pub(crate) struct StepWriter {
    next_id: u64,
    pub(crate) data: String,
    points: HashMap<(String, String, String), u64>,
    dirs: HashMap<(String, String, String), u64>,
    frames: HashMap<(u64, u64, u64), u64>,
    planes: HashMap<u64, u64>,
}

impl StepWriter {
    pub(crate) fn new() -> Self {
        Self {
            next_id: 1,
            data: String::new(),
            points: HashMap::new(),
            dirs: HashMap::new(),
            frames: HashMap::new(),
            planes: HashMap::new(),
        }
    }

    fn alloc_id(&mut self) -> Result<u64, StepError> {
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or(StepError::IntegerOverflow { context: "step.entity_id" })?;
        Ok(id)
    }

    fn emit_raw(&mut self, body: &str) -> Result<u64, StepError> {
        let id = self.alloc_id()?;
        writeln!(self.data, "#{id} = {body};")
            .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
        Ok(id)
    }

    pub(crate) fn emit(&mut self, entity_name: &str, args: &str) -> Result<u64, StepError> {
        let id = self.alloc_id()?;
        writeln!(self.data, "#{id} = {entity_name}({args});")
            .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
        Ok(id)
    }

    fn emit_point_dedup(&mut self, label: &str, p: Vec3) -> Result<u64, StepError> {
        let x = format_real_step(p.x, "step.x")?;
        let y = format_real_step(p.y, "step.y")?;
        let z = format_real_step(p.z, "step.z")?;
        let key = (x, y, z);
        if let Some(&id) = self.points.get(&key) {
            return Ok(id);
        }
        let args = format!("'{}',({},{},{})", escape_step_str(label), key.0, key.1, key.2);
        let id = self.emit("CARTESIAN_POINT", &args)?;
        let _ = self.points.insert(key, id);
        Ok(id)
    }

    fn emit_dir_dedup(&mut self, label: &str, d: Vec3) -> Result<u64, StepError> {
        let x = format_real_step(d.x, "step.dir.x")?;
        let y = format_real_step(d.y, "step.dir.y")?;
        let z = format_real_step(d.z, "step.dir.z")?;
        let key = (x, y, z);
        if let Some(&id) = self.dirs.get(&key) {
            return Ok(id);
        }
        let args = format!("'{}',({},{},{})", escape_step_str(label), key.0, key.1, key.2);
        let id = self.emit("DIRECTION", &args)?;
        let _ = self.dirs.insert(key, id);
        Ok(id)
    }

    fn emit_plane_dedup(
        &mut self,
        tag_hex: &str,
        a: Vec3,
        b: Vec3,
        c: Vec3,
    ) -> Result<u64, StepError> {
        let raw_n = (b - a).cross(c - a);
        let normal = raw_n.try_normalize().unwrap_or(Vec3::UNIT_Z);
        let (u_axis, _v_axis) =
            Vec3::orthonormal_basis(normal).unwrap_or((Vec3::UNIT_X, Vec3::UNIT_Y));
        let origin_id = self.emit_point_dedup(&format!("arc.org.{tag_hex}"), a)?;
        let axis_id = self.emit_dir_dedup(&format!("arc.ax.{tag_hex}"), normal)?;
        let ref_id = self.emit_dir_dedup(&format!("arc.ref.{tag_hex}"), u_axis)?;
        let frame_key = (origin_id, axis_id, ref_id);
        let placement_id = match self.frames.get(&frame_key).copied() {
            Some(id) => id,
            None => {
                let id = self.emit(
                    "AXIS2_PLACEMENT_3D",
                    &format!("'arc.pl.{tag_hex}',#{origin_id},#{axis_id},#{ref_id}"),
                )?;
                let _ = self.frames.insert(frame_key, id);
                id
            }
        };
        if let Some(&id) = self.planes.get(&placement_id) {
            return Ok(id);
        }
        let id = self.emit("PLANE", &format!("'arc.pln.{tag_hex}',#{placement_id}"))?;
        let _ = self.planes.insert(placement_id, id);
        Ok(id)
    }
}

pub(crate) fn escape_step_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch == '\'' {
            out.push_str("''");
        } else if ch.is_control() {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out
}

pub(crate) fn format_ref_list(ids: &[u64]) -> Result<String, StepError> {
    let mut out = String::new();
    for (idx, id) in ids.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        write!(out, "#{id}")
            .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
    }
    Ok(out)
}

pub(crate) fn wrap_step_document(file_name: &str, body: &str) -> Result<String, StepError> {
    let escaped = escape_step_str(file_name);
    let mut out = String::with_capacity(body.len().saturating_add(512));
    writeln!(out, "ISO-10303-21;")
        .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
    writeln!(out, "HEADER;")
        .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
    writeln!(
        out,
        "FILE_DESCRIPTION(('Arc AP242 model generated by {GENERATOR}'),'2;1');"
    )
    .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
    writeln!(
        out,
        "FILE_NAME('{escaped}.stp','{FIXED_TIMESTAMP}',('arc'),('arc'),'{GENERATOR}','{GENERATOR}','');"
    )
    .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
    writeln!(out, "FILE_SCHEMA(('{STEP_SCHEMA_AP242}'));")
        .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
    writeln!(out, "ENDSEC;")
        .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
    writeln!(out, "DATA;")
        .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
    out.push_str(body);
    writeln!(out, "ENDSEC;")
        .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
    writeln!(out, "END-ISO-10303-21;")
        .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
    Ok(out)
}

fn find_root(parent: &mut [usize], mut x: usize) -> usize {
    while let Some(&p) = parent.get(x) {
        if p == x {
            break;
        }
        let Some(&gp) = parent.get(p) else { break };
        if let Some(slot) = parent.get_mut(x) {
            *slot = gp;
        }
        x = gp;
    }
    x
}

fn emit_shell_components(
    mesh: &TriMesh,
    point_ids: &[u64],
) -> Vec<(Vec<usize>, f64, [f64; 6])> {
    let t_count = mesh.triangle_count();
    let mut parent: Vec<usize> = (0..t_count).collect();
    let mut edge_owner: HashMap<(u64, u64), usize> = HashMap::new();
    for ti in 0..t_count {
        let Some(idx) = mesh.indices.get(ti).copied() else { continue };
        let (Some(&p0), Some(&p1), Some(&p2)) = (
            usize::try_from(idx[0]).ok().and_then(|i| point_ids.get(i)),
            usize::try_from(idx[1]).ok().and_then(|i| point_ids.get(i)),
            usize::try_from(idx[2]).ok().and_then(|i| point_ids.get(i)),
        ) else {
            continue;
        };
        for (a, b) in [(p0, p1), (p1, p2), (p2, p0)] {
            let key = if a <= b { (a, b) } else { (b, a) };
            match edge_owner.get(&key).copied() {
                Some(other) => {
                    let (ra, rb) = (find_root(&mut parent, ti), find_root(&mut parent, other));
                    if ra != rb && let Some(slot) = parent.get_mut(rb) {
                        *slot = ra;
                    }
                }
                None => {
                    let _ = edge_owner.insert(key, ti);
                }
            }
        }
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut roots: Vec<usize> = Vec::new();
    for ti in 0..t_count {
        let r = find_root(&mut parent, ti);
        groups.entry(r).or_insert_with(|| {
            roots.push(r);
            Vec::new()
        }).push(ti);
    }
    roots.into_iter().filter_map(|r| {
        let tris = groups.remove(&r)?;
        let mut vol6 = 0.0_f64;
        let mut b = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for &ti in &tris {
            if let Ok(([a, c, d], _)) = mesh.triangle(ti) {
                vol6 += a.dot(c.cross(d));
                for p in [a, c, d] {
                    b = [b[0].min(p.x), b[1].min(p.y), b[2].min(p.z), b[3].max(p.x), b[4].max(p.y), b[5].max(p.z)];
                }
            }
        }
        Some((tris, vol6 / 6.0, b))
    }).collect()
}

fn aabb_contains(outer: [f64; 6], inner: [f64; 6]) -> bool {
    inner[0] >= outer[0]
        && inner[1] >= outer[1]
        && inner[2] >= outer[2]
        && inner[3] <= outer[3]
        && inner[4] <= outer[4]
        && inner[5] <= outer[5]
}

fn emit_product_wrapper(
    writer: &mut StepWriter,
    part_name: &str,
    rep_entity: &str,
    solid_ids: &[u64],
) -> Result<(), StepError> {
    let esc = escape_step_str(part_name);
    let app = writer.emit("APPLICATION_CONTEXT", "'managed model-based 3D engineering'")?;
    let _ = writer.emit("APPLICATION_PROTOCOL_DEFINITION", &format!("'international standard','ap242_managed_model_based_3d_engineering',2020,#{app}"))?;
    let pc = writer.emit("PRODUCT_CONTEXT", &format!("'',#{app},'mechanical'"))?;
    let pdc = writer.emit("PRODUCT_DEFINITION_CONTEXT", &format!("'part definition',#{app},'design'"))?;
    let len_id = writer.emit_raw("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))")?;
    let ang_id = writer.emit_raw("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))")?;
    let sol_id = writer.emit_raw("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())")?;
    let unc = writer.emit("UNCERTAINTY_MEASURE_WITH_UNIT", &format!("LENGTH_MEASURE(1.E-5),#{len_id},'distance_accuracy_value',''"))?;
    let ctx_id = writer.emit_raw(&format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{len_id},#{ang_id},#{sol_id}))REPRESENTATION_CONTEXT('',''))"
    ))?;
    let origin = writer.emit_point_dedup("arc.origin", Vec3::ZERO)?;
    let z_dir = writer.emit_dir_dedup("arc.z", Vec3::UNIT_Z)?;
    let x_dir = writer.emit_dir_dedup("arc.x", Vec3::UNIT_X)?;
    let pl = writer.emit("AXIS2_PLACEMENT_3D", &format!("'arc.world',#{origin},#{z_dir},#{x_dir}"))?;
    let mut items = Vec::with_capacity(solid_ids.len().saturating_add(1));
    items.push(pl);
    items.extend_from_slice(solid_ids);
    let rep = writer.emit(rep_entity, &format!("'{esc}',({}),#{ctx_id}", format_ref_list(&items)?))?;
    let prod = writer.emit("PRODUCT", &format!("'{esc}','{esc}','',(#{pc})"))?;
    let _ = writer.emit("PRODUCT_RELATED_PRODUCT_CATEGORY", &format!("'part','',(#{prod})"))?;
    let pdf = writer.emit("PRODUCT_DEFINITION_FORMATION", &format!("'','',#{prod}"))?;
    let pd = writer.emit("PRODUCT_DEFINITION", &format!("'design','',#{pdf},#{pdc}"))?;
    let pds = writer.emit("PRODUCT_DEFINITION_SHAPE", &format!("'','',#{pd}"))?;
    let _ = writer.emit("SHAPE_DEFINITION_REPRESENTATION", &format!("#{pds},#{rep}"))?;
    Ok(())
}

pub(crate) fn emit_mesh_solids(
    writer: &mut StepWriter,
    solid_label: &str,
    mesh: &TriMesh,
    watertight: bool,
    faceted_brep: bool,
) -> Result<Vec<u64>, StepError> {
    mesh.validate_buffers()?;
    if mesh.triangle_count() == 0 {
        return Err(StepError::EmptyGeometry);
    }

    let mut point_ids = Vec::with_capacity(mesh.vertex_count());
    let mut vertex_ids = Vec::with_capacity(mesh.vertex_count());
    for vi in 0..mesh.vertex_count() {
        let vi_u32 = u32::try_from(vi)
            .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
        let p = mesh.vertex(vi_u32)?;
        let pt_id = writer.emit_point_dedup(&format!("arc.pt.{vi}"), p)?;
        let vx_id = writer.emit("VERTEX_POINT", &format!("'arc.vx.{vi}',#{pt_id}"))?;
        point_ids.push(pt_id);
        vertex_ids.push(vx_id);
    }

    let face_kind = if watertight && !faceted_brep {
        "ADVANCED_FACE"
    } else {
        "FACE_SURFACE"
    };
    let solid_kind = if !watertight {
        "TESSELLATED_SOLID"
    } else if faceted_brep {
        "FACETED_BREP"
    } else {
        "MANIFOLD_SOLID_BREP"
    };

    let mut face_ids = vec![0_u64; mesh.triangle_count()];
    for ti in 0..mesh.triangle_count() {
        let ([a, b, c], tag) = mesh.triangle(ti)?;
        let idx = mesh
            .indices
            .get(ti)
            .copied()
            .ok_or(StepError::MalformedStep { reason: format!("missing triangle {ti}") })?;
        let i0 = usize::try_from(idx[0])
            .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
        let i1 = usize::try_from(idx[1])
            .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
        let i2 = usize::try_from(idx[2])
            .map_err(|err| StepError::MalformedStep { reason: err.to_string() })?;
        let p0 = point_ids
            .get(i0)
            .copied()
            .ok_or(StepError::MissingStepEntity { id: u64::from(idx[0]) })?;
        let p1 = point_ids
            .get(i1)
            .copied()
            .ok_or(StepError::MissingStepEntity { id: u64::from(idx[1]) })?;
        let p2 = point_ids
            .get(i2)
            .copied()
            .ok_or(StepError::MissingStepEntity { id: u64::from(idx[2]) })?;
        let tag_hex = tag.to_hex();
        let loop_id = writer.emit(
            "POLY_LOOP",
            &format!("'arc.loop.{tag_hex}',(#{p0},#{p1},#{p2})"),
        )?;
        let bound_id = writer.emit(
            "FACE_OUTER_BOUND",
            &format!("'arc.bound.{tag_hex}',#{loop_id},.T."),
        )?;
        let plane_id = writer.emit_plane_dedup(&tag_hex, a, b, c)?;
        let face_id = writer.emit(
            face_kind,
            &format!("'arc.face.{tag_hex}',(#{bound_id}),#{plane_id},.T."),
        )?;
        if let Some(slot) = face_ids.get_mut(ti) {
            *slot = face_id;
        }
    }

    let escaped_label = escape_step_str(solid_label);
    if !watertight {
        let ref_list = format_ref_list(&face_ids)?;
        let shell_id = writer.emit("CLOSED_SHELL", &format!("'{escaped_label}',({ref_list})"))?;
        let sid = writer.emit(solid_kind, &format!("'{escaped_label}',#{shell_id}"))?;
        return Ok(vec![sid]);
    }

    let components = emit_shell_components(mesh, &point_ids);
    if components.len() <= 1 {
        let ref_list = format_ref_list(&face_ids)?;
        let shell_id = writer.emit("CLOSED_SHELL", &format!("'{escaped_label}',({ref_list})"))?;
        let sid = writer.emit(solid_kind, &format!("'{escaped_label}',#{shell_id}"))?;
        return Ok(vec![sid]);
    }

    let mut shell_meta = Vec::with_capacity(components.len());
    for (tris, vol, aabb) in components {
        let mut s_faces = Vec::with_capacity(tris.len());
        for ti in tris {
            if let Some(&fid) = face_ids.get(ti) {
                s_faces.push(fid);
            }
        }
        let ref_list = format_ref_list(&s_faces)?;
        let sh_id = writer.emit("CLOSED_SHELL", &format!("'{escaped_label}',({ref_list})"))?;
        shell_meta.push((sh_id, vol, aabb));
    }

    let mut void_assign: Vec<Vec<u64>> = vec![Vec::new(); shell_meta.len()];
    let mut is_outer: Vec<bool> = shell_meta.iter().map(|&(_, vol, _)| vol > 0.0).collect();
    for (vi, &(_, v_vol, v_box)) in shell_meta.iter().enumerate() {
        if v_vol >= 0.0 {
            continue;
        }
        let mut best: Option<(usize, f64)> = None;
        for (oi, &(_, o_vol, o_box)) in shell_meta.iter().enumerate() {
            if o_vol <= 0.0 || oi == vi || !aabb_contains(o_box, v_box) {
                continue;
            }
            if best.is_none_or(|(_, b_vol)| o_vol < b_vol) {
                best = Some((oi, o_vol));
            }
        }
        if let Some((oi, _)) = best {
            let v_sh = shell_meta.get(vi).map(|m| m.0).unwrap_or(0);
            if let Some(list) = void_assign.get_mut(oi) {
                list.push(v_sh);
            }
        } else if let Some(flag) = is_outer.get_mut(vi) {
            *flag = true;
        }
    }

    let mut solid_ids = Vec::new();
    for (idx, &(sh_id, _, _)) in shell_meta.iter().enumerate() {
        if !is_outer.get(idx).copied().unwrap_or(false) {
            continue;
        }
        let voids = void_assign.get(idx).map(Vec::as_slice).unwrap_or(&[]);
        if voids.is_empty() {
            let sid = writer.emit(solid_kind, &format!("'{escaped_label}',#{sh_id}"))?;
            solid_ids.push(sid);
        } else {
            let mut ocs_ids = Vec::with_capacity(voids.len());
            for &v_sh in voids {
                let ocs = writer.emit(
                    "ORIENTED_CLOSED_SHELL",
                    &format!("'',*,#{v_sh},.T."),
                )?;
                ocs_ids.push(ocs);
            }
            let v_refs = format_ref_list(&ocs_ids)?;
            let sid = writer.emit(
                "BREP_WITH_VOIDS",
                &format!("'{escaped_label}',#{sh_id},({v_refs})"),
            )?;
            solid_ids.push(sid);
        }
    }
    if solid_ids.is_empty() {
        let ref_list = format_ref_list(&face_ids)?;
        let shell_id = writer.emit("CLOSED_SHELL", &format!("'{escaped_label}',({ref_list})"))?;
        let sid = writer.emit(solid_kind, &format!("'{escaped_label}',#{shell_id}"))?;
        solid_ids.push(sid);
    }
    Ok(solid_ids)
}

pub(crate) fn emit_mesh_entities(
    writer: &mut StepWriter,
    solid_label: &str,
    mesh: &TriMesh,
    use_manifold_solid: bool,
) -> Result<u64, StepError> {
    let ids = emit_mesh_solids(writer, solid_label, mesh, use_manifold_solid, false)?;
    ids.first().copied().ok_or(StepError::EmptyGeometry)
}

pub fn emit_step_mesh(name: &str, mesh: &TriMesh) -> Result<String, StepError> {
    if name.trim().is_empty() {
        return Err(StepError::MalformedStep { reason: "empty part name".to_owned() });
    }
    let watertight = validate_watertight(mesh)?.is_watertight;
    let mut writer = StepWriter::new();
    let solid_ids = emit_mesh_solids(&mut writer, &format!("arc.solid.{name}"), mesh, watertight, watertight)?;
    let rep_entity = if watertight {
        "FACETED_BREP_SHAPE_REPRESENTATION"
    } else {
        "TESSELLATED_SHAPE_REPRESENTATION"
    };
    emit_product_wrapper(&mut writer, name, rep_entity, &solid_ids)?;
    wrap_step_document(name, &writer.data)
}

pub fn emit_step_solid(
    name: &str,
    arena: &BrepArena,
    solid_id: SolidId,
    tess_opts: TessOptions,
) -> Result<String, StepError> {
    if name.trim().is_empty() {
        return Err(StepError::MalformedStep { reason: "empty part name".to_owned() });
    }
    let solid = arena.solid(solid_id)?;
    let mesh = tessellate_solid(arena, solid_id, tess_opts)?;
    let label = format!("arc.solid.{}", solid.topo.id.to_hex());
    let mut writer = StepWriter::new();
    let solid_ids = emit_mesh_solids(&mut writer, &label, &mesh, true, false)?;
    emit_product_wrapper(&mut writer, name, "FACETED_BREP_SHAPE_REPRESENTATION", &solid_ids)?;
    wrap_step_document(name, &writer.data)
}
