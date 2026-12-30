use arc_kernel::geom::{BrepArena, TopoId, Transform3, Vec3};
use arc_cad::mcad::{
    encode_glb, encode_obj, encode_stl_binary, f64_to_f32_finite, validate_glb, GlbHeader,
    GltfError, GENERATOR, GLB_CHUNK_BIN, GLB_CHUNK_JSON, GLB_MAGIC, GLB_VERSION,
    STL_HEADER_SIZE, STL_TRIANGLE_BYTES,
};
use arc_kernel::mesh::{tessellate_solid, validate_watertight, TessOptions, TriMesh};

fn read_u32_le(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    let (Some(&b0), Some(&b1), Some(&b2), Some(&b3)) =
        (slice.first(), slice.get(1), slice.get(2), slice.get(3))
    else {
        return None;
    };
    Some(u32::from_le_bytes([b0, b1, b2, b3]))
}

fn read_f32_le(bytes: &[u8], offset: usize) -> Option<f32> {
    Some(f32::from_bits(read_u32_le(bytes, offset)?))
}

fn assert_stl_clean_and_exact(bytes: &[u8], expected_tris: usize) -> Result<(), String> {
    let expected_len = STL_HEADER_SIZE + 4 + STL_TRIANGLE_BYTES * expected_tris;
    if bytes.len() != expected_len {
        return Err(format!("stl length mismatch: expected {expected_len}, got {}", bytes.len()));
    }
    let header = bytes.get(..STL_HEADER_SIZE).ok_or("missing stl header")?;
    if !header.starts_with(GENERATOR.as_bytes()) {
        return Err("stl header missing generator".to_owned());
    }
    let tri_count = read_u32_le(bytes, STL_HEADER_SIZE).ok_or("missing tri count")?;
    let expected_u32 = u32::try_from(expected_tris).map_err(|err| err.to_string())?;
    if tri_count != expected_u32 {
        return Err(format!("stl tri count mismatch: expected {expected_u32}, got {tri_count}"));
    }

    for ti in 0..expected_tris {
        let base = STL_HEADER_SIZE + 4 + ti * STL_TRIANGLE_BYTES;
        for slot in 0..12 {
            let val = read_f32_le(bytes, base + slot * 4).ok_or("truncated stl float")?;
            if !val.is_finite() {
                return Err(format!("non-finite stl float at tri {ti} slot {slot}: {val}"));
            }
            if val == 0.0 && val.to_bits() != 0 {
                return Err(format!("negative zero in stl at tri {ti} slot {slot}"));
            }
        }
    }
    Ok(())
}

fn assert_obj_valid(obj: &str, name: &str, mesh: &TriMesh) -> Result<(), String> {
    let mut lines = obj.lines();
    let first = lines.next().ok_or("empty obj")?;
    if first != format!("o {name}") {
        return Err(format!("unexpected obj header: {first}"));
    }
    let mut v_count = 0_usize;
    let mut f_count = 0_usize;
    let mut group_count = 0_usize;
    for line in lines {
        if line.starts_with("v ") {
            v_count += 1;
            if line.contains(" -0 ") || line.ends_with(" -0") {
                return Err(format!("obj contains negative zero vertex: {line}"));
            }
        } else if line.starts_with("usemtl topo_") {
            group_count += 1;
        } else if let Some(rest) = line.strip_prefix("f ") {
            f_count += 1;
            for tok in rest.split_whitespace() {
                let idx = tok.parse::<usize>().map_err(|err| err.to_string())?;
                if idx == 0 || idx > mesh.vertex_count() {
                    return Err(format!("obj face index out of range: {idx}"));
                }
            }
        }
    }
    if v_count != mesh.vertex_count() {
        return Err(format!("obj vertex count mismatch: {v_count} vs {}", mesh.vertex_count()));
    }
    if f_count != mesh.triangle_count() {
        return Err(format!("obj face count mismatch: {f_count} vs {}", mesh.triangle_count()));
    }
    if group_count == 0 {
        return Err("obj missing topo material groups".to_owned());
    }
    Ok(())
}

