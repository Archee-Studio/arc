use arc_kernel::geom::{TopoId, Vec3};
use arc_kernel::mesh::{Skin, TriMesh};
use arc_kernel::solid::V3;

use crate::mcad::glb::codec::{validate_glb, GLB_CHUNK_HEADER_SIZE, GLB_HEADER_SIZE};
use crate::mcad::glb::scene::{
    encode_glb_rich_scene, encode_glb_scene, GlbExtraVal, GlbNodePart, RichGlbNodePart,
};
use crate::mcad::material::PbrMaterial;
use crate::mcad::mesh_io::solids::{
    encode_glb_rich_solids, encode_glb_solids, skin_to_trimesh, RichSolidPart,
};
use crate::mcad::num::read_u32_le;

fn extract_json(glb: &[u8]) -> Result<String, String> {
    let _summary = validate_glb(glb).map_err(|err| err.to_string())?;
    let json_len_u32 = read_u32_le(glb, GLB_HEADER_SIZE).map_err(|err| err.to_string())?;
    let json_len = usize::try_from(json_len_u32).map_err(|err| err.to_string())?;
    let start = GLB_HEADER_SIZE + GLB_CHUNK_HEADER_SIZE;
    let end = start + json_len;
    let slice = glb
        .get(start..end)
        .ok_or_else(|| "json slice out of bounds".to_owned())?;
    std::str::from_utf8(slice)
        .map(|s| s.trim().to_owned())
        .map_err(|err| err.to_string())
}

fn tetra_mesh() -> Result<(TriMesh, TopoId), String> {
    let topo = TopoId::derive("tetra", "solid", "").map_err(|err| err.to_string())?;
    let mut mesh = TriMesh::default();
    let v0 = mesh
        .push_vertex(Vec3::new(0.0, 0.0, 0.0))
        .map_err(|err| err.to_string())?;
    let v1 = mesh
        .push_vertex(Vec3::new(1.0, 0.0, 0.0))
        .map_err(|err| err.to_string())?;
    let v2 = mesh
        .push_vertex(Vec3::new(0.0, 1.0, 0.0))
        .map_err(|err| err.to_string())?;
    let v3 = mesh
        .push_vertex(Vec3::new(0.0, 0.0, 1.0))
        .map_err(|err| err.to_string())?;
    for tri in [[v0, v2, v1], [v0, v1, v3], [v1, v2, v3], [v2, v0, v3]] {
        mesh.push_triangle(tri, topo).map_err(|err| err.to_string())?;
    }
    Ok((mesh, topo))
}

fn cube_skin() -> Skin {
    let points = vec![
        V3::new(0.0, 0.0, 0.0),
        V3::new(10.0, 0.0, 0.0),
        V3::new(10.0, 10.0, 0.0),
        V3::new(0.0, 10.0, 0.0),
        V3::new(0.0, 0.0, 10.0),
        V3::new(10.0, 0.0, 10.0),
        V3::new(10.0, 10.0, 10.0),
        V3::new(0.0, 10.0, 10.0),
    ];
    let faces = vec![
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [2, 3, 7],
        [2, 7, 6],
        [1, 2, 6],
        [1, 6, 5],
        [3, 0, 4],
        [3, 4, 7],
    ];
    Skin {
        points,
        faces,
        on: Vec::new(),
        surfaces: Vec::new(),
    }
}

#[test]
fn rich_scene_serializes_stress_quality_and_extras() -> Result<(), String> {
    let (mesh, topo) = tetra_mesh()?;
    let stress = [10.0_f32, 25.5, 40.0, 12.5];
    let quality = [0.9_f32, 0.85, 0.7, 0.95];
    let part = RichGlbNodePart {
        base: GlbNodePart {
            name: "bracket".to_owned(),
            mesh: &mesh,
            material: PbrMaterial::from_engineering_name("steel", None),
            translation: [0.0; 3],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            topo_id: topo,
            source_file: Some("bracket.arcl".to_owned()),
            source_line: Some(42),
        },
        vertex_stress: Some(&stress),
        vertex_quality: Some(&quality),
        extras: vec![
            ("mass_g".to_owned(), GlbExtraVal::Float(123.5)),
            ("nan_skip".to_owned(), GlbExtraVal::Float(f64::NAN)),
            ("inf_skip".to_owned(), GlbExtraVal::Float(f64::INFINITY)),
            ("bolt_count".to_owned(), GlbExtraVal::Int(7)),
            ("critical".to_owned(), GlbExtraVal::Bool(true)),
            ("grade".to_owned(), GlbExtraVal::Str("AISI \"316L\"".to_owned())),
        ],
    };

    let glb = encode_glb_rich_scene(&[part], &[]).map_err(|err| err.to_string())?;
    let json = extract_json(&glb)?;

    for needle in [
        "\"_ARC_STRESS\":3",
        "\"_ARC_QUALITY\":4",
        "\"source_line\":42",
        "\"mass_g\":123.5",
        "\"bolt_count\":7",
        "\"critical\":true",
        "\"grade\":\"AISI \\\"316L\\\"\"",
    ] {
        if !json.contains(needle) {
            return Err(format!("missing {needle} in {json}"));
        }
    }
    for forbidden in ["nan_skip", "inf_skip", "NaN", "inf"] {
        if json.contains(forbidden) {
            return Err(format!("unexpected {forbidden} in {json}"));
        }
    }
    Ok(())
}

