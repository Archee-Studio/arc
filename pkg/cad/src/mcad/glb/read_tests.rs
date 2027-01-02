use arc_kernel::geom::{TopoId, Vec3};
use arc_kernel::mesh::TriMesh;
use arc_sys::io::json::parse_json;

use crate::mcad::glb::codec::{encode_glb, validate_glb, GLB_CHUNK_HEADER_SIZE, GLB_HEADER_SIZE};
use crate::mcad::glb::container::{decode_base64, encode_base64, encode_glb_to_gltf_embedded};
use crate::mcad::glb::read::{encode_gltf_as_glb, read_gltf, read_gltf_with_resolver};
use crate::mcad::glb::scene::{encode_glb_scene, GlbNodePart};
use crate::mcad::material::PbrMaterial;
use crate::mcad::num::read_u32_le;

fn extract_json_str(glb: &[u8]) -> Result<String, String> {
    let _s = validate_glb(glb).map_err(|e| e.to_string())?;
    let json_len = usize::try_from(read_u32_le(glb, GLB_HEADER_SIZE).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let start = GLB_HEADER_SIZE + GLB_CHUNK_HEADER_SIZE;
    let slice = glb.get(start..start + json_len).ok_or("json slice oob")?;
    std::str::from_utf8(slice)
        .map(|s| s.trim().to_owned())
        .map_err(|e| e.to_string())
}

fn tetra_mesh() -> Result<(TriMesh, TopoId), String> {
    let topo = TopoId::derive("test.tetra", "solid", "").map_err(|e| e.to_string())?;
    let mut mesh = TriMesh::default();
    let v0 = mesh.push_vertex(Vec3::new(0.0, 0.0, 0.0)).map_err(|e| e.to_string())?;
    let v1 = mesh.push_vertex(Vec3::new(1.0, 0.0, 0.0)).map_err(|e| e.to_string())?;
    let v2 = mesh.push_vertex(Vec3::new(0.0, 1.0, 0.0)).map_err(|e| e.to_string())?;
    let v3 = mesh.push_vertex(Vec3::new(0.0, 0.0, 1.0)).map_err(|e| e.to_string())?;
    for tri in [[v0, v2, v1], [v0, v1, v3], [v1, v2, v3], [v2, v0, v3]] {
        mesh.push_triangle(tri, topo).map_err(|e| e.to_string())?;
    }
    Ok((mesh, topo))
}

#[test]
fn base64_roundtrips_all_lengths() -> Result<(), String> {
    for len in 0..16 {
        let data: Vec<u8> = (0..len).map(|i| u8::try_from(i * 17 % 256).unwrap_or(0)).collect();
        let enc = encode_base64(&data);
        let dec = decode_base64(&enc).map_err(|e| e.to_string())?;
        if dec != data {
            return Err(format!("base64 mismatch for len {len}"));
        }
    }
    Ok(())
}

#[test]
fn legacy_encode_glb_writes_unit_normals_and_roundtrips() -> Result<(), String> {
    let (mesh, _) = tetra_mesh()?;
    let glb = encode_glb("flange_tetra", &mesh).map_err(|e| e.to_string())?;
    let json = extract_json_str(&glb)?;
    if !json.contains("\"NORMAL\":1") {
        return Err(format!("missing NORMAL attribute in legacy encode_glb: {json}"));
    }
    let doc = read_gltf(&glb).map_err(|e| e.to_string())?;
    if doc.total_triangles != 4 || doc.total_vertices != 4 {
        return Err(format!(
            "roundtrip mismatch: tris={} verts={}",
            doc.total_triangles, doc.total_vertices
        ));
    }
    let prim = doc.primitives.first().ok_or("missing prim")?;
    let nrms = prim.normals.as_ref().ok_or("missing decoded normals")?;
    for (i, n) in nrms.iter().enumerate() {
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if (len - 1.0).abs() > 1e-3 {
            return Err(format!("non-unit normal at {i}: {n:?} len={len}"));
        }
    }
    let embedded = encode_glb_to_gltf_embedded(&glb).map_err(|e| e.to_string())?;
    let doc_emb = read_gltf(embedded.as_bytes()).map_err(|e| e.to_string())?;
    if doc_emb.total_triangles != 4 || doc_emb.total_vertices != 4 {
        return Err("embedded gltf roundtrip count mismatch".to_owned());
    }
    Ok(())
}

#[test]
fn sparse_accessor_without_buffer_view_decodes_cleanly() -> Result<(), String> {
    let mut bin = Vec::new();
    let indices: [u16; 3] = [0, 1, 2];
    for idx in indices {
        bin.extend_from_slice(&idx.to_le_bytes());
    }
    bin.resize(8, 0);
    let sparse_idx: [u16; 2] = [1, 2];
    for idx in sparse_idx {
        bin.extend_from_slice(&idx.to_le_bytes());
    }
    let sparse_vals: [[f32; 3]; 2] = [[2.0, 0.0, 0.0], [0.0, 3.0, 0.0]];
    for v in sparse_vals {
        for c in v {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let uri = format!("data:application/octet-stream;base64,{}", encode_base64(&bin));
    let gltf = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":1}},"indices":0}}]}}],"accessors":[{{"bufferView":0,"componentType":5123,"count":3,"type":"SCALAR"}},{{"componentType":5126,"count":3,"type":"VEC3","sparse":{{"count":2,"indices":{{"bufferView":1,"componentType":5123}},"values":{{"bufferView":2}}}}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":6}},{{"buffer":0,"byteOffset":8,"byteLength":4}},{{"buffer":0,"byteOffset":12,"byteLength":24}}],"buffers":[{{"uri":"{uri}","byteLength":{}}}]}}"#,
        bin.len()
    );
    let doc = read_gltf(gltf.as_bytes()).map_err(|e| e.to_string())?;
    if doc.total_triangles != 1 || doc.total_vertices != 3 {
        return Err(format!("unexpected sparse counts: {} {}", doc.total_triangles, doc.total_vertices));
    }
    let bb = doc.bounds.ok_or("missing sparse bbox")?;
    if (bb.max.x - 2.0).abs() > 1e-5 || (bb.max.z - 3.0).abs() > 1e-5 {
        return Err(format!("unexpected sparse bbox: {bb:?}"));
    }
    Ok(())
}

