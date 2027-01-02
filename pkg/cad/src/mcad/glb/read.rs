use std::collections::{BTreeMap, BTreeSet};

use arc_kernel::geom::{Aabb3, TopoId, Vec3};
use arc_kernel::mesh::TriMesh;
use arc_sys::io::json::{parse_json, JsonVal};

use crate::mcad::error::GltfError;
use crate::mcad::glb::container::parse_glb_container;
use crate::mcad::glb::decode::{
    get_json_usize, json_usize, load_buffers, read_accessor_f64, read_accessor_u32,
};
use crate::mcad::glb::scene::{encode_glb_scene, GlbNodePart};
use crate::mcad::glb::xform::{
    assemble_triangles, compose_trs, det3, mul_mat3, mul_mat4, mul_mat4_point, normal_matrix,
    normalize_f32_vec3, yup_to_zup, IDENTITY_MAT4,
};
use crate::mcad::material::{PbrMaterial, SurfaceFinish};
use crate::mcad::num::{f64_to_f32_finite, normalize_f32};

const MAX_NODE_DEPTH: usize = 256;

#[derive(Debug, Clone)]
pub struct GltfMaterial {
    pub name: String,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive: [f32; 3],
    pub double_sided: bool,
    pub alpha_mode: String,
    pub alpha_cutoff: f32,
    pub has_texture: bool,
}

#[derive(Debug, Clone)]
pub struct GltfNode {
    pub name: String,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub mesh_index: Option<usize>,
    pub local_matrix: [f64; 16],
    pub world_matrix: [f64; 16],
}

#[derive(Debug, Clone)]
pub struct GltfPrimitive {
    pub name: String,
    pub node_name: String,
    pub mesh_name: String,
    pub node_index: usize,
    pub mesh_index: usize,
    pub primitive_index: usize,
    pub mode: u32,
    pub mesh: TriMesh,
    pub normals: Option<Vec<[f32; 3]>>,
    pub texcoords: Option<Vec<[f32; 2]>>,
    pub material_index: Option<usize>,
    pub world_matrix: [f64; 16],
    pub position_accessor: usize,
    pub source_vertex_count: usize,
}

#[derive(Debug, Clone)]
pub struct GltfDocument {
    pub version: String,
    pub generator: Option<String>,
    pub nodes: Vec<GltfNode>,
    pub mesh_count: usize,
    pub primitives: Vec<GltfPrimitive>,
    pub materials: Vec<GltfMaterial>,
    pub textures_count: usize,
    pub animations_count: usize,
    pub skins_count: usize,
    pub cameras_count: usize,
    pub extensions_used: Vec<String>,
    pub extensions_required: Vec<String>,
    pub bounds: Option<Aabb3>,
    pub total_triangles: usize,
    pub total_vertices: usize,
    pub total_volume: f64,
}

struct CachedPrim {
    mode: u32,
    pos_acc: usize,
    positions: Vec<[f64; 3]>,
    normals: Option<Vec<[f64; 3]>>,
    texcoords: Option<Vec<[f32; 2]>>,
    triangles: Vec<[u32; 3]>,
    material_index: Option<usize>,
    mesh_name: String,
}

pub fn read_gltf(bytes: &[u8]) -> Result<GltfDocument, GltfError> {
    read_gltf_with_resolver(bytes, &|uri| {
        Err(format!("external buffer `{uri}` requires a resolver"))
    })
}

