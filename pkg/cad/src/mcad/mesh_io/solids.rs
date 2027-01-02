use arc_kernel::geom::TopoId;
use arc_kernel::mesh::{brep, skin_of, Skin, TriMesh};
use arc_kernel::solid::Body;

use crate::mcad::error::{GltfError, McadError, StepError};
use crate::mcad::glb::{
    encode_glb_rich_scene, encode_glb_scene, GlbExtraVal, GlbNodePart, RichGlbNodePart,
};
use crate::mcad::material::PbrMaterial;
use crate::mcad::mesh_io::stl::encode_stl_binary;
use crate::mcad::step::brep::step;

const METRES: f64 = 1e-3;

const UNSTATED: &str = "not stated";

pub type NamedSkin = (String, Skin);
pub type Stated<'a> = &'a dyn Fn(&str) -> Option<String>;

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
    Ok(TriMesh::of_skin(name, skin, scale)?)
}

fn par_map<T, U, F>(items: &[T], f: F) -> Vec<U>
where
    T: Sync,
    U: Send,
    F: Fn(&T) -> U + Sync,
{
    if items.len() < 4 {
        return items.iter().map(f).collect();
    }
    let workers = std::thread::available_parallelism()
        .map(std::num::NonZeroUsize::get)
        .unwrap_or(1)
        .min(items.len());
    if workers <= 1 {
        return items.iter().map(f).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let slots: Vec<std::sync::Mutex<Option<U>>> =
        (0..items.len()).map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let idx = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(item) = items.get(idx) else { break };
                    let value = f(item);
                    if let Some(cell) = slots.get(idx)
                        && let Ok(mut guard) = cell.lock()
                    {
                        *guard = Some(value);
                    }
                }
            });
        }
    });
    slots
        .into_iter()
        .filter_map(|cell| cell.into_inner().ok().flatten())
        .collect()
}

pub(crate) fn joined(parts: &[NamedSkin]) -> Result<TriMesh, GltfError> {
    let mut total_v = 0_usize;
    let mut total_f = 0_usize;
    for (_, skin) in parts {
        total_v = total_v.saturating_add(skin.points.len());
        total_f = total_f.saturating_add(skin.faces.len());
    }
    let mut out = TriMesh {
        xs: Vec::with_capacity(total_v),
        ys: Vec::with_capacity(total_v),
        zs: Vec::with_capacity(total_v),
        indices: Vec::with_capacity(total_f),
        topo_tags: Vec::with_capacity(total_f),
    };
    for (path, skin) in parts {
        let part = skin_to_trimesh(path, skin, 1.0)?;
        let Ok(base) = u32::try_from(out.vertex_count()) else {
            return Err(GltfError::IntegerOverflow { field: "joined.vertex_index" });
        };
        out.xs.extend(part.xs);
        out.ys.extend(part.ys);
        out.zs.extend(part.zs);
        for corners in part.indices {
            let mut moved = [0_u32; 3];
            for (slot, index) in moved.iter_mut().zip(corners) {
                *slot = base
                    .checked_add(index)
                    .ok_or(GltfError::IntegerOverflow { field: "joined.vertex_index" })?;
            }
            out.indices.push(moved);
        }
        out.topo_tags.extend(part.topo_tags);
    }
    Ok(out)
}

pub fn skins(bodies: &[Body]) -> Result<Vec<NamedSkin>, McadError> {
    par_map(bodies, |body| {
        let skin = skin_of(body).map_err(|why| McadError::Body {
            part: body.path.clone(),
            why: format!("{why:?}"),
        })?;
        Ok((body.path.clone(), skin))
    })
    .into_iter()
    .collect()
}

pub fn emit_step_solids(name: &str, parts: &[NamedSkin]) -> Result<Vec<u8>, StepError> {
    let shells = par_map(parts, |(path, skin)| (path.clone(), brep(skin)));
    step(name, &shells)
}

pub fn encode_stl_solids(name: &str, parts: &[NamedSkin]) -> Result<Vec<u8>, GltfError> {
    encode_stl_binary(name, &joined(parts)?)
}

pub fn encode_glb_solids(
    parts: &[NamedSkin],
    material: Stated<'_>,
) -> Result<Vec<u8>, GltfError> {
    let meshes: Vec<(TriMesh, TopoId)> = par_map(parts, |(path, skin)| {
        let mesh = skin_to_trimesh(path, skin, METRES)?;
        let topo = TopoId::derive(path, "part", "").map_err(arc_kernel::mesh::MeshError::from)?;
        Ok((mesh, topo))
    })
    .into_iter()
    .collect::<Result<_, GltfError>>()?;
    let nodes: Vec<GlbNodePart<'_>> = parts
        .iter()
        .zip(&meshes)
        .map(|((path, _), (mesh, topo))| GlbNodePart {
            name: path.clone(),
            mesh,
            material: PbrMaterial::from_engineering_name(
                material(path).as_deref().unwrap_or(UNSTATED),
                None,
            ),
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