fn extract_glb_json(glb: &[u8]) -> Result<&str, String> {
    let json_len = read_u32_le(glb, 12).ok_or("missing json length")?;
    let json_len_usize = usize::try_from(json_len).map_err(|err| err.to_string())?;
    let end = 20 + json_len_usize;
    let slice = glb.get(20..end).ok_or("truncated json slice")?;
    std::str::from_utf8(slice).map_err(|err| err.to_string())
}

fn verify_hardware_solid(name: &str, mesh: &TriMesh) -> Result<(), String> {
    let report = validate_watertight(mesh).map_err(|err| err.to_string())?;
    if !report.is_watertight || !report.is_oriented_manifold {
        return Err(format!("{name} mesh is not watertight oriented manifold: {report:?}"));
    }

    let stl_a = encode_stl_binary(name, mesh).map_err(|err| err.to_string())?;
    let stl_b = encode_stl_binary(name, mesh).map_err(|err| err.to_string())?;
    if stl_a != stl_b {
        return Err(format!("{name} stl encoding is non-deterministic"));
    }
    assert_stl_clean_and_exact(&stl_a, mesh.triangle_count())?;

    let obj_a = encode_obj(name, mesh).map_err(|err| err.to_string())?;
    let obj_b = encode_obj(name, mesh).map_err(|err| err.to_string())?;
    if obj_a != obj_b {
        return Err(format!("{name} obj encoding is non-deterministic"));
    }
    assert_obj_valid(&obj_a, name, mesh)?;

    let glb_a = encode_glb(name, mesh).map_err(|err| err.to_string())?;
    let glb_b = encode_glb(name, mesh).map_err(|err| err.to_string())?;
    if glb_a != glb_b {
        return Err(format!("{name} glb encoding is non-deterministic"));
    }
    let summary = validate_glb(&glb_a).map_err(|err| err.to_string())?;
    if summary.header.magic != GLB_MAGIC || summary.header.version != GLB_VERSION {
        return Err(format!("{name} invalid glb header: {:?}", summary.header));
    }
    if summary.json_chunk_len == 0 || summary.bin_chunk_len == 0 || summary.chunk_count != 2 {
        return Err(format!("{name} unexpected glb summary: {summary:?}"));
    }
    let json = extract_glb_json(&glb_a)?;
    if !json.contains("\"generator\":\"arc-mcad 0.1.0\"") {
        return Err(format!("{name} glb json missing generator: {json}"));
    }
    if !json.contains("\"airFormat\":\"0.1.0\"") {
        return Err(format!("{name} glb json missing airFormat: {json}"));
    }
    if !json.contains("\"componentType\":5125") || !json.contains("\"type\":\"SCALAR\"") {
        return Err(format!("{name} glb json missing unsigned int index accessor: {json}"));
    }
    if !json.contains("\"min\":[") || !json.contains("\"max\":[") {
        return Err(format!("{name} glb json missing POSITION bounds: {json}"));
    }
    Ok(())
}

#[test]
fn exports_turbopump_rotor_hub_tube_deterministically() -> Result<(), String> {
    let mut arena = BrepArena::new();
    let solid = arena
        .make_tube("turbopump.rotor_hub", 0.018, 0.046, 0.085, Transform3::IDENTITY)
        .map_err(|err| err.to_string())?;
    let mesh = tessellate_solid(&arena, solid, TessOptions::default())
        .map_err(|err| err.to_string())?;
    verify_hardware_solid("turbopump_rotor_hub", &mesh)
}

