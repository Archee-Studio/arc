use std::fmt::Write;

use arc_compiler::air::SectionKind;
use arc_kernel::mesh::TriMesh;

use crate::mcad::error::GltfError;
use crate::mcad::glb::anim::{f64_to_f32_clamped, zup_to_yup_vec3};
use crate::mcad::num::{escape_json_string, f64_to_f32_finite, read_magic4, read_u32_le, validate_name};
use crate::mcad::{air_format_string, GENERATOR};

pub const GLB_MAGIC: [u8; 4] = *b"glTF";
pub const GLB_VERSION: u32 = 2;
pub const GLB_HEADER_SIZE: usize = 12;
pub const GLB_CHUNK_HEADER_SIZE: usize = 8;
pub const GLB_CHUNK_JSON: u32 = 0x4E4F_534A;
pub const GLB_CHUNK_BIN: u32 = 0x004E_4942;

const COMPONENT_TYPE_FLOAT: u32 = 5126;
const COMPONENT_TYPE_UNSIGNED_INT: u32 = 5125;
const TARGET_ARRAY_BUFFER: u32 = 34962;
const TARGET_ELEMENT_ARRAY_BUFFER: u32 = 34963;
const PRIMITIVE_MODE_TRIANGLES: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlbHeader {
    pub magic: [u8; 4],
    pub version: u32,
    pub total_length: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlbSummary {
    pub header: GlbHeader,
    pub json_chunk_len: u32,
    pub bin_chunk_len: u32,
    pub chunk_count: u32,
}

struct JsonMeshLayout<'a> {
    name: &'a str,
    vertex_count: usize,
    index_count: usize,
    pos_byte_len: usize,
    nrm_byte_len: usize,
    idx_byte_len: usize,
    bin_raw_len: usize,
    min_pos: [f32; 3],
    max_pos: [f32; 3],
}

pub(crate) fn compute_yup_normals(mesh: &TriMesh) -> Result<Vec<[f32; 3]>, GltfError> {
    let vc = mesh.vertex_count();
    let tc = mesh.triangle_count();
    let mut nacc = vec![[0.0_f64; 3]; vc];
    for ti in 0..tc {
        let Some(&tri) = mesh.indices.get(ti) else {
            return Err(GltfError::EmptyMesh);
        };
        let mut pts = [[0.0_f64; 3]; 3];
        for (slot, &vi) in tri.iter().enumerate() {
            let vi_usize = usize::try_from(vi)
                .ok()
                .ok_or(GltfError::IntegerOverflow { field: "glb index" })?;
            if vi_usize >= vc {
                return Err(GltfError::IndexOutOfBounds { index: vi, vertex_count: vc });
            }
            let p = mesh.vertex(vi)?;
            if let Some(dst) = pts.get_mut(slot) {
                *dst = [p.x, p.z, -p.y];
            }
        }
        let e1 = [pts[1][0] - pts[0][0], pts[1][1] - pts[0][1], pts[1][2] - pts[0][2]];
        let e2 = [pts[2][0] - pts[0][0], pts[2][1] - pts[0][1], pts[2][2] - pts[0][2]];
        let n = [
            e1[1] * e2[2] - e1[2] * e2[1],
            e1[2] * e2[0] - e1[0] * e2[2],
            e1[0] * e2[1] - e1[1] * e2[0],
        ];
        for &vi in &tri {
            if let Ok(k) = usize::try_from(vi)
                && let Some(a) = nacc.get_mut(k)
            {
                a[0] += n[0];
                a[1] += n[1];
                a[2] += n[2];
            }
        }
    }
    let mut out = Vec::with_capacity(vc);
    for a in nacc {
        let len = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        if len > 1e-30 && len.is_finite() {
            let nx = f64_to_f32_clamped(a[0] / len);
            let ny = f64_to_f32_clamped(a[1] / len);
            let nz = f64_to_f32_clamped(a[2] / len);
            let sq = nx * nx + ny * ny + nz * nz;
            if sq.is_finite() && (sq - 1.0).abs() <= 0.01 {
                out.push([nx, ny, nz]);
                continue;
            }
        }
        out.push([0.0, 1.0, 0.0]);
    }
    Ok(out)
}

