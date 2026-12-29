use arc_kernel::geom::{TopoId, Vec3};
use arc_kernel::mesh::{brep, Skin, TriMesh};

use crate::mcad::error::{GltfError, StepError};
use crate::mcad::glb::{
    encode_glb_rich_scene, encode_glb_scene, GlbExtraVal, GlbNodePart, RichGlbNodePart,
};
use crate::mcad::material::PbrMaterial;
use crate::mcad::mesh_io::stl::encode_stl_binary;
use crate::mcad::step::brep::step;

const METRES: f64 = 1e-3;

pub type NamedSkin = (String, Skin);

#[derive(Debug, Clone)]
pub struct RichSolidPart<'a> {
    pub path: String,
    pub mesh: &'a TriMesh,
    pub material: PbrMaterial,
    pub vertex_stress: Option<&'a [f32]>,
    pub vertex_quality: Option<&'a [f32]>,
    pub extras: Vec<(String, GlbExtraVal)>,
}

pub fn skin_to_trimesh(name: &str, skin: &Skin, scale: f64) -> Result<TriMesh, GltfError> {
    if !scale.is_finite() {
        return Err(GltfError::NonFiniteCoordinate { value: scale });
    }
    let topo = TopoId::derive(name, "solid", "").map_err(arc_kernel::mesh::MeshError::from)?;
    let mut out = TriMesh::default();
    let vertex_count = skin.points.len();
    out.xs.reserve(vertex_count);
    out.ys.reserve(vertex_count);
    out.zs.reserve(vertex_count);
    for point in &skin.points {
        let p = *point * scale;
        let _idx = out.push_vertex(Vec3::new(p.x, p.y, p.z))?;
    }
    out.indices.reserve(skin.faces.len());
    out.topo_tags.reserve(skin.faces.len());
    for face in &skin.faces {
        let mut corners = [0_u32; 3];
        for (slot, &index) in corners.iter_mut().zip(face) {
            let idx_u32 = u32::try_from(index)
                .ok()
                .ok_or(GltfError::IntegerOverflow { field: "skin.vertex_index" })?;
            if index >= vertex_count {
                return Err(GltfError::IndexOutOfBounds {
                    index: idx_u32,
                    vertex_count,
                });
            }
            *slot = idx_u32;
        }
        out.push_triangle(corners, topo)?;
    }
    Ok(out)
}

fn put(out: &mut TriMesh, name: &str, skin: &Skin, scale: f64) -> Result<(), GltfError> {
    let topo = TopoId::derive(name, "solid", "").map_err(arc_kernel::mesh::MeshError::from)?;
    for face in &skin.faces {
        let mut corners = [0_u32; 3];
        for (slot, index) in corners.iter_mut().zip(face) {
            let Some(point) = skin.points.get(*index) else {
                let Ok(idx_u32) = u32::try_from(*index) else {
                    return Err(GltfError::IntegerOverflow { field: "skin.vertex_index" });
                };
                return Err(GltfError::IndexOutOfBounds {
                    index: idx_u32,
                    vertex_count: skin.points.len(),
                });
            };
            let p = *point * scale;
            *slot = out.push_vertex(Vec3::new(p.x, p.y, p.z))?;
        }
        out.push_triangle(corners, topo)?;
    }
    Ok(())
}

pub fn emit_step_solids(name: &str, parts: &[NamedSkin]) -> Result<Vec<u8>, StepError> {
    let shells: Vec<_> = parts.iter().map(|(path, skin)| (path.clone(), brep(skin))).collect();
    step(name, &shells)
}

pub fn encode_stl_solids(name: &str, parts: &[NamedSkin]) -> Result<Vec<u8>, GltfError> {
    let mut mesh = TriMesh::default();
    for (path, skin) in parts {
        put(&mut mesh, path, skin, 1.0)?;
    }
    encode_stl_binary(name, &mesh)
}

pub fn encode_glb_solids(parts: &[NamedSkin]) -> Result<Vec<u8>, GltfError> {
    let meshes: Vec<(TriMesh, TopoId)> = parts
        .iter()
        .map(|(path, skin)| {
            let mesh = skin_to_trimesh(path, skin, METRES)?;
            let topo = TopoId::derive(path, "part", "").map_err(arc_kernel::mesh::MeshError::from)?;
            Ok((mesh, topo))
        })
        .collect::<Result<_, GltfError>>()?;
    let nodes: Vec<GlbNodePart<'_>> = parts
        .iter()
        .zip(&meshes)
        .map(|((path, _), (mesh, topo))| GlbNodePart {
            name: path.clone(),
            mesh,
            material: PbrMaterial::from_engineering_name("steel", None),
            translation: [0.0; 3],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            topo_id: *topo,
            source_file: None,
            source_line: None,
        })
        .collect();
    encode_glb_scene(&nodes, &[])
}

pub fn encode_glb_rich_solids(parts: &[RichSolidPart<'_>]) -> Result<Vec<u8>, GltfError> {
    let mut nodes = Vec::with_capacity(parts.len());
    for part in parts {
        let topo = TopoId::derive(&part.path, "part", "").map_err(arc_kernel::mesh::MeshError::from)?;
        nodes.push(RichGlbNodePart {
            base: GlbNodePart {
                name: part.path.clone(),
                mesh: part.mesh,
                material: part.material.clone(),
                translation: [0.0; 3],
                rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0; 3],
                topo_id: topo,
                source_file: None,
                source_line: None,
            },
            vertex_stress: part.vertex_stress,
            vertex_quality: part.vertex_quality,
            extras: part.extras.clone(),
        });
    }
    encode_glb_rich_scene(&nodes, &[])
}