#[test]
fn exports_injector_pintle_cylinder_deterministically() -> Result<(), String> {
    let mut arena = BrepArena::new();
    let solid = arena
        .make_cylinder("injector.pintle_tip", 0.0085, 0.042, Transform3::IDENTITY)
        .map_err(|err| err.to_string())?;
    let mesh = tessellate_solid(&arena, solid, TessOptions::default())
        .map_err(|err| err.to_string())?;
    verify_hardware_solid("injector_pintle_tip", &mesh)
}

#[test]
fn exports_actuator_housing_box_deterministically() -> Result<(), String> {
    let mut arena = BrepArena::new();
    let pose = Transform3::from_translation(Vec3::new(0.0, 0.0, 0.030))
        .map_err(|err| err.to_string())?;
    let solid = arena
        .make_box("actuator.housing", Vec3::new(0.120, 0.080, 0.060), pose)
        .map_err(|err| err.to_string())?;
    let mesh = tessellate_solid(&arena, solid, TessOptions::default())
        .map_err(|err| err.to_string())?;
    verify_hardware_solid("actuator_housing", &mesh)
}

#[test]
fn validate_glb_rejects_corrupted_containers() -> Result<(), String> {
    let mut arena = BrepArena::new();
    let solid = arena
        .make_box("valve.body", Vec3::new(0.050, 0.050, 0.040), Transform3::IDENTITY)
        .map_err(|err| err.to_string())?;
    let mesh = tessellate_solid(&arena, solid, TessOptions::default())
        .map_err(|err| err.to_string())?;
    let good = encode_glb("valve_body", &mesh).map_err(|err| err.to_string())?;
    let summary = validate_glb(&good).map_err(|err| err.to_string())?;
    let expected_header = GlbHeader {
        magic: GLB_MAGIC,
        version: GLB_VERSION,
        total_length: u32::try_from(good.len()).map_err(|err| err.to_string())?,
    };
    if summary.header != expected_header {
        return Err("header mismatch".to_owned());
    }

    let mut bad_magic = good.clone();
    if let Some(b) = bad_magic.first_mut() {
        *b = b'X';
    }
    if !matches!(validate_glb(&bad_magic), Err(GltfError::InvalidGlbMagic)) {
        return Err("expected InvalidGlbMagic".to_owned());
    }

    let mut bad_ver = good.clone();
    if let Some(b) = bad_ver.get_mut(4) {
        *b = 1;
    }
    if !matches!(validate_glb(&bad_ver), Err(GltfError::UnsupportedGlbVersion { version: 1 })) {
        return Err("expected UnsupportedGlbVersion".to_owned());
    }

    let mut bad_len = good.clone();
    bad_len.push(0);
    if !matches!(validate_glb(&bad_len), Err(GltfError::GlbLengthMismatch { .. })) {
        return Err("expected GlbLengthMismatch".to_owned());
    }

    let mut bad_chunk = good.clone();
    let wrong_type = 0x1122_3344_u32.to_le_bytes();
    if let Some(dst) = bad_chunk.get_mut(16..20) {
        dst.copy_from_slice(&wrong_type);
    }
    if !matches!(validate_glb(&bad_chunk), Err(GltfError::InvalidChunkType { chunk_index: 0, .. })) {
        return Err("expected InvalidChunkType".to_owned());
    }

    let mut empty_bin = Vec::new();
    let json = b"{\"asset\":{\"version\":\"2.0\"}} ";
    let total = u32::try_from(12 + 8 + json.len() + 8).map_err(|err| err.to_string())?;
    empty_bin.extend_from_slice(&GLB_MAGIC);
    empty_bin.extend_from_slice(&GLB_VERSION.to_le_bytes());
    empty_bin.extend_from_slice(&total.to_le_bytes());
    empty_bin.extend_from_slice(
        &u32::try_from(json.len()).map_err(|err| err.to_string())?.to_le_bytes(),
    );
    empty_bin.extend_from_slice(&GLB_CHUNK_JSON.to_le_bytes());
    empty_bin.extend_from_slice(json);
    empty_bin.extend_from_slice(&0_u32.to_le_bytes());
    empty_bin.extend_from_slice(&GLB_CHUNK_BIN.to_le_bytes());
    if !matches!(validate_glb(&empty_bin), Err(GltfError::EmptyChunk { chunk_index: 1 })) {
        return Err("expected EmptyChunk".to_owned());
    }

    let mut unaligned = Vec::new();
    let unaligned_json = b"{}";
    let unaligned_total = u32::try_from(12 + 8 + unaligned_json.len() + 8 + 4)
        .map_err(|err| err.to_string())?;
    unaligned.extend_from_slice(&GLB_MAGIC);
    unaligned.extend_from_slice(&GLB_VERSION.to_le_bytes());
    unaligned.extend_from_slice(&unaligned_total.to_le_bytes());
    unaligned.extend_from_slice(&2_u32.to_le_bytes());
    unaligned.extend_from_slice(&GLB_CHUNK_JSON.to_le_bytes());
    unaligned.extend_from_slice(unaligned_json);
    unaligned.extend_from_slice(&4_u32.to_le_bytes());
    unaligned.extend_from_slice(&GLB_CHUNK_BIN.to_le_bytes());
    unaligned.extend_from_slice(&[0_u8; 4]);
    if !matches!(validate_glb(&unaligned), Err(GltfError::GlbUnaligned { .. })) {
        return Err("expected GlbUnaligned".to_owned());
    }

    Ok(())
}

