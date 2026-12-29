pub(crate) mod anim;
pub(crate) mod fea;
pub(crate) mod gear_mesh;
pub(crate) mod paper;

use core::f64::consts::TAU;

use arc_eval::{
    EvalConfig, EvaluatedBody, EvaluatedKinematics, EvaluatedSolidScene, JointKindLower,
    SolidOpKind, extract_kinematics, extract_solid_scene, sample_motion_poses,
};
use arc_geom::{
    BrepArena, Profile2, SolidTriSurface, TopoId, Transform3, Vec3, extrude_profile,
    revolve_profile,
};
use arc_mcad::{
    AnimClip, GlbNodePart, PbrMaterial, RichGlbNodePart, SurfaceFinish, build_spin_track,
    encode_glb_rich_scene, encode_glb_scene,
};
use arc_mesh::{AssemblyBody, MotionStep, TessOptions, TriMesh, tessellate_solid};
use arc_syntax::{File, ItemKind};

use crate::error::PlaygroundError;
use crate::scene::anim::{
    MOTION_DURATION_S, axis_orientation, build_motion_clip_from_joints, f64_to_f32,
    make_explode_clip, match_joint_index, parse_surface_finish, pose_for_joint, sanitize_name,
    value_to_f64, value_to_profile_pts, value_to_vec3,
};
use crate::scene::fea::{build_part_extras, compute_scene_analysis};

#[derive(Debug, Clone)]
pub(crate) struct ScenePart {
    pub(crate) name: String,
    pub(crate) part_type: String,
    pub(crate) mesh: TriMesh,
    pub(crate) material: PbrMaterial,
    pub(crate) material_name: String,
    pub(crate) base_pose: Transform3,
    pub(crate) topo_id: TopoId,
    pub(crate) source_file: String,
    pub(crate) source_line: Option<u32>,
    pub(crate) joint_index: Option<usize>,
}

#[derive(Debug, Clone)]
pub(crate) struct ExtractedScene {
    pub(crate) parts: Vec<ScenePart>,
    pub(crate) kinematics: EvaluatedKinematics,
}

impl ExtractedScene {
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
        let frames = sample_motion_poses(&self.kinematics, steps);
        let driver = self
            .kinematics
            .joints
            .iter()
            .find(|j| matches!(j.kind, JointKindLower::Revolute | JointKindLower::Continuous));
        let mut out = Vec::with_capacity(frames.len());
        for frame in &frames {
            let angle_rad = driver
                .and_then(|d| frame.joint_values.get(&d.name).copied())
                .unwrap_or(frame.t * TAU);
            let mut poses = Vec::with_capacity(self.parts.len());
            for part in &self.parts {
                let pose =
                    pose_for_joint(part.base_pose, part.joint_index, &self.kinematics, frame);
                poses.push((part.name.clone(), pose));
            }
            out.push(MotionStep {
                time_s: frame.t * MOTION_DURATION_S,
                label: frame.name.clone(),
                angle_rad,
                poses,
            });
        }
        out
    }
}

pub(crate) fn extract_scene_from_file(
    pkg: &str,
    file_name: &str,
    source: &str,
    file: &File,
) -> Result<ExtractedScene, PlaygroundError> {
    let fallback_mesh = default_fallback_mesh(pkg)?;
    let Some((scene, kin)) = extract_best_scene(file) else {
        return Ok(ExtractedScene {
            parts: Vec::new(),
            kinematics: EvaluatedKinematics::default(),
        });
    };
    let parts = build_scene_parts(pkg, file_name, source, &scene, &kin, &fallback_mesh)?;
    Ok(ExtractedScene {
        parts,
        kinematics: kin,
    })
}

