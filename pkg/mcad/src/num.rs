use std::fmt::Write;

use arc_geom::TopoId;
use arc_mesh::TriMesh;

use crate::error::{GltfError, StepError};

#[must_use]
pub fn normalize_f32(value: f32) -> f32 {
    if value == 0.0 {
        0.0
    } else {
        value
    }
}

#[must_use]
pub fn normalize_f64_zero(value: f64) -> f64 {
    if value == 0.0 {
        0.0
    } else {
        value
    }
}

pub fn normalize_f64(value: f64, context: &'static str) -> Result<f64, StepError> {
    if !value.is_finite() {
        return Err(StepError::NonFiniteValue { context });
    }
    Ok(normalize_f64_zero(value))
}

pub(crate) fn finite_f64(value: f64) -> Result<f64, GltfError> {
    if !value.is_finite() {
        return Err(GltfError::NonFiniteCoordinate { value });
    }
    Ok(normalize_f64_zero(value))
}

pub fn f64_to_f32_finite(value: f64) -> Result<f32, GltfError> {
    if !value.is_finite() {
        return Err(GltfError::NonFiniteCoordinate { value });
    }
    let bits = value.to_bits();
    let sign = bits >> 63;
    let exp_bits = (bits >> 52) & 0x7FF;
    let frac = bits & 0x000F_FFFF_FFFF_FFFF;

    if exp_bits == 0 {
        return Ok(0.0_f32);
    }

    let exp_raw = i32::try_from(exp_bits)
        .ok()
        .ok_or(GltfError::IntegerOverflow { field: "f64 exponent" })?;
    let exp = exp_raw - 1023;
    if exp > 127 {
        return Err(GltfError::FloatOverflow { value });
    }

    let sign32 = u32::try_from(sign << 31)
        .ok()
        .ok_or(GltfError::IntegerOverflow { field: "f32 sign" })?;

    if exp >= -126 {
        let mut exp32 = u32::try_from(exp + 127)
            .ok()
            .ok_or(GltfError::IntegerOverflow { field: "f32 exponent" })?;
        let mant_raw = frac >> 29;
        let rem = frac & 0x1FFF_FFFF;
        let half = 1_u64 << 28;
        let round_up = rem > half || (rem == half && (mant_raw & 1) == 1);
        let mut mant32 = u32::try_from(mant_raw)
            .ok()
            .ok_or(GltfError::IntegerOverflow { field: "f32 mantissa" })?;
        mant32 = mant32
            .checked_add(u32::from(round_up))
            .ok_or(GltfError::IntegerOverflow { field: "f32 mantissa" })?;
        if mant32 == (1_u32 << 23) {
            mant32 = 0;
            exp32 = exp32
                .checked_add(1)
                .ok_or(GltfError::IntegerOverflow { field: "f32 exponent" })?;
            if exp32 >= 255 {
                return Err(GltfError::FloatOverflow { value });
            }
        }
        return Ok(normalize_f32(f32::from_bits(sign32 | (exp32 << 23) | mant32)));
    }

    if exp < -150 {
        return Ok(0.0_f32);
    }

    let sig = (1_u64 << 52) | frac;
    let shift_i32 = -126 - exp + 29;
    let shift = u32::try_from(shift_i32)
        .ok()
        .ok_or(GltfError::IntegerOverflow { field: "f32 subnormal shift" })?;
    let mant_raw = sig >> shift;
    let rem_mask = (1_u64 << shift) - 1;
    let rem = sig & rem_mask;
    let half = 1_u64 << (shift - 1);
    let round_up = rem > half || (rem == half && (mant_raw & 1) == 1);
    let mut mant32 = u32::try_from(mant_raw)
        .ok()
        .ok_or(GltfError::IntegerOverflow { field: "f32 subnormal mantissa" })?;
    mant32 = mant32
        .checked_add(u32::from(round_up))
        .ok_or(GltfError::IntegerOverflow { field: "f32 subnormal mantissa" })?;
    if mant32 == 0 {
        return Ok(0.0_f32);
    }
    Ok(normalize_f32(f32::from_bits(sign32 | mant32)))
}

pub(crate) fn format_real_step(value: f64, context: &'static str) -> Result<String, StepError> {
    let v = normalize_f64(value, context)?;
    let mut s = format!("{v:.9}");
    while s.contains('.') && s.ends_with('0') {
        let _ = s.pop();
    }
    if !s.contains('.') {
        s.push('.');
    }
    Ok(s)
}

pub(crate) fn format_real_plain(value: f64, context: &'static str) -> Result<String, StepError> {
    let v = normalize_f64(value, context)?;
    let mut s = format!("{v:.12}");
    if s.contains('.') {
        while s.ends_with('0') {
            let _ = s.pop();
        }
        if s.ends_with('.') {
            let _ = s.pop();
        }
    }
    if s == "-0" {
        return Ok("0".to_owned());
    }
    Ok(s)
}

pub(crate) fn format_real_iges(value: f64, context: &'static str) -> Result<String, StepError> {
    let v = normalize_f64(value, context)?;
    let mut s = format!("{v:.9}");
    if s.contains('.') {
        while s.ends_with('0') {
            let _ = s.pop();
        }
        if s.ends_with('.') {
            let _ = s.pop();
        }
    }
    if s == "-0" {
        return Ok("0".to_owned());
    }
    Ok(s)
}

