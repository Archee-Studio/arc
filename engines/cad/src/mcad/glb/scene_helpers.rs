use core::f64::consts::{PI, TAU};

use arc_kernel::geom::{
    BrepArena, Profile2, ProfilePt, SolidId, SolidTriSurface, TopoId, Transform3, Vec3,
    extrude_profile, revolve_profile,
};
use arc_kernel::mesh::{TessOptions, TriMesh, tessellate_solid};

use crate::mcad::error::GltfError;
use crate::mcad::glb::anim::{
    AnimClip, build_radial_explode_clip, build_spin_track, f64_to_f32_clamped,
};
use crate::mcad::glb::scene::{GlbNodePart, encode_glb_scene};
use crate::mcad::material::{PbrMaterial, SurfaceFinish};

pub fn dummy_box_solid_with_extent(
    name: &str,
    extent_m: f64,
) -> Result<(BrepArena, SolidId, TriMesh), GltfError> {
    let mut arena = BrepArena::new();
    let solid_id = arena.make_box(
        name,
        Vec3::new(extent_m, extent_m, extent_m * 0.5),
        Transform3::IDENTITY,
    )?;
    let mesh = tessellate_solid(&arena, solid_id, TessOptions::default())?;
    Ok((arena, solid_id, mesh))
}

pub fn dummy_box_solid(name: &str) -> Result<(BrepArena, SolidId, TriMesh), GltfError> {
    dummy_box_solid_with_extent(name, 0.1)
}

pub fn dummy_box_mesh(name: &str) -> Result<TriMesh, GltfError> {
    let (_, _, mesh) = dummy_box_solid(name)?;
    Ok(mesh)
}

#[must_use]
pub fn sanitize_part_name(raw: &str, fallback: &str, idx: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        format!("{fallback}_{idx}")
    } else {
        trimmed.to_owned()
    }
}

#[must_use]
pub fn axis_orientation(axis: Option<[f64; 3]>) -> Transform3 {
    let Some([rx, ry, rz]) = axis else {
        return Transform3::IDENTITY;
    };
    let len = (rx * rx + ry * ry + rz * rz).sqrt();
    let [nx, ny, nz] = if len > 1e-12 && len.is_finite() {
        [rx / len, ry / len, rz / len]
    } else {
        [0.0, 0.0, 1.0]
    };
    let target = Vec3::new(nx, ny, nz);
    let dot = Vec3::UNIT_Z.dot(target).clamp(-1.0, 1.0);
    if dot > 0.9999 {
        return Transform3::IDENTITY;
    }
    if dot < -0.9999 {
        return Transform3::from_axis_angle(Vec3::UNIT_X, PI, Vec3::ZERO)
            .unwrap_or(Transform3::IDENTITY);
    }
    if let Ok(u) = Vec3::UNIT_Z.cross(target).try_normalize() {
        return Transform3::from_axis_angle(u, dot.acos(), Vec3::ZERO)
            .unwrap_or(Transform3::IDENTITY);
    }
    Transform3::IDENTITY
}

#[must_use]
pub fn solid_surface_to_trimesh(surf: &SolidTriSurface) -> TriMesh {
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

pub fn mesh_from_profile_op(
    op_id: &str,
    is_extrude: bool,
    is_revolve: bool,
    profile_pts: Option<Vec<ProfilePt>>,
    axis: Option<[f64; 3]>,
    height: Option<f64>,
    angle: Option<f64>,
) -> Result<TriMesh, GltfError> {
    let pose = axis_orientation(axis);
    if let Some(pts) = profile_pts
        && pts.len() >= 3
    {
        let profile = Profile2::new(pts, true);
        let built = if is_extrude {
            let h = height.unwrap_or(0.05).max(1e-4);
            extrude_profile(op_id, &profile, &[], h, 0.0, 8, Transform3::IDENTITY)
        } else if is_revolve {
            let ang = angle.unwrap_or(TAU).clamp(1e-3, TAU);
            revolve_profile(op_id, &profile, ang, 24, 8, pose)
        } else {
            Err(arc_kernel::geom::GeomError::DegenerateProfile)
        };
        if let Ok(surf) = built {
            return Ok(solid_surface_to_trimesh(&surf));
        }
    }
    let mut arena = BrepArena::new();
    let solid = arena.make_box(op_id, Vec3::new(0.06, 0.04, 0.03), Transform3::IDENTITY)?;
    Ok(tessellate_solid(&arena, solid, TessOptions::default())?)
}

pub fn encode_fallback_glb_parts(
    part_names: &[String],
    fallback_name: &str,
    file_name: &str,
    fallback_mesh: &TriMesh,
) -> Result<Vec<u8>, GltfError> {
    let default_name = [fallback_name.to_owned()];
    let names = if part_names.is_empty() {
        default_name.as_slice()
    } else {
        part_names
    };
    let mut owned: Vec<(String, TriMesh, [f32; 3], TopoId)> = Vec::with_capacity(names.len());
    for (idx, pname) in names.iter().enumerate() {
        let shift = f64::from(u32::try_from(idx).unwrap_or(0)) * 0.12;
        let topo_id = TopoId::derive(pname, "part", &idx.to_string())?;
        let mesh = if idx == 0 {
            fallback_mesh.clone()
        } else {
            dummy_box_mesh(pname)?
        };
        owned.push((
            pname.clone(),
            mesh,
            [f64_to_f32_clamped(shift), 0.0, 0.0],
            topo_id,
        ));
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
    let explode = build_radial_explode_clip(&nodes);
    if !explode.tracks.is_empty() {
        clips.push(explode);
    }
    let spin = build_spin_track(0, [0.0, 0.0, 1.0], f64_to_f32_clamped(TAU), 1.0, 16);
    clips.push(AnimClip {
        name: "motion".to_owned(),
        tracks: vec![spin],
    });
    encode_glb_scene(&nodes, &clips)
}