#[test]
fn narrowing_and_empty_guards_work() -> Result<(), String> {
    let neg_zero = f64_to_f32_finite(-0.0).map_err(|err| err.to_string())?;
    if neg_zero.to_bits() != 0 {
        return Err("negative zero was not normalized".to_owned());
    }
    let tiny = f64_to_f32_finite(1e-40).map_err(|err| err.to_string())?;
    if !tiny.is_finite() {
        return Err("subnormal conversion not finite".to_owned());
    }
    if !matches!(f64_to_f32_finite(f64::NAN), Err(GltfError::NonFiniteCoordinate { .. })) {
        return Err("expected NaN rejection".to_owned());
    }
    if !matches!(f64_to_f32_finite(f64::INFINITY), Err(GltfError::NonFiniteCoordinate { .. })) {
        return Err("expected Inf rejection".to_owned());
    }
    if !matches!(f64_to_f32_finite(1e40), Err(GltfError::FloatOverflow { .. })) {
        return Err("expected overflow rejection".to_owned());
    }

    let empty = TriMesh::default();
    if !matches!(encode_stl_binary("empty_part", &empty), Err(GltfError::EmptyMesh)) {
        return Err("expected EmptyMesh from stl".to_owned());
    }
    if !matches!(encode_obj("empty_part", &empty), Err(GltfError::EmptyMesh)) {
        return Err("expected EmptyMesh from obj".to_owned());
    }
    if !matches!(encode_glb("empty_part", &empty), Err(GltfError::EmptyMesh)) {
        return Err("expected EmptyMesh from glb".to_owned());
    }

    let mut tri_mesh = TriMesh::default();
    let topo = TopoId::derive("pump.flange", "face.top", "z0").map_err(|err| err.to_string())?;
    let v0 = tri_mesh.push_vertex(Vec3::new(-0.0, 0.0, 0.0)).map_err(|err| err.to_string())?;
    let v1 = tri_mesh.push_vertex(Vec3::new(0.05, 0.0, 0.0)).map_err(|err| err.to_string())?;
    let v2 = tri_mesh.push_vertex(Vec3::new(0.0, 0.05, 0.0)).map_err(|err| err.to_string())?;
    tri_mesh.push_triangle([v0, v1, v2], topo).map_err(|err| err.to_string())?;
    let stl = encode_stl_binary("pump_flange", &tri_mesh).map_err(|err| err.to_string())?;
    assert_stl_clean_and_exact(&stl, 1)?;

    Ok(())
}
