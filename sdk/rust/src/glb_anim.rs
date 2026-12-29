use arc_compiler::eval::{EvaluatedBody, EvaluatedKinematics, SolidOpKind};
use arc_cad::mcad::{
    AnimClip, GltfError, build_motion_clip, encode_fallback_glb_parts, mesh_from_profile_op,
};
use arc_kernel::mesh::TriMesh;
use arc_compiler::syntax::{File, ItemKind};

pub(crate) fn build_motion_clip_from_joints(
    node_joints: &[Option<usize>],
    node_translations: &[[f32; 3]],
    kin: &EvaluatedKinematics,
) -> Option<AnimClip> {
    let raw = kin.sample_joint_tracks(
        node_joints,
        node_translations,
        EvaluatedKinematics::MOTION_STEPS,
    );
    build_motion_clip(raw)
}

pub(crate) fn encode_fallback_glb(
    design_name: &str,
    file_name: &str,
    file: &File,
    fallback_mesh: &TriMesh,
) -> Result<Vec<u8>, GltfError> {
    let part_names: Vec<String> = file
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Part(p) => Some(p.name.clone()),
            _ => None,
        })
        .collect();
    encode_fallback_glb_parts(&part_names, design_name, file_name, fallback_mesh)
}

pub(crate) fn mesh_for_body(body: &EvaluatedBody, idx: usize) -> Result<TriMesh, GltfError> {
    let profile_pts = body
        .params
        .get("profile")
        .and_then(EvaluatedKinematics::value_to_profile_pts);
    let axis = body
        .params
        .get("axis")
        .and_then(EvaluatedKinematics::value_to_vec3);
    let height = body
        .params
        .get("height")
        .and_then(EvaluatedKinematics::value_to_f64);
    let angle = body
        .params
        .get("angle")
        .and_then(EvaluatedKinematics::value_to_f64);
    let op_id = format!("{}_{idx}", body.name);
    mesh_from_profile_op(
        &op_id,
        matches!(body.op_kind, SolidOpKind::Extrude),
        matches!(body.op_kind, SolidOpKind::Revolve),
        profile_pts,
        axis,
        height,
        angle,
    )
}