#[test]
fn quantized_and_strip_fan_primitives_decode_with_external_bin() -> Result<(), String> {
    let mut bin = Vec::new();
    let pos_i16: [[i16; 3]; 4] = [
        [0, 0, 0],
        [32_767, 0, 0],
        [0, 32_767, 0],
        [32_767, 32_767, 0],
    ];
    for p in pos_i16 {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    let gltf = format!(
        r#"{{"asset":{{"version":"2.0"}},"extensionsUsed":["KHR_mesh_quantization"],"scene":0,"scenes":[{{"nodes":[0,1]}}],"nodes":[{{"mesh":0,"translation":[1.0,2.0,3.0]}},{{"mesh":1,"scale":[-1.0,1.0,1.0]}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"mode":5}}]}},{{"primitives":[{{"attributes":{{"POSITION":0}},"mode":6}}]}}],"accessors":[{{"bufferView":0,"componentType":5122,"normalized":true,"count":4,"type":"VEC3"}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":24}}],"buffers":[{{"uri":"quad%20data.bin","byteLength":{}}}]}}"#,
        bin.len()
    );
    let doc = read_gltf_with_resolver(gltf.as_bytes(), &|uri| {
        if uri == "quad data.bin" {
            Ok(bin.clone())
        } else {
            Err(format!("unexpected uri {uri}"))
        }
    })
    .map_err(|e| e.to_string())?;
    if doc.total_triangles != 4 || doc.total_vertices != 4 {
        return Err(format!(
            "expected 4 tris and 4 shared verts, got {} tris / {} verts",
            doc.total_triangles, doc.total_vertices
        ));
    }
    let rt_glb = encode_gltf_as_glb(&doc).map_err(|e| e.to_string())?;
    let rt_doc = read_gltf(&rt_glb).map_err(|e| e.to_string())?;
    if rt_doc.total_triangles != 4 {
        return Err(format!("rt triangle mismatch: {}", rt_doc.total_triangles));
    }
    Ok(())
}

#[test]
fn scene_encoder_deduplicates_materials_and_builds_dot_hierarchy() -> Result<(), String> {
    let (mesh, topo) = tetra_mesh()?;
    let mat = PbrMaterial::from_engineering_name("C45", None);
    let parts = vec![
        GlbNodePart {
            name: "gearbox.housing.base".to_owned(),
            mesh: &mesh,
            material: mat.clone(),
            translation: [0.0; 3],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            topo_id: topo,
            source_file: None,
            source_line: None,
        },
        GlbNodePart {
            name: "gearbox.housing.lid".to_owned(),
            mesh: &mesh,
            material: mat.clone(),
            translation: [0.0, 0.0, 0.1],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            topo_id: topo,
            source_file: None,
            source_line: None,
        },
        GlbNodePart {
            name: "gearbox.shafts.input".to_owned(),
            mesh: &mesh,
            material: mat,
            translation: [0.1, 0.0, 0.0],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            topo_id: topo,
            source_file: None,
            source_line: None,
        },
    ];
    let glb = encode_glb_scene(&parts, &[]).map_err(|e| e.to_string())?;
    let json = extract_json_str(&glb)?;
    let parsed = parse_json(&json).map_err(|e| e.to_string())?;
    let mats = parsed.get_array("materials").ok_or("missing materials")?;
    if mats.len() != 1 {
        return Err(format!("expected 1 deduplicated material, got {}", mats.len()));
    }
    let scene_roots = parsed
        .get_array("scenes")
        .and_then(|s| s.first())
        .and_then(|s| s.get_array("nodes"))
        .ok_or("missing scene roots")?;
    if scene_roots.len() != 1 {
        return Err(format!("expected 1 root group node, got {}", scene_roots.len()));
    }
    let nodes = parsed.get_array("nodes").ok_or("missing nodes")?;
    if nodes.len() != 6 {
        return Err(format!("expected 3 leaves + 3 group nodes = 6, got {}", nodes.len()));
    }
    Ok(())
}
