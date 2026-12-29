use arc_compiler::eval::{EvaluatedKinematics, EvaluatedSolidScene, SolidOpKind};
use arc_kernel::geom::TopoId;
use arc_cad::mcad::{
    GlbNodePart, PbrMaterial, SurfaceFinish, build_radial_explode_clip, encode_glb_scene,
    sanitize_part_name,
};
use arc_kernel::mesh::TriMesh;
use arc_compiler::syntax::parse;

use crate::error::ApiError;
use crate::glb_anim::{build_motion_clip_from_joints, encode_fallback_glb, mesh_for_body};

struct BuiltPart {
    name: String,
    mesh: TriMesh,
    material: PbrMaterial,
    translation: [f32; 3],
    rotation_xyzw: [f32; 4],
    topo_id: TopoId,
    source_file: String,
    source_line: Option<u32>,
    joint_index: Option<usize>,
}

pub(crate) fn emit_glb_from_source(
    design_name: &str,
    file_name: &str,
    source: &str,
    fallback_mesh: &TriMesh,
) -> Result<Vec<u8>, ApiError> {
    let parsed = parse(source);
    if !parsed.errors.is_empty() {
        return Ok(encode_fallback_glb(design_name, file_name, &parsed.file, fallback_mesh)?);
    }
    let Some((scene, kin)) = EvaluatedKinematics::extract_best_scene(&parsed.file) else {
        return Ok(encode_fallback_glb(design_name, file_name, &parsed.file, fallback_mesh)?);
    };
    if scene.bodies.is_empty() && kin.joints.is_empty() {
        return Ok(encode_fallback_glb(design_name, file_name, &parsed.file, fallback_mesh)?);
    }

    let built = build_parts(design_name, file_name, source, &scene, &kin, fallback_mesh)?;
    if built.is_empty() {
        return Ok(encode_fallback_glb(design_name, file_name, &parsed.file, fallback_mesh)?);
    }
    let nodes: Vec<GlbNodePart<'_>> = built
        .iter()
        .map(|p| GlbNodePart {
            name: p.name.clone(),
            mesh: &p.mesh,
            material: p.material.clone(),
            translation: p.translation,
            rotation_xyzw: p.rotation_xyzw,
            scale: [1.0, 1.0, 1.0],
            topo_id: p.topo_id,
            source_file: Some(p.source_file.clone()),
            source_line: p.source_line,
        })
        .collect();
    let node_joints: Vec<Option<usize>> = built.iter().map(|p| p.joint_index).collect();
    let node_trans: Vec<[f32; 3]> = built.iter().map(|p| p.translation).collect();

    let mut clips = Vec::new();
    if let Some(motion) = build_motion_clip_from_joints(&node_joints, &node_trans, &kin) {
        clips.push(motion);
    }
    let explode = build_radial_explode_clip(&nodes);
    if !explode.tracks.is_empty() {
        clips.push(explode);
    }
    Ok(encode_glb_scene(&nodes, &clips)?)
}

fn build_parts(
    design_name: &str,
    file_name: &str,
    source: &str,
    scene: &EvaluatedSolidScene,
    kin: &EvaluatedKinematics,
    fallback_mesh: &TriMesh,
) -> Result<Vec<BuiltPart>, ApiError> {
    let mut out = Vec::new();
    for (idx, body) in scene.bodies.iter().enumerate() {
        if matches!(body.op_kind, SolidOpKind::Fillet | SolidOpKind::Chamfer)
            && body.params.contains_key("target")
        {
            continue;
        }
        let joint_index = kin.match_joint_index(&body.name);
        let [ax, ay, az] = body
            .params
            .get("at")
            .and_then(EvaluatedKinematics::value_to_vec3)
            .or_else(|| joint_index.and_then(|ji| kin.joints.get(ji).and_then(|j| j.at)))
            .unwrap_or([0.0, 0.0, 0.0]);
        let mesh = mesh_for_body(body, idx)?;
        let finish = SurfaceFinish::parse(body.finish.as_deref());
        let mat_name = body.material.as_deref().unwrap_or("alloy");
        let material = PbrMaterial::from_engineering_name(mat_name, finish);
        let topo_id = TopoId::derive(&body.name, body.op_kind.as_str(), "body")?;
        let line = Some(body.source_span.line_col(source).0);
        out.push(BuiltPart {
            name: sanitize_part_name(&body.name, design_name, idx),
            mesh,
            material,
            translation: [
                EvaluatedKinematics::f64_to_f32(ax),
                EvaluatedKinematics::f64_to_f32(ay),
                EvaluatedKinematics::f64_to_f32(az),
            ],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            topo_id,
            source_file: file_name.to_owned(),
            source_line: line,
            joint_index,
        });
    }
    if out.is_empty() {
        for (ji, joint) in kin.joints.iter().enumerate() {
            let [ax, ay, az] = joint.at.unwrap_or([0.0, 0.0, 0.0]);
            let topo_id = TopoId::derive(&joint.name, "joint", &ji.to_string())?;
            let line = Some(joint.source_span.line_col(source).0);
            out.push(BuiltPart {
                name: sanitize_part_name(&joint.name, design_name, ji),
                mesh: fallback_mesh.clone(),
                material: PbrMaterial::from_engineering_name("steel", Some(SurfaceFinish::Machined)),
                translation: [
                    EvaluatedKinematics::f64_to_f32(ax),
                    EvaluatedKinematics::f64_to_f32(ay),
                    EvaluatedKinematics::f64_to_f32(az),
                ],
                rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
                topo_id,
                source_file: file_name.to_owned(),
                source_line: line,
                joint_index: Some(ji),
            });
        }
    }
    Ok(out)
}