pub fn encode_glb(name: &str, mesh: &TriMesh) -> Result<Vec<u8>, GltfError> {
    validate_name(name)?;
    mesh.validate_buffers()?;
    let vertex_count = mesh.vertex_count();
    let tri_count = mesh.triangle_count();
    if tri_count == 0 {
        return Err(GltfError::EmptyMesh);
    }
    let index_count = tri_count
        .checked_mul(3)
        .ok_or(GltfError::IntegerOverflow { field: "glb index count" })?;

    let pos_byte_len = vertex_count
        .checked_mul(12)
        .ok_or(GltfError::IntegerOverflow { field: "glb position byte length" })?;
    let nrm_byte_len = pos_byte_len;
    let idx_byte_len = index_count
        .checked_mul(4)
        .ok_or(GltfError::IntegerOverflow { field: "glb index byte length" })?;
    let bin_raw_len = pos_byte_len
        .checked_add(nrm_byte_len)
        .and_then(|v| v.checked_add(idx_byte_len))
        .ok_or(GltfError::IntegerOverflow { field: "glb bin byte length" })?;
    let bin_padded_len = align4(bin_raw_len)?;

    let mut bin = Vec::with_capacity(bin_padded_len);
    let mut min_x = 0.0_f32;
    let mut min_y = 0.0_f32;
    let mut min_z = 0.0_f32;
    let mut max_x = 0.0_f32;
    let mut max_y = 0.0_f32;
    let mut max_z = 0.0_f32;

    for vi in 0..vertex_count {
        let vi_u32 = u32::try_from(vi)
            .ok()
            .ok_or(GltfError::IntegerOverflow { field: "glb vertex index" })?;
        let p = mesh.vertex(vi_u32)?;
        let [x, y, z] = zup_to_yup_vec3([
            f64_to_f32_finite(p.x)?,
            f64_to_f32_finite(p.y)?,
            f64_to_f32_finite(p.z)?,
        ]);
        if vi == 0 {
            min_x = x;
            min_y = y;
            min_z = z;
            max_x = x;
            max_y = y;
            max_z = z;
        } else {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            min_z = min_z.min(z);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
            max_z = max_z.max(z);
        }
        bin.extend_from_slice(&x.to_le_bytes());
        bin.extend_from_slice(&y.to_le_bytes());
        bin.extend_from_slice(&z.to_le_bytes());
    }

    for n in compute_yup_normals(mesh)? {
        bin.extend_from_slice(&n[0].to_le_bytes());
        bin.extend_from_slice(&n[1].to_le_bytes());
        bin.extend_from_slice(&n[2].to_le_bytes());
    }

    for ti in 0..tri_count {
        let Some(&tri) = mesh.indices.get(ti) else {
            return Err(GltfError::EmptyMesh);
        };
        for idx in tri {
            let idx_usize = usize::try_from(idx)
                .ok()
                .ok_or(GltfError::IntegerOverflow { field: "glb index" })?;
            if idx_usize >= vertex_count {
                return Err(GltfError::IndexOutOfBounds { index: idx, vertex_count });
            }
            bin.extend_from_slice(&idx.to_le_bytes());
        }
    }
    if bin_padded_len > bin.len() {
        bin.resize(bin_padded_len, 0_u8);
    }

    let layout = JsonMeshLayout {
        name,
        vertex_count,
        index_count,
        pos_byte_len,
        nrm_byte_len,
        idx_byte_len,
        bin_raw_len,
        min_pos: [min_x, min_y, min_z],
        max_pos: [max_x, max_y, max_z],
    };
    let json = build_gltf_json(&layout)?;
    let mut json_bytes = json.into_bytes();
    let json_padded_len = align4(json_bytes.len())?;
    json_bytes.resize(json_padded_len, b' ');

    let json_len_u32 = u32::try_from(json_padded_len)
        .ok()
        .ok_or(GltfError::IntegerOverflow { field: "glb json chunk length" })?;
    let bin_len_u32 = u32::try_from(bin_padded_len)
        .ok()
        .ok_or(GltfError::IntegerOverflow { field: "glb bin chunk length" })?;

    let total_len = GLB_HEADER_SIZE
        .checked_add(GLB_CHUNK_HEADER_SIZE)
        .and_then(|v| v.checked_add(json_padded_len))
        .and_then(|v| v.checked_add(GLB_CHUNK_HEADER_SIZE))
        .and_then(|v| v.checked_add(bin_padded_len))
        .ok_or(GltfError::IntegerOverflow { field: "glb total byte length" })?;
    let total_len_u32 = u32::try_from(total_len)
        .ok()
        .ok_or(GltfError::IntegerOverflow { field: "glb total byte length u32" })?;

    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&GLB_MAGIC);
    out.extend_from_slice(&GLB_VERSION.to_le_bytes());
    out.extend_from_slice(&total_len_u32.to_le_bytes());
    out.extend_from_slice(&json_len_u32.to_le_bytes());
    out.extend_from_slice(&GLB_CHUNK_JSON.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&bin_len_u32.to_le_bytes());
    out.extend_from_slice(&GLB_CHUNK_BIN.to_le_bytes());
    out.extend_from_slice(&bin);
    Ok(out)
}