pub(crate) fn parse_finite_f64(token: &str, context: &'static str) -> Result<f64, StepError> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return Err(StepError::NonFiniteValue { context });
    }
    let normalized = trimmed.replace('D', "E").replace('d', "e");
    let parsed = normalized
        .parse::<f64>()
        .map_err(|err| StepError::MalformedStep { reason: format!("{context}: {err}") })?;
    normalize_f64(parsed, context)
}

pub(crate) fn parse_topo_hex(hex: &str) -> Option<TopoId> {
    if hex.len() != 64 {
        return None;
    }
    let mut bytes = [0u8; 32];
    let raw = hex.as_bytes();
    for (i, slot) in bytes.iter_mut().enumerate() {
        let hi_idx = i.checked_mul(2)?;
        let lo_idx = hi_idx.checked_add(1)?;
        let hi = hex_nibble(*raw.get(hi_idx)?)?;
        let lo = hex_nibble(*raw.get(lo_idx)?)?;
        *slot = (hi << 4) | lo;
    }
    Some(TopoId::from_bytes(bytes))
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub(crate) fn validate_name(name: &str) -> Result<(), GltfError> {
    if name.is_empty() {
        return Err(GltfError::InvalidName { reason: "name must not be empty" });
    }
    if name.chars().any(char::is_control) {
        return Err(GltfError::InvalidName { reason: "name must not contain control characters" });
    }
    Ok(())
}

pub(crate) fn escape_json_string(input: &str, out: &mut String) -> Result<(), GltfError> {
    out.push('"');
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let code = u32::from(c);
                write!(out, "\\u{code:04x}").map_err(|err| GltfError::Format(err.to_string()))?;
            }
            c => out.push(c),
        }
    }
    out.push('"');
    Ok(())
}

pub(crate) fn read_magic4(bytes: &[u8], offset: usize) -> Result<[u8; 4], GltfError> {
    let end = offset
        .checked_add(4)
        .ok_or(GltfError::IntegerOverflow { field: "read_magic4 offset" })?;
    let slice = bytes
        .get(offset..end)
        .ok_or(GltfError::GlbTruncated { expected: end, actual: bytes.len() })?;
    let (Some(&b0), Some(&b1), Some(&b2), Some(&b3)) =
        (slice.first(), slice.get(1), slice.get(2), slice.get(3))
    else {
        return Err(GltfError::GlbTruncated { expected: end, actual: bytes.len() });
    };
    Ok([b0, b1, b2, b3])
}

pub(crate) fn read_u32_le(bytes: &[u8], offset: usize) -> Result<u32, GltfError> {
    Ok(u32::from_le_bytes(read_magic4(bytes, offset)?))
}

pub fn mesh_blake3_digest(mesh: &TriMesh) -> Result<String, StepError> {
    mesh.validate_buffers()?;
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"arc.step.mesh.0.1.0");
    let v_count = u64::try_from(mesh.vertex_count())
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    hasher.update(&v_count.to_le_bytes());
    for ((&x, &y), &z) in mesh.xs.iter().zip(mesh.ys.iter()).zip(mesh.zs.iter()) {
        let nx = normalize_f64(x, "digest.x")?;
        let ny = normalize_f64(y, "digest.y")?;
        let nz = normalize_f64(z, "digest.z")?;
        hasher.update(&nx.to_le_bytes());
        hasher.update(&ny.to_le_bytes());
        hasher.update(&nz.to_le_bytes());
    }
    let t_count = u64::try_from(mesh.triangle_count())
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    hasher.update(&t_count.to_le_bytes());
    for tri in &mesh.indices {
        hasher.update(&tri[0].to_le_bytes());
        hasher.update(&tri[1].to_le_bytes());
        hasher.update(&tri[2].to_le_bytes());
    }
    Ok(hasher.finalize().to_hex().to_string())
}

pub fn mesh_blake3_geometry_digest(mesh: &TriMesh) -> Result<String, StepError> {
    mesh.validate_buffers()?;
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"arc.step.3mf.0.1.0");
    let v_count = u64::try_from(mesh.vertex_count())
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    hasher.update(&v_count.to_le_bytes());
    for ((&x, &y), &z) in mesh.xs.iter().zip(mesh.ys.iter()).zip(mesh.zs.iter()) {
        let nx = format_real_plain(x, "3mf.digest.x")?;
        let ny = format_real_plain(y, "3mf.digest.y")?;
        let nz = format_real_plain(z, "3mf.digest.z")?;
        hasher.update(nx.as_bytes());
        hasher.update(b",");
        hasher.update(ny.as_bytes());
        hasher.update(b",");
        hasher.update(nz.as_bytes());
        hasher.update(b";");
    }
    let t_count = u64::try_from(mesh.triangle_count())
        .map_err(|err| StepError::MalformedThreeMf { reason: err.to_string() })?;
    hasher.update(&t_count.to_le_bytes());
    for tri in &mesh.indices {
        hasher.update(&tri[0].to_le_bytes());
        hasher.update(&tri[1].to_le_bytes());
        hasher.update(&tri[2].to_le_bytes());
    }
    Ok(hasher.finalize().to_hex().to_string())
}