pub fn read_gltf_with_resolver(
    bytes: &[u8],
    resolve: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<GltfDocument, GltfError> {
    let (doc, bin_chunk) = if bytes.starts_with(b"glTF") {
        parse_glb_container(bytes)?
    } else {
        let text = std::str::from_utf8(bytes)
            .map_err(|err| GltfError::Format(format!("gltf is not valid UTF-8: {err}")))?;
        let parsed = parse_json(text.trim())
            .map_err(|err| GltfError::Format(format!("invalid gltf json: {err}")))?;
        (parsed, None)
    };
    let asset = doc.get("asset");
    let version = asset
        .and_then(|a| a.get_str("version"))
        .unwrap_or("2.0")
        .to_owned();
    if !version.starts_with('2') {
        return Err(GltfError::Format(format!(
            "unsupported gltf version `{version}`, expected 2.x"
        )));
    }
    let generator = asset.and_then(|a| a.get_str("generator")).map(str::to_owned);
    let buffers = load_buffers(&doc, bin_chunk, resolve)?;
    let materials = parse_materials(&doc);
    let textures_count = doc.get_array("textures").map_or(0, <[JsonVal]>::len);
    let animations_count = doc.get_array("animations").map_or(0, <[JsonVal]>::len);
    let skins_count = doc.get_array("skins").map_or(0, <[JsonVal]>::len);
    let cameras_count = doc.get_array("cameras").map_or(0, <[JsonVal]>::len);
    let extensions_used = parse_string_list(&doc, "extensionsUsed");
    let extensions_required = parse_string_list(&doc, "extensionsRequired");
    let mesh_count = doc.get_array("meshes").map_or(0, <[JsonVal]>::len);
    let mut nodes = parse_nodes(&doc)?;
    let roots = collect_scene_roots(&doc, &nodes);
    let mut visited = vec![false; nodes.len()];
    let mut instances = Vec::new();
    for root in roots {
        traverse_node(root, None, IDENTITY_MAT4, 0, &mut nodes, &mut visited, &mut instances)?;
    }

    let mut prim_cache: BTreeMap<usize, Vec<CachedPrim>> = BTreeMap::new();
    let mut primitives = Vec::new();
    let mut seen_pos_accs = BTreeSet::new();
    let (mut total_triangles, mut total_vertices, mut total_volume) = (0_usize, 0_usize, 0.0_f64);
    let (mut bmin, mut bmax): (Option<Vec3>, Option<Vec3>) = (None, None);

    for (node_idx, mesh_idx, world) in instances {
        let cached = match prim_cache.entry(mesh_idx) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => {
                e.insert(decode_mesh_primitives(&doc, &buffers, mesh_idx)?)
            }
        };
        let node_name = nodes
            .get(node_idx)
            .map_or_else(|| format!("node_{node_idx}"), |n| n.name.clone());
        let det = det3(&world);
        let flip = det < 0.0;
        let nrm_mat = normal_matrix(&world, det);
        for (prim_idx, cp) in cached.iter().enumerate() {
            let topo = TopoId::derive("arc.gltf", "prim", &format!("{mesh_idx}.{prim_idx}"))?;
            let mut mesh = TriMesh::default();
            mesh.xs.reserve(cp.positions.len());
            mesh.ys.reserve(cp.positions.len());
            mesh.zs.reserve(cp.positions.len());
            for p in &cp.positions {
                let zup = yup_to_zup(mul_mat4_point(&world, *p));
                let _ = mesh.push_vertex(zup)?;
                bmin = Some(bmin.map_or(zup, |cur| cur.min_components(zup)));
                bmax = Some(bmax.map_or(zup, |cur| cur.max_components(zup)));
            }
            mesh.indices.reserve(cp.triangles.len());
            mesh.topo_tags.reserve(cp.triangles.len());
            for &[a, b, c] in &cp.triangles {
                mesh.push_triangle(if flip { [a, c, b] } else { [a, b, c] }, topo)?;
            }
            let normals = cp.normals.as_ref().map(|ns| {
                ns.iter()
                    .map(|&n| normalize_f32_vec3(yup_to_zup(mul_mat3(&nrm_mat, n))))
                    .collect()
            });
            if seen_pos_accs.insert(cp.pos_acc) {
                total_vertices = total_vertices.saturating_add(cp.positions.len());
            }
            total_triangles = total_triangles.saturating_add(mesh.triangle_count());
            if mesh.triangle_count() > 0 {
                total_volume += mesh.signed_volume()?;
            }
            let prim_name = if cached.len() == 1 {
                node_name.clone()
            } else {
                format!("{node_name}_{prim_idx}")
            };
            primitives.push(GltfPrimitive {
                name: prim_name,
                node_name: node_name.clone(),
                mesh_name: cp.mesh_name.clone(),
                node_index: node_idx,
                mesh_index: mesh_idx,
                primitive_index: prim_idx,
                mode: cp.mode,
                mesh,
                normals,
                texcoords: cp.texcoords.clone(),
                material_index: cp.material_index,
                world_matrix: world,
                position_accessor: cp.pos_acc,
                source_vertex_count: cp.positions.len(),
            });
        }
    }

    let bounds = match (bmin, bmax) {
        (Some(mn), Some(mx)) => Some(Aabb3::try_new(mn, mx)?),
        _ => None,
    };
    Ok(GltfDocument {
        version,
        generator,
        nodes,
        mesh_count,
        primitives,
        materials,
        textures_count,
        animations_count,
        skins_count,
        cameras_count,
        extensions_used,
        extensions_required,
        bounds,
        total_triangles,
        total_vertices,
        total_volume,
    })
}