pub fn validate_glb(bytes: &[u8]) -> Result<GlbSummary, GltfError> {
    if bytes.len() < GLB_HEADER_SIZE {
        return Err(GltfError::GlbTruncated { expected: GLB_HEADER_SIZE, actual: bytes.len() });
    }
    let magic = read_magic4(bytes, 0)?;
    if magic != GLB_MAGIC {
        return Err(GltfError::InvalidGlbMagic);
    }
    let version = read_u32_le(bytes, 4)?;
    if version != GLB_VERSION {
        return Err(GltfError::UnsupportedGlbVersion { version });
    }
    let total_length_u32 = read_u32_le(bytes, 8)?;
    let total_length = usize::try_from(total_length_u32)
        .ok()
        .ok_or(GltfError::IntegerOverflow { field: "glb header length" })?;
    if !total_length.is_multiple_of(4) {
        return Err(GltfError::GlbUnaligned { value: total_length });
    }
    if total_length != bytes.len() {
        return Err(GltfError::GlbLengthMismatch { declared: total_length, actual: bytes.len() });
    }

    let mut offset = GLB_HEADER_SIZE;
    let json_len_u32 = read_u32_le(bytes, offset)?;
    let json_type_off = offset
        .checked_add(4)
        .ok_or(GltfError::IntegerOverflow { field: "json chunk type offset" })?;
    let json_type = read_u32_le(bytes, json_type_off)?;
    if json_type != GLB_CHUNK_JSON {
        return Err(GltfError::InvalidChunkType { chunk_index: 0, chunk_type: json_type });
    }
    let json_len = validate_chunk_len(json_len_u32, 0)?;
    let json_start = offset
        .checked_add(GLB_CHUNK_HEADER_SIZE)
        .ok_or(GltfError::IntegerOverflow { field: "json chunk start" })?;
    let json_end = json_start
        .checked_add(json_len)
        .ok_or(GltfError::IntegerOverflow { field: "json chunk end" })?;
    let json_slice = bytes
        .get(json_start..json_end)
        .ok_or(GltfError::GlbTruncated { expected: json_end, actual: bytes.len() })?;
    let json_text = std::str::from_utf8(json_slice).map_err(|err| GltfError::Format(err.to_string()))?;
    let trimmed = json_text.trim();
    if !trimmed.starts_with('{') || !trimmed.ends_with('}') {
        return Err(GltfError::InvalidJsonChunk);
    }
    offset = json_end;

    let bin_len_u32 = read_u32_le(bytes, offset)?;
    let bin_type_off = offset
        .checked_add(4)
        .ok_or(GltfError::IntegerOverflow { field: "bin chunk type offset" })?;
    let bin_type = read_u32_le(bytes, bin_type_off)?;
    if bin_type != GLB_CHUNK_BIN {
        return Err(GltfError::InvalidChunkType { chunk_index: 1, chunk_type: bin_type });
    }
    let bin_len = validate_chunk_len(bin_len_u32, 1)?;
    let bin_start = offset
        .checked_add(GLB_CHUNK_HEADER_SIZE)
        .ok_or(GltfError::IntegerOverflow { field: "bin chunk start" })?;
    let bin_end = bin_start
        .checked_add(bin_len)
        .ok_or(GltfError::IntegerOverflow { field: "bin chunk end" })?;
    let remaining_after_bin = bytes
        .len()
        .checked_sub(bin_start)
        .ok_or(GltfError::GlbTruncated { expected: bin_start, actual: bytes.len() })?;
    if remaining_after_bin < bin_len {
        return Err(GltfError::GlbTruncated { expected: bin_end, actual: bytes.len() });
    }
    offset = bin_end;

    let mut chunk_count = 2_u32;
    while offset < bytes.len() {
        let extra_len_u32 = read_u32_le(bytes, offset)?;
        let extra_type_off = offset
            .checked_add(4)
            .ok_or(GltfError::IntegerOverflow { field: "extra chunk type offset" })?;
        let _extra_type = read_u32_le(bytes, extra_type_off)?;
        let extra_len = validate_chunk_len(extra_len_u32, chunk_count)?;
        let data_start = offset
            .checked_add(GLB_CHUNK_HEADER_SIZE)
            .ok_or(GltfError::IntegerOverflow { field: "extra chunk start" })?;
        let data_end = data_start
            .checked_add(extra_len)
            .ok_or(GltfError::IntegerOverflow { field: "extra chunk end" })?;
        let remaining_extra = bytes
            .len()
            .checked_sub(data_start)
            .ok_or(GltfError::GlbTruncated { expected: data_start, actual: bytes.len() })?;
        if remaining_extra < extra_len {
            return Err(GltfError::GlbTruncated { expected: data_end, actual: bytes.len() });
        }
        offset = data_end;
        chunk_count = chunk_count
            .checked_add(1)
            .ok_or(GltfError::IntegerOverflow { field: "glb chunk count" })?;
    }

    Ok(GlbSummary {
        header: GlbHeader { magic, version, total_length: total_length_u32 },
        json_chunk_len: json_len_u32,
        bin_chunk_len: bin_len_u32,
        chunk_count,
    })
}

