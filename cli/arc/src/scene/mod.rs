use arc_compiler::eval::{EvaluatedKinematics, EvaluatedSolidScene, SolidOpKind};
use arc_kernel::geom::{TopoId, Transform3, Vec3};
use arc_cad::mcad::{
    GlbNodePart, PbrMaterial, SurfaceFinish, build_radial_explode_clip, encode_glb_scene,
    sanitize_part_name,
};
use arc_kernel::mesh::{AssemblyBody, MotionStep, TriMesh};
use arc_compiler::syntax::parse;

pub(crate) mod anim;
pub(crate) mod dossier;
pub(crate) mod dossier_meta;
pub(crate) mod focus_2d;
pub(crate) mod svg_zoom;

use crate::error::DriveError;
use crate::scene::anim::{build_motion_clip_from_joints, encode_fallback_glb, mesh_for_body};

pub(crate) struct ScenePart {
    pub name: String,
    pub part_type: String,
    pub mesh: TriMesh,
    pub material: PbrMaterial,
    pub material_name: String,
    pub base_pose: Transform3,
    pub topo_id: TopoId,
    pub source_file: String,
    pub source_line: Option<u32>,
    pub joint_index: Option<usize>,
}

pub(crate) struct ExtractedScene {
    pub parts: Vec<ScenePart>,
    pub kinematics: EvaluatedKinematics,
}

impl ExtractedScene {
    pub(crate) fn has_model(&self) -> bool {
        !self.parts.is_empty() || !self.kinematics.joints.is_empty()
    }

    pub(crate) fn to_assembly_bodies(&self) -> Vec<AssemblyBody> {
        self.parts
            .iter()
            .map(|p| AssemblyBody {
                name: p.name.clone(),
                part_type: p.part_type.clone(),
                mesh: p.mesh.clone(),
                pose: p.base_pose,
                bends: false,
            })
            .collect()
    }

    pub(crate) fn sample_motion_steps(&self, steps: usize) -> Vec<MotionStep> {
        if self.kinematics.joints.is_empty() || steps == 0 {
            return Vec::new();
        }
        let frames = arc_compiler::eval::sample_motion_poses(&self.kinematics, steps);
        let mut out = Vec::with_capacity(frames.len());
        for frame in &frames {
            let angle_rad = self.kinematics.motion_driver_angle(frame);
            let mut poses = Vec::with_capacity(self.parts.len());
            for part in &self.parts {
                let pose = self
                    .kinematics
                    .pose_for_joint(part.base_pose, part.joint_index, frame);
                poses.push((part.name.clone(), pose));
            }
            out.push(MotionStep {
                time_s: frame.t * EvaluatedKinematics::MOTION_DURATION_S,
                label: frame.name.clone(),
                angle_rad,
                poses,
            });
        }
        out
    }
}

pub(crate) fn extract_scene_from_source(
    pkg: &str,
    file_name: &str,
    source: &str,
    fallback_mesh: &TriMesh,
) -> Result<ExtractedScene, DriveError> {
    let parsed = parse(source);
    if !parsed.errors.is_empty() {
        return Ok(ExtractedScene {
            parts: Vec::new(),
            kinematics: EvaluatedKinematics::default(),
        });
    }
    let Some((scene, kin)) = EvaluatedKinematics::extract_best_scene(&parsed.file) else {
        return Ok(ExtractedScene {
            parts: Vec::new(),
            kinematics: EvaluatedKinematics::default(),
        });
    };
    let parts = build_scene_parts(pkg, file_name, source, &scene, &kin, fallback_mesh)?;
    Ok(ExtractedScene {
        parts,
        kinematics: kin,
    })
}

pub(crate) fn emit_glb_from_source(
    pkg: &str,
    file_name: &str,
    source: &str,
    fallback_mesh: &TriMesh,
) -> Result<Vec<u8>, DriveError> {
    let extracted = extract_scene_from_source(pkg, file_name, source, fallback_mesh)?;
    if !extracted.has_model() || extracted.parts.is_empty() {
        let parsed = parse(source);
        return Ok(encode_fallback_glb(pkg, file_name, &parsed.file, fallback_mesh)?);
    }
    let nodes: Vec<GlbNodePart<'_>> = extracted
        .parts
        .iter()
        .map(|p| {
            let t = p.base_pose.translation();
            GlbNodePart {
                name: p.name.clone(),
                mesh: &p.mesh,
                material: p.material.clone(),
                translation: [
                    EvaluatedKinematics::f64_to_f32(t.x),
                    EvaluatedKinematics::f64_to_f32(t.y),
                    EvaluatedKinematics::f64_to_f32(t.z),
                ],
                rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
                topo_id: p.topo_id,
                source_file: Some(p.source_file.clone()),
                source_line: p.source_line,
            }
        })
        .collect();
    let node_joints: Vec<Option<usize>> = extracted.parts.iter().map(|p| p.joint_index).collect();
    let node_trans: Vec<[f32; 3]> = nodes.iter().map(|n| n.translation).collect();
    let mut clips = Vec::new();
    if let Some(motion) =
        build_motion_clip_from_joints(&node_joints, &node_trans, &extracted.kinematics)
    {
        clips.push(motion);
    }
    let explode = build_radial_explode_clip(&nodes);
    if !explode.tracks.is_empty() {
        clips.push(explode);
    }
    Ok(encode_glb_scene(&nodes, &clips)?)
}

fn build_scene_parts(
    pkg: &str,
    file_name: &str,
    source: &str,
    scene: &EvaluatedSolidScene,
    kin: &EvaluatedKinematics,
    fallback_mesh: &TriMesh,
) -> Result<Vec<ScenePart>, DriveError> {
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
        let base_pose = Transform3::from_translation(Vec3::new(ax, ay, az))?;
        out.push(ScenePart {
            name: sanitize_part_name(&body.name, pkg, idx),
            part_type: body.op_kind.as_str().to_owned(),
            mesh,
            material,
            material_name: mat_name.to_owned(),
            base_pose,
            topo_id,
            source_file: file_name.to_owned(),
            source_line: line,
            joint_index,
        });
    }
    if out.is_empty() && !kin.joints.is_empty() {
        for (ji, joint) in kin.joints.iter().enumerate() {
            let [ax, ay, az] = joint.at.unwrap_or([0.0, 0.0, 0.0]);
            let topo_id = TopoId::derive(&joint.name, "joint", &ji.to_string())?;
            let line = Some(joint.source_span.line_col(source).0);
            let base_pose = Transform3::from_translation(Vec3::new(ax, ay, az))?;
            out.push(ScenePart {
                name: sanitize_part_name(&joint.name, pkg, ji),
                part_type: joint.kind.as_str().to_owned(),
                mesh: fallback_mesh.clone(),
                material: PbrMaterial::from_engineering_name("steel", Some(SurfaceFinish::Machined)),
                material_name: "steel".to_owned(),
                base_pose,
                topo_id,
                source_file: file_name.to_owned(),
                source_line: line,
                joint_index: Some(ji),
            });
        }
    }
    Ok(out)
}