pub fn encode_gltf_as_glb(doc: &GltfDocument) -> Result<Vec<u8>, GltfError> {
    let mut parts = Vec::with_capacity(doc.primitives.len());
    for (idx, prim) in doc.primitives.iter().enumerate() {
        if prim.mesh.triangle_count() == 0 {
            continue;
        }
        let topo = TopoId::derive("arc.gltf.rt", "prim", &format!("{idx}"))?;
        let mat = prim
            .material_index
            .and_then(|mi| doc.materials.get(mi))
            .map_or_else(
                || PbrMaterial {
                    name: "default".to_owned(),
                    base_color: [0.8, 0.8, 0.8, 1.0],
                    metallic: 0.0,
                    roughness: 1.0,
                    emissive: [0.0, 0.0, 0.0],
                    double_sided: false,
                    finish: SurfaceFinish::Matte,
                },
                gltf_to_pbr,
            );
        parts.push(GlbNodePart {
            name: sanitize_name(&prim.name, "node", idx),
            mesh: &prim.mesh,
            material: mat,
            translation: [0.0; 3],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            topo_id: topo,
            source_file: None,
            source_line: None,
        });
    }
    encode_glb_scene(&parts, &[])
}

fn gltf_to_pbr(m: &GltfMaterial) -> PbrMaterial {
    let clamp = |v: f32| if v.is_finite() { normalize_f32(v.clamp(0.0, 1.0)) } else { 0.0 };
    PbrMaterial {
        name: sanitize_name(&m.name, "mat", 0),
        base_color: [
            clamp(m.base_color[0]),
            clamp(m.base_color[1]),
            clamp(m.base_color[2]),
            if m.alpha_mode == "BLEND" { clamp(m.base_color[3]) } else { 1.0 },
        ],
        metallic: clamp(m.metallic),
        roughness: clamp(m.roughness),
        emissive: [clamp(m.emissive[0]), clamp(m.emissive[1]), clamp(m.emissive[2])],
        double_sided: m.double_sided,
        finish: if m.metallic >= 0.5 { SurfaceFinish::Machined } else { SurfaceFinish::Matte },
    }
}

fn sanitize_name(raw: &str, prefix: &str, idx: usize) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if c == '.' { '_' } else { c })
        .collect();
    if cleaned.is_empty() { format!("{prefix}_{idx}") } else { cleaned }
}

fn parse_string_list(doc: &JsonVal, key: &str) -> Vec<String> {
    doc.get_array(key)
        .map(|arr| arr.iter().filter_map(JsonVal::as_str).map(str::to_owned).collect())
        .unwrap_or_default()
}

fn parse_materials(doc: &JsonVal) -> Vec<GltfMaterial> {
    let Some(arr) = doc.get_array("materials") else {
        return Vec::new();
    };
    arr.iter()
        .enumerate()
        .map(|(idx, m)| {
            let pbr = m.get("pbrMetallicRoughness");
            let base_color = pbr
                .and_then(|p| p.get_array("baseColorFactor"))
                .and_then(read_f32_4)
                .unwrap_or([1.0, 1.0, 1.0, 1.0]);
            let metallic = pbr
                .and_then(|p| p.get_f64("metallicFactor"))
                .and_then(|v| f64_to_f32_finite(v).ok())
                .unwrap_or(1.0);
            let roughness = pbr
                .and_then(|p| p.get_f64("roughnessFactor"))
                .and_then(|v| f64_to_f32_finite(v).ok())
                .unwrap_or(1.0);
            let emissive = m
                .get_array("emissiveFactor")
                .and_then(read_f32_3)
                .unwrap_or([0.0, 0.0, 0.0]);
            let has_texture = pbr.is_some_and(|p| {
                p.get("baseColorTexture").is_some() || p.get("metallicRoughnessTexture").is_some()
            }) || m.get("normalTexture").is_some()
                || m.get("occlusionTexture").is_some()
                || m.get("emissiveTexture").is_some();
            GltfMaterial {
                name: m
                    .get_str("name")
                    .filter(|s| !s.is_empty())
                    .map_or_else(|| format!("material_{idx}"), str::to_owned),
                base_color,
                metallic,
                roughness,
                emissive,
                double_sided: m.get_bool("doubleSided").unwrap_or(false),
                alpha_mode: m.get_str("alphaMode").unwrap_or("OPAQUE").to_owned(),
                alpha_cutoff: m
                    .get_f64("alphaCutoff")
                    .and_then(|v| f64_to_f32_finite(v).ok())
                    .unwrap_or(0.5),
                has_texture,
            }
        })
        .collect()
}