pub(crate) fn build_glb_from_file(
    pkg: &str,
    file_name: &str,
    source: &str,
    file: &File,
) -> Result<Vec<u8>, PlaygroundError> {
    let extracted = extract_scene_from_file(pkg, file_name, source, file)?;
    if extracted.parts.is_empty() {
        let fallback_mesh = default_fallback_mesh(pkg)?;
        return encode_fallback_glb(pkg, file_name, file, &fallback_mesh);
    }
    let analyses = compute_scene_analysis(&extracted);
    let nodes: Vec<GlbNodePart<'_>> = extracted
        .parts
        .iter()
        .map(|p| {
            let t = p.base_pose.translation();
            GlbNodePart {
                name: p.name.clone(),
                mesh: &p.mesh,
                material: p.material.clone(),
                translation: [f64_to_f32(t.x), f64_to_f32(t.y), f64_to_f32(t.z)],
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
    let explode = make_explode_clip(&nodes);
    if !explode.tracks.is_empty() {
        clips.push(explode);
    }
    let rich_nodes: Vec<RichGlbNodePart<'_>> = nodes
        .into_iter()
        .zip(&extracted.parts)
        .zip(&analyses)
        .map(|((base, part), analysis)| {
            let vcount = part.mesh.vertex_count();
            let vertex_stress = analysis
                .fea
                .as_ref()
                .map(|f| f.vertex_stress.as_slice())
                .filter(|s| s.len() == vcount);
            let vertex_quality = (analysis.surface.per_vertex_quality.len() == vcount)
                .then_some(analysis.surface.per_vertex_quality.as_slice());
            let extras = build_part_extras(part, analysis);
            RichGlbNodePart {
                base,
                vertex_stress,
                vertex_quality,
                extras,
            }
        })
        .collect();
    Ok(encode_glb_rich_scene(&rich_nodes, &clips)?)
}

fn default_fallback_mesh(pkg: &str) -> Result<TriMesh, PlaygroundError> {
    let mut arena = BrepArena::new();
    let solid = arena.make_box(pkg, Vec3::new(0.1, 0.1, 0.05), Transform3::IDENTITY)?;
    Ok(tessellate_solid(&arena, solid, TessOptions::default())?)
}

fn extract_best_scene(file: &File) -> Option<(EvaluatedSolidScene, EvaluatedKinematics)> {
    let cfg = EvalConfig::default();
    let mut best: Option<(usize, EvaluatedSolidScene, EvaluatedKinematics)> = None;
    for item in &file.items {
        let ItemKind::Part(p) = &item.kind else {
            continue;
        };
        let scene = extract_solid_scene(file, &p.name, &[], &cfg).unwrap_or_default();
        let kin = extract_kinematics(file, &p.name, &[], &cfg).unwrap_or_default();
        let score = scene.bodies.len().saturating_add(kin.joints.len());
        let replace = match &best {
            None => true,
            Some((prev, _, _)) => score > *prev,
        };
        if replace {
            best = Some((score, scene, kin));
        }
    }
    best.map(|(_, s, k)| (s, k))
}

fn build_scene_parts(
    pkg: &str,
    file_name: &str,
    source: &str,
    scene: &EvaluatedSolidScene,
    kin: &EvaluatedKinematics,
    fallback_mesh: &TriMesh,
) -> Result<Vec<ScenePart>, PlaygroundError> {
    let mut out = Vec::new();
    for (idx, body) in scene.bodies.iter().enumerate() {
        if matches!(body.op_kind, SolidOpKind::Fillet | SolidOpKind::Chamfer)
            && body.params.contains_key("target")
        {
            continue;
        }
        let joint_index = match_joint_index(&body.name, &kin.joints);
        let at = body
            .params
            .get("at")
            .and_then(value_to_vec3)
            .or_else(|| joint_index.and_then(|ji| kin.joints.get(ji).and_then(|j| j.at)))
            .unwrap_or([0.0, 0.0, 0.0]);
        let mesh = mesh_from_body(body, idx)?;
        let finish = parse_surface_finish(body.finish.as_deref());
        let mat_name = body.material.as_deref().unwrap_or("alloy");
        let material = PbrMaterial::from_engineering_name(mat_name, finish);
        let topo_id = TopoId::derive(&body.name, body.op_kind.as_str(), "body")?;
        let line = Some(body.source_span.line_col(source).0);
        let base_pose = Transform3::from_translation(Vec3::new(at[0], at[1], at[2]))?;
        out.push(ScenePart {
            name: sanitize_name(&body.name, pkg, idx),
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
            let at = joint.at.unwrap_or([0.0, 0.0, 0.0]);
            let topo_id = TopoId::derive(&joint.name, "joint", &ji.to_string())?;
            let line = Some(joint.source_span.line_col(source).0);
            let base_pose = Transform3::from_translation(Vec3::new(at[0], at[1], at[2]))?;
            out.push(ScenePart {
                name: sanitize_name(&joint.name, pkg, ji),
                part_type: joint.kind.as_str().to_owned(),
                mesh: fallback_mesh.clone(),
                material: PbrMaterial::from_engineering_name(
                    "steel",
                    Some(SurfaceFinish::Machined),
                ),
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

fn encode_fallback_glb(
    pkg: &str,
    file_name: &str,
    file: &File,
    fallback_mesh: &TriMesh,
) -> Result<Vec<u8>, PlaygroundError> {
    let mut part_names: Vec<String> = file
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Part(p) => Some(p.name.clone()),
            _ => None,
        })
        .collect();
    if part_names.is_empty() {
        part_names.push(pkg.to_owned());
    }
    let mut owned: Vec<(String, TriMesh, [f32; 3], TopoId)> =
        Vec::with_capacity(part_names.len());
    for (idx, pname) in part_names.iter().enumerate() {
        let shift = f64::from(u32::try_from(idx).unwrap_or(0)) * 0.12;
        let topo_id = TopoId::derive(pname, "part", &idx.to_string())?;
        let mesh = if idx == 0 {
            fallback_mesh.clone()
        } else {
            let mut arena = BrepArena::new();
            let solid_id =
                arena.make_box(pname, Vec3::new(0.1, 0.1, 0.05), Transform3::IDENTITY)?;
            tessellate_solid(&arena, solid_id, TessOptions::default())?
        };
        owned.push((pname.clone(), mesh, [f64_to_f32(shift), 0.0, 0.0], topo_id));
    }
    let nodes: Vec<GlbNodePart<'_>> = owned
        .iter()
        .map(|(pname, mesh, translation, topo_id)| GlbNodePart {
            name: pname.clone(),
            mesh,
            material: PbrMaterial::from_engineering_name("steel", Some(SurfaceFinish::Machined)),
            translation: *translation,
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
            topo_id: *topo_id,
            source_file: Some(file_name.to_owned()),
            source_line: Some(1),
        })
        .collect();
    let mut clips = Vec::new();
    let explode = make_explode_clip(&nodes);
    if !explode.tracks.is_empty() {
        clips.push(explode);
    }
    let spin = build_spin_track(0, [0.0, 0.0, 1.0], f64_to_f32(TAU), 1.0, 16);
    clips.push(AnimClip {
        name: "motion".to_owned(),
        tracks: vec![spin],
    });
    Ok(encode_glb_scene(&nodes, &clips)?)
}

fn mesh_from_body(body: &EvaluatedBody, idx: usize) -> Result<TriMesh, PlaygroundError> {
    let op_id = format!("{}_{idx}", body.name);
    let pose = axis_orientation(body.params.get("axis").and_then(value_to_vec3));
    if let Some(pts) = body.params.get("profile").and_then(value_to_profile_pts)
        && pts.len() >= 3
    {
        let profile = Profile2::new(pts, true);
        let built = match body.op_kind {
            SolidOpKind::Extrude => {
                let h = body
                    .params
                    .get("height")
                    .and_then(value_to_f64)
                    .unwrap_or(0.05)
                    .max(1e-4);
                extrude_profile(&op_id, &profile, &[], h, 0.0, 8, Transform3::IDENTITY)
            }
            SolidOpKind::Revolve => {
                let ang = body
                    .params
                    .get("angle")
                    .and_then(value_to_f64)
                    .unwrap_or(TAU)
                    .clamp(1e-3, TAU);
                revolve_profile(&op_id, &profile, ang, 24, 8, pose)
            }
            _ => Err(arc_geom::GeomError::DegenerateProfile),
        };
        if let Ok(surf) = built {
            return Ok(solid_surface_to_trimesh(&surf));
        }
    }
    let mut arena = BrepArena::new();
    let solid = arena.make_box(&op_id, Vec3::new(0.06, 0.04, 0.03), Transform3::IDENTITY)?;
    Ok(tessellate_solid(&arena, solid, TessOptions::default())?)
}

fn solid_surface_to_trimesh(surf: &SolidTriSurface) -> TriMesh {
    let mut mesh = TriMesh::default();
    mesh.xs.reserve(surf.positions.len());
    mesh.ys.reserve(surf.positions.len());
    mesh.zs.reserve(surf.positions.len());
    for p in &surf.positions {
        mesh.xs.push(p.x);
        mesh.ys.push(p.y);
        mesh.zs.push(p.z);
    }
    mesh.indices = surf.triangles.clone();
    mesh.topo_tags = surf.face_topos.clone();
    mesh
}
