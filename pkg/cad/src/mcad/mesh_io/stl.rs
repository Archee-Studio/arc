use arc_kernel::geom::Vec3;
use arc_kernel::mesh::TriMesh;

use crate::mcad::error::GltfError;
use crate::mcad::num::{f64_to_f32_finite, validate_name};
use crate::mcad::GENERATOR;

pub const STL_HEADER_SIZE: usize = 80;
pub const STL_TRIANGLE_BYTES: usize = 50;

pub fn encode_stl_binary(name: &str, mesh: &TriMesh) -> Result<Vec<u8>, GltfError> {
    validate_name(name)?;
    mesh.validate_buffers()?;
    let tri_count = mesh.triangle_count();
    if tri_count == 0 {
        return Err(GltfError::EmptyMesh);
    }
    let tri_count_u32 = u32::try_from(tri_count)
        .ok()
        .ok_or(GltfError::IntegerOverflow { field: "stl triangle count" })?;
    let body_bytes = tri_count
        .checked_mul(STL_TRIANGLE_BYTES)
        .ok_or(GltfError::IntegerOverflow { field: "stl body byte length" })?;
    let header_and_count = STL_HEADER_SIZE
        .checked_add(4)
        .ok_or(GltfError::IntegerOverflow { field: "stl header byte length" })?;
    let total_bytes = header_and_count
        .checked_add(body_bytes)
        .ok_or(GltfError::IntegerOverflow { field: "stl total byte length" })?;

    let mut out = Vec::with_capacity(total_bytes);
    write_stl_header(name, &mut out);
    out.extend_from_slice(&tri_count_u32.to_le_bytes());

    for ti in 0..tri_count {
        let ([a, b, c], _topo) = mesh.triangle(ti)?;
        let n = outward_unit_normal(a, b, c)?;
        push_vec3_f32(n, &mut out)?;
        push_vec3_f32(a, &mut out)?;
        push_vec3_f32(b, &mut out)?;
        push_vec3_f32(c, &mut out)?;
        out.extend_from_slice(&0_u16.to_le_bytes());
    }

    Ok(out)
}

fn write_stl_header(name: &str, out: &mut Vec<u8>) {
    let mut header = [0_u8; STL_HEADER_SIZE];
    let prefix = GENERATOR.as_bytes();
    let sep = b" ";
    let mut cursor = 0_usize;

    for byte in prefix.iter().copied() {
        if let Some(slot) = header.get_mut(cursor) {
            *slot = byte;
            cursor += 1;
        }
    }
    for byte in sep.iter().copied() {
        if let Some(slot) = header.get_mut(cursor) {
            *slot = byte;
            cursor += 1;
        }
    }
    for ch in name.chars() {
        let mut encoded = [0_u8; 4];
        let bytes = ch.encode_utf8(&mut encoded).as_bytes();
        let next = match cursor.checked_add(bytes.len()) {
            Some(v) if v <= STL_HEADER_SIZE => v,
            _ => break,
        };
        for byte in bytes.iter().copied() {
            if let Some(slot) = header.get_mut(cursor) {
                *slot = byte;
                cursor += 1;
            }
        }
        if cursor != next {
            break;
        }
    }
    out.extend_from_slice(&header);
}

fn outward_unit_normal(a: Vec3, b: Vec3, c: Vec3) -> Result<Vec3, GltfError> {
    let e1 = b - a;
    let e2 = c - a;
    let cross = e1.cross(e2);
    if !cross.is_finite() {
        return Err(GltfError::NonFiniteCoordinate { value: cross.x });
    }
    let len = cross.norm();
    if !len.is_finite() {
        return Err(GltfError::NonFiniteCoordinate { value: len });
    }
    if len == 0.0 {
        return Ok(Vec3::ZERO);
    }
    let unit = cross.scale(1.0 / len);
    if !unit.is_finite() {
        return Err(GltfError::NonFiniteCoordinate { value: unit.x });
    }
    Ok(unit)
}

fn push_vec3_f32(v: Vec3, out: &mut Vec<u8>) -> Result<(), GltfError> {
    let x = f64_to_f32_finite(v.x)?;
    let y = f64_to_f32_finite(v.y)?;
    let z = f64_to_f32_finite(v.z)?;
    out.extend_from_slice(&x.to_le_bytes());
    out.extend_from_slice(&y.to_le_bytes());
    out.extend_from_slice(&z.to_le_bytes());
    Ok(())
}