fn parse_nodes(doc: &JsonVal) -> Result<Vec<GltfNode>, GltfError> {
    let Some(arr) = doc.get_array("nodes") else {
        return Ok(Vec::new());
    };
    let mut nodes = Vec::with_capacity(arr.len());
    for (idx, n) in arr.iter().enumerate() {
        let local = if let Some(mat) = n.get_array("matrix") {
            read_mat4(mat)?
        } else {
            let t = n.get_array("translation").and_then(read_f64_3).unwrap_or([0.0; 3]);
            let r = n.get_array("rotation").and_then(read_f64_4).unwrap_or([0.0, 0.0, 0.0, 1.0]);
            let s = n.get_array("scale").and_then(read_f64_3).unwrap_or([1.0; 3]);
            compose_trs(t, r, s)
        };
        let children = n
            .get_array("children")
            .map(|c| c.iter().filter_map(json_usize).collect())
            .unwrap_or_default();
        nodes.push(GltfNode {
            name: n
                .get_str("name")
                .filter(|s| !s.is_empty())
                .map_or_else(|| format!("node_{idx}"), str::to_owned),
            parent: None,
            children,
            mesh_index: get_json_usize(n, "mesh"),
            local_matrix: local,
            world_matrix: local,
        });
    }
    Ok(nodes)
}

fn collect_scene_roots(doc: &JsonVal, nodes: &[GltfNode]) -> Vec<usize> {
    if let Some(scenes) = doc.get_array("scenes")
        && !scenes.is_empty()
    {
        let idx = get_json_usize(doc, "scene").unwrap_or(0);
        if let Some(scene) = scenes.get(idx)
            && let Some(root_arr) = scene.get_array("nodes")
        {
            return root_arr.iter().filter_map(json_usize).collect();
        }
    }
    let mut is_child = vec![false; nodes.len()];
    for node in nodes {
        for &c in &node.children {
            if let Some(slot) = is_child.get_mut(c) {
                *slot = true;
            }
        }
    }
    is_child.iter().enumerate().filter_map(|(i, &f)| (!f).then_some(i)).collect()
}

fn traverse_node(
    node_idx: usize,
    parent: Option<usize>,
    parent_world: [f64; 16],
    depth: usize,
    nodes: &mut [GltfNode],
    visited: &mut [bool],
    instances: &mut Vec<(usize, usize, [f64; 16])>,
) -> Result<(), GltfError> {
    if depth > MAX_NODE_DEPTH {
        return Err(GltfError::Format("gltf node hierarchy depth exceeded".to_owned()));
    }
    if visited.get(node_idx).copied().unwrap_or(true) {
        return Ok(());
    }
    if let Some(v) = visited.get_mut(node_idx) {
        *v = true;
    }
    let (world, mesh_idx, children) = {
        let node = nodes
            .get_mut(node_idx)
            .ok_or_else(|| GltfError::Format(format!("missing node {node_idx}")))?;
        node.parent = parent;
        let world = mul_mat4(&parent_world, &node.local_matrix);
        node.world_matrix = world;
        (world, node.mesh_index, node.children.clone())
    };
    if let Some(mi) = mesh_idx {
        instances.push((node_idx, mi, world));
    }
    for child in children {
        traverse_node(child, Some(node_idx), world, depth + 1, nodes, visited, instances)?;
    }
    Ok(())
}

