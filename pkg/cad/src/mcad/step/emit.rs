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

    pub(crate) fn emit(&mut self, entity_name: &str, args: &str) -> Result<u64, StepError> {
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or(StepError::IntegerOverflow { context: "step.entity_id" })?;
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

pub(crate) fn emit_mesh_entities(
    writer: &mut StepWriter,
    solid_label: &str,
    mesh: &TriMesh,
    use_manifold_solid: bool,
) -> Result<u64, StepError> {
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

    let mut face_ids = Vec::with_capacity(mesh.triangle_count());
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
        let face_kind = if use_manifold_solid { "ADVANCED_FACE" } else { "FACE_SURFACE" };
        let face_id = writer.emit(
            face_kind,
            &format!("'arc.face.{tag_hex}',(#{bound_id}),#{plane_id},.T."),
        )?;
        face_ids.push(face_id);
    }

    let ref_list = format_ref_list(&face_ids)?;
    let shell_id = writer.emit(
        "CLOSED_SHELL",
        &format!("'{}',({ref_list})", escape_step_str(solid_label)),
    )?;
    let solid_kind = if use_manifold_solid {
        "MANIFOLD_SOLID_BREP"
    } else {
        "TESSELLATED_SOLID"
    };
    writer.emit(
        solid_kind,
        &format!("'{}',#{shell_id}", escape_step_str(solid_label)),
    )
}

pub fn emit_step_mesh(name: &str, mesh: &TriMesh) -> Result<String, StepError> {
    if name.trim().is_empty() {
        return Err(StepError::MalformedStep { reason: "empty part name".to_owned() });
    }
    let watertight = validate_watertight(mesh)?.is_watertight;
    let mut writer = StepWriter::new();
    let _solid_id = emit_mesh_entities(&mut writer, &format!("arc.solid.{name}"), mesh, watertight)?;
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
    let _entity_id = emit_mesh_entities(&mut writer, &label, &mesh, true)?;
    wrap_step_document(name, &writer.data)
}