#[test]
fn rich_scene_rejects_bad_vertex_attributes() -> Result<(), String> {
    let (mesh, topo) = tetra_mesh()?;
    let make_part = |stress, quality| RichGlbNodePart {
        base: GlbNodePart {
            name: "tetra".to_owned(),
            mesh: &mesh,
            material: PbrMaterial::from_engineering_name("steel", None),
            translation: [0.0; 3],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            topo_id: topo,
            source_file: None,
            source_line: None,
        },
        vertex_stress: stress,
        vertex_quality: quality,
        extras: Vec::new(),
    };

    let short = [1.0_f32, 2.0, 3.0];
    if encode_glb_rich_scene(&[make_part(Some(&short), None)], &[]).is_ok() {
        return Err("expected length mismatch error for _ARC_STRESS".to_owned());
    }
    let bad = [1.0_f32, f32::NAN, 0.5, 0.8];
    if encode_glb_rich_scene(&[make_part(None, Some(&bad))], &[]).is_ok() {
        return Err("expected non-finite error for _ARC_QUALITY".to_owned());
    }
    Ok(())
}

#[test]
fn skin_to_trimesh_shares_vertices_and_encodes_rich_solids() -> Result<(), String> {
    let skin = cube_skin();
    let mesh = skin_to_trimesh("gearbox.cube", &skin, 1e-3).map_err(|err| err.to_string())?;
    if mesh.vertex_count() != 8 {
        return Err(format!("expected 8 shared vertices, got {}", mesh.vertex_count()));
    }
    if mesh.triangle_count() != 12 {
        return Err(format!("expected 12 triangles, got {}", mesh.triangle_count()));
    }

    let stress = vec![50.0_f32; mesh.vertex_count()];
    let quality = vec![0.92_f32; mesh.vertex_count()];
    let rich = RichSolidPart {
        path: "gearbox.cube".to_owned(),
        mesh: &mesh,
        material: PbrMaterial::from_engineering_name("6061-T6", None),
        vertex_stress: Some(&stress),
        vertex_quality: Some(&quality),
        extras: vec![("display_name".to_owned(), GlbExtraVal::Str("Cube".to_owned()))],
    };
    let rich_glb = encode_glb_rich_solids(&[rich]).map_err(|err| err.to_string())?;
    let json = extract_json(&rich_glb)?;
    if !json.contains("\"_ARC_STRESS\":")
        || !json.contains("\"_ARC_QUALITY\":")
        || !json.contains("\"display_name\":\"Cube\"")
    {
        return Err(format!("missing rich solid metadata in {json}"));
    }

    let plain_glb = encode_glb_solids(&[("gearbox.cube".to_owned(), skin)], &|_| None)
        .map_err(|err| err.to_string())?;
    let plain_json = extract_json(&plain_glb)?;
    if plain_json.contains("_ARC_STRESS") || plain_json.contains("_ARC_QUALITY") {
        return Err(format!("unexpected custom attr in plain glb: {plain_json}"));
    }

    let (tetra, topo) = tetra_mesh()?;
    let compat = encode_glb_scene(
        &[GlbNodePart {
            name: "tetra".to_owned(),
            mesh: &tetra,
            material: PbrMaterial::from_engineering_name("steel", None),
            translation: [0.0; 3],
            rotation_xyzw: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
            topo_id: topo,
            source_file: None,
            source_line: None,
        }],
        &[],
    )
    .map_err(|err| err.to_string())?;
    let compat_json = extract_json(&compat)?;
    if compat_json.contains("_ARC_STRESS") || compat_json.contains("_ARC_QUALITY") {
        return Err(format!("unexpected custom attr in compat glb: {compat_json}"));
    }
    Ok(())
}