fn decode_mesh_primitives(
    doc: &JsonVal,
    buffers: &[Vec<u8>],
    mesh_idx: usize,
) -> Result<Vec<CachedPrim>, GltfError> {
    let mesh = doc
        .get_array("meshes")
        .and_then(|a| a.get(mesh_idx))
        .ok_or_else(|| GltfError::Format(format!("missing mesh {mesh_idx}")))?;
    let mesh_name = mesh
        .get_str("name")
        .filter(|s| !s.is_empty())
        .map_or_else(|| format!("mesh_{mesh_idx}"), str::to_owned);
    let Some(prims) = mesh.get_array("primitives") else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(prims.len());
    for prim in prims {
        let mode = prim.get_u32("mode").unwrap_or(4);
        let Some(attrs) = prim.get("attributes") else { continue };
        let Some(pos_acc) = get_json_usize(attrs, "POSITION") else { continue };
        let (pos_comps, pos_count, pos_flat) = read_accessor_f64(doc, buffers, pos_acc)?;
        if pos_comps != 3 {
            return Err(GltfError::Format(format!("POSITION accessor {pos_acc} must be VEC3")));
        }
        let positions = pos_flat.as_chunks::<3>().0.to_vec();
        let normals = match get_json_usize(attrs, "NORMAL") {
            Some(ni) => {
                let (nc, ncount, nflat) = read_accessor_f64(doc, buffers, ni)?;
                (nc == 3 && ncount == pos_count).then(|| nflat.as_chunks::<3>().0.to_vec())
            }
            None => None,
        };
        let texcoords = match get_json_usize(attrs, "TEXCOORD_0") {
            Some(ti) => {
                let (tc, tcount, tflat) = read_accessor_f64(doc, buffers, ti)?;
                (tc == 2 && tcount == pos_count).then(|| {
                    tflat
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| {
                            [
                                f64_to_f32_finite(c[0]).unwrap_or(0.0),
                                f64_to_f32_finite(c[1]).unwrap_or(0.0),
                            ]
                        })
                        .collect()
                })
            }
            None => None,
        };
        let raw_indices = match get_json_usize(prim, "indices") {
            Some(ii) => read_accessor_u32(doc, buffers, ii)?,
            None => (0..u32::try_from(pos_count).unwrap_or(0)).collect(),
        };
        let triangles = assemble_triangles(mode, &raw_indices, pos_count)?;
        out.push(CachedPrim {
            mode,
            pos_acc,
            positions,
            normals,
            texcoords,
            triangles,
            material_index: get_json_usize(prim, "material"),
            mesh_name: mesh_name.clone(),
        });
    }
    Ok(out)
}

fn read_f32_3(a: &[JsonVal]) -> Option<[f32; 3]> {
    Some([
        f64_to_f32_finite(a.first()?.as_f64()?).ok()?,
        f64_to_f32_finite(a.get(1)?.as_f64()?).ok()?,
        f64_to_f32_finite(a.get(2)?.as_f64()?).ok()?,
    ])
}

fn read_f32_4(a: &[JsonVal]) -> Option<[f32; 4]> {
    Some([
        f64_to_f32_finite(a.first()?.as_f64()?).ok()?,
        f64_to_f32_finite(a.get(1)?.as_f64()?).ok()?,
        f64_to_f32_finite(a.get(2)?.as_f64()?).ok()?,
        f64_to_f32_finite(a.get(3)?.as_f64()?).ok()?,
    ])
}

fn read_f64_3(a: &[JsonVal]) -> Option<[f64; 3]> {
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

fn read_f64_4(a: &[JsonVal]) -> Option<[f64; 4]> {
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?, a.get(3)?.as_f64()?])
}

fn read_mat4(arr: &[JsonVal]) -> Result<[f64; 16], GltfError> {
    if arr.len() != 16 {
        return Err(GltfError::Format("node matrix must have 16 elements".to_owned()));
    }
    let mut m = [0.0_f64; 16];
    for (dst, v) in m.iter_mut().zip(arr) {
        *dst = v.as_f64().ok_or_else(|| GltfError::Format("non-numeric entry in node matrix".to_owned()))?;
    }
    Ok(m)
}
