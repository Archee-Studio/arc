use core::f64::consts::TAU;

use arc_eval::{
    EvalConfig, EvaluatedBody, EvaluatedKinematics, EvaluatedSolidScene, SolidOpKind,
    extract_kinematics, extract_solid_scene,
};
use arc_geom::{
    BrepArena, Profile2, SolidTriSurface, TopoId, Transform3, Vec3, extrude_profile,
    revolve_profile,
};
use arc_mcad::{AnimClip, GlbNodePart, PbrMaterial, SurfaceFinish, build_spin_track, encode_glb_scene};
use arc_mesh::{TessOptions, TriMesh, tessellate_solid};
use arc_syntax::{File, ItemKind, parse};

use crate::error::ApiError;
use crate::glb_anim::{
    axis_orientation, build_motion_clip_from_joints, f64_to_f32, make_explode_clip,
    match_joint_index, parse_surface_finish, sanitize_name, value_to_f64, value_to_profile_pts,
    value_to_vec3,
};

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
        return encode_fallback_glb(design_name, file_name, &parsed.file, fallback_mesh);
    }
    let Some((scene, kin)) = extract_best_scene(&parsed.file) else {
        return encode_fallback_glb(design_name, file_name, &parsed.file, fallback_mesh);
    };
    if scene.bodies.is_empty() && kin.joints.is_empty() {
        return encode_fallback_glb(design_name, file_name, &parsed.file, fallback_mesh);
    }

    let built = build_parts(design_name, file_name, source, &scene, &kin, fallback_mesh)?;
    if built.is_empty() {
        return encode_fallback_glb(design_name, file_name, &parsed.file, fallback_mesh);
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
    let explode = make_explode_clip(&nodes);
    if !explode.tracks.is_empty() {
        clips.push(explode);
    }
    Ok(encode_glb_scene(&nodes, &clips)?)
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
            Some((prev_score, _, _)) => score > *prev_score,
        };
        if replace {
            best = Some((score, scene, kin));
        }
    }
    best.map(|(_, s, k)| (s, k))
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
        out.push(BuiltPart {
            name: sanitize_name(&body.name, design_name, idx),
            mesh,
            material,
            translation: [f64_to_f32(at[0]), f64_to_f32(at[1]), f64_to_f32(at[2])],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            topo_id,
            source_file: file_name.to_owned(),
            source_line: line,
            joint_index,
        });
    }
    if out.is_empty() {
        for (ji, joint) in kin.joints.iter().enumerate() {
            let at = joint.at.unwrap_or([0.0, 0.0, 0.0]);
            let topo_id = TopoId::derive(&joint.name, "joint", &ji.to_string())?;
            let line = Some(joint.source_span.line_col(source).0);
            out.push(BuiltPart {
                name: sanitize_name(&joint.name, design_name, ji),
                mesh: fallback_mesh.clone(),
                material: PbrMaterial::from_engineering_name("steel", Some(SurfaceFinish::Machined)),
                translation: [f64_to_f32(at[0]), f64_to_f32(at[1]), f64_to_f32(at[2])],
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

fn encode_fallback_glb(
    design_name: &str,
    file_name: &str,
    file: &File,
    fallback_mesh: &TriMesh,
) -> Result<Vec<u8>, ApiError> {
    let mut part_names: Vec<(String, u32)> = file
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Part(p) => Some((p.name.clone(), 1_u32)),
            _ => None,
        })
        .collect();
    if part_names.is_empty() {
        part_names.push((design_name.to_owned(), 1_u32));
    }
    let mut owned: Vec<(String, TriMesh, [f32; 3], TopoId, u32)> =
        Vec::with_capacity(part_names.len());
    for (idx, (pname, line)) in part_names.iter().enumerate() {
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
        owned.push((
            pname.clone(),
            mesh,
            [f64_to_f32(shift), 0.0, 0.0],
            topo_id,
            *line,
        ));
    }
    let built: Vec<GlbNodePart<'_>> = owned
        .iter()
        .map(|(pname, mesh, translation, topo_id, line)| GlbNodePart {
            name: pname.clone(),
            mesh,
            material: PbrMaterial::from_engineering_name("steel", Some(SurfaceFinish::Machined)),
            translation: *translation,
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
            topo_id: *topo_id,
            source_file: Some(file_name.to_owned()),
            source_line: Some(*line),
        })
        .collect();
    let mut clips = Vec::new();
    let explode = make_explode_clip(&built);
    if !explode.tracks.is_empty() {
        clips.push(explode);
    }
    let spin = build_spin_track(0, [0.0, 0.0, 1.0], f64_to_f32(TAU), 1.0, 16);
    clips.push(AnimClip {
        name: "motion".to_owned(),
        tracks: vec![spin],
    });
    Ok(encode_glb_scene(&built, &clips)?)
}

fn mesh_from_body(body: &EvaluatedBody, idx: usize) -> Result<TriMesh, ApiError> {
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