fn validate_chunk_len(len_u32: u32, chunk_index: u32) -> Result<usize, GltfError> {
    let len = usize::try_from(len_u32)
        .ok()
        .ok_or(GltfError::IntegerOverflow { field: "chunk length" })?;
    if len == 0 {
        return Err(GltfError::EmptyChunk { chunk_index });
    }
    if !len.is_multiple_of(4) {
        return Err(GltfError::GlbUnaligned { value: len });
    }
    Ok(len)
}

fn align4(value: usize) -> Result<usize, GltfError> {
    let rem = value % 4;
    if rem == 0 {
        Ok(value)
    } else {
        value.checked_add(4 - rem).ok_or(GltfError::IntegerOverflow { field: "align4" })
    }
}

fn build_gltf_json(layout: &JsonMeshLayout<'_>) -> Result<String, GltfError> {
    let mut out = String::new();
    let air_ver = air_format_string();
    let section_kind = SectionKind::MeshBlob.as_u16();
    let [min_x, min_y, min_z] = layout.min_pos;
    let [max_x, max_y, max_z] = layout.max_pos;

    write!(out, "{{\"asset\":{{\"version\":\"2.0\",\"generator\":")
        .map_err(|err| GltfError::Format(err.to_string()))?;
    escape_json_string(GENERATOR, &mut out)?;
    write!(out, ",\"extras\":{{\"airFormat\":")
        .map_err(|err| GltfError::Format(err.to_string()))?;
    escape_json_string(&air_ver, &mut out)?;
    write!(
        out,
        ",\"airSectionKind\":{section_kind}}}}},\"scene\":0,\"scenes\":[{{\"nodes\":[0]}}],\"nodes\":[{{\"name\":"
    )
    .map_err(|err| GltfError::Format(err.to_string()))?;
    escape_json_string(layout.name, &mut out)?;
    write!(out, ",\"mesh\":0}}],\"meshes\":[{{\"name\":")
        .map_err(|err| GltfError::Format(err.to_string()))?;
    escape_json_string(layout.name, &mut out)?;
    write!(
        out,
        ",\"primitives\":[{{\"attributes\":{{\"POSITION\":0,\"NORMAL\":1}},\"indices\":2,\"mode\":{PRIMITIVE_MODE_TRIANGLES}}}]}}],"
    )
    .map_err(|err| GltfError::Format(err.to_string()))?;
    write!(
        out,
        "\"accessors\":[{{\"bufferView\":0,\"componentType\":{COMPONENT_TYPE_FLOAT},\"count\":{},\"type\":\"VEC3\",\"min\":[{min_x},{min_y},{min_z}],\"max\":[{max_x},{max_y},{max_z}]}},{{\"bufferView\":1,\"componentType\":{COMPONENT_TYPE_FLOAT},\"count\":{},\"type\":\"VEC3\"}},{{\"bufferView\":2,\"componentType\":{COMPONENT_TYPE_UNSIGNED_INT},\"count\":{},\"type\":\"SCALAR\"}}],",
        layout.vertex_count, layout.vertex_count, layout.index_count
    )
    .map_err(|err| GltfError::Format(err.to_string()))?;
    let idx_offset = layout.pos_byte_len.saturating_add(layout.nrm_byte_len);
    write!(
        out,
        "\"bufferViews\":[{{\"buffer\":0,\"byteOffset\":0,\"byteLength\":{},\"target\":{TARGET_ARRAY_BUFFER}}},{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{},\"target\":{TARGET_ARRAY_BUFFER}}},{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{},\"target\":{TARGET_ELEMENT_ARRAY_BUFFER}}}],\"buffers\":[{{\"byteLength\":{}}}]}}",
        layout.pos_byte_len, layout.pos_byte_len, layout.nrm_byte_len, idx_offset, layout.idx_byte_len, layout.bin_raw_len
    )
    .map_err(|err| GltfError::Format(err.to_string()))?;
    Ok(out)
}
