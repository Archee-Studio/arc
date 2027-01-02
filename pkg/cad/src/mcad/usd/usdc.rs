use arc_kernel::geom::TopoId;
use arc_kernel::mesh::TriMesh;

use crate::mcad::glb::xform::IDENTITY_MAT4;
use crate::mcad::usd::{UsdDocument, UsdError, UsdMesh, UsdNode, UsdStageMeta, UsdUpAxis, finalize_stats};

const USDC_MAGIC: &[u8; 8] = b"PXR-USDC";
const HEADER_SIZE: usize = 88;
const MAX_DECOMPRESSED_BYTES: usize = 128 * 1024 * 1024;
const TYPE_INT: u8 = 3;
const TYPE_FLOAT: u8 = 8;
const TYPE_DOUBLE: u8 = 9;
const TYPE_TOKEN: u8 = 11;
const TYPE_VEC3F: u8 = 24;
const TYPE_VEC3D: u8 = 23;
const SPEC_PRIM: u32 = 6;

#[derive(Debug, Clone)]
pub struct UsdcSection {
    pub name: String,
    pub start: u64,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub struct UsdcHeader {
    pub version: [u8; 3],
    pub toc_offset: u64,
    pub sections: Vec<UsdcSection>,
}

fn read_u16_le(bytes: &[u8], off: usize) -> Result<u16, UsdError> {
    let end = off.checked_add(2).ok_or(UsdError::Overflow { context: "usdc u16" })?;
    let s = bytes.get(off..end).ok_or_else(|| UsdError::Invalid { reason: "truncated usdc u16".to_owned() })?;
    let arr: [u8; 2] = s
        .try_into()
        .map_err(|_err| UsdError::Invalid { reason: "truncated usdc u16".to_owned() })?;
    Ok(u16::from_le_bytes(arr))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Result<u32, UsdError> {
    let end = off.checked_add(4).ok_or(UsdError::Overflow { context: "usdc u32" })?;
    let s = bytes.get(off..end).ok_or_else(|| UsdError::Invalid { reason: "truncated usdc u32".to_owned() })?;
    let arr: [u8; 4] = s
        .try_into()
        .map_err(|_err| UsdError::Invalid { reason: "truncated usdc u32".to_owned() })?;
    Ok(u32::from_le_bytes(arr))
}

fn read_i32_le(bytes: &[u8], off: usize) -> Result<i32, UsdError> {
    let end = off.checked_add(4).ok_or(UsdError::Overflow { context: "usdc i32" })?;
    let s = bytes.get(off..end).ok_or_else(|| UsdError::Invalid { reason: "truncated usdc i32".to_owned() })?;
    let arr: [u8; 4] = s
        .try_into()
        .map_err(|_err| UsdError::Invalid { reason: "truncated usdc i32".to_owned() })?;
    Ok(i32::from_le_bytes(arr))
}

fn read_u64_le(bytes: &[u8], off: usize) -> Result<u64, UsdError> {
    let end = off.checked_add(8).ok_or(UsdError::Overflow { context: "usdc u64" })?;
    let s = bytes.get(off..end).ok_or_else(|| UsdError::Invalid { reason: "truncated usdc u64".to_owned() })?;
    let arr: [u8; 8] = s
        .try_into()
        .map_err(|_err| UsdError::Invalid { reason: "truncated usdc u64".to_owned() })?;
    Ok(u64::from_le_bytes(arr))
}

fn read_f32_le(bytes: &[u8], off: usize) -> Result<f32, UsdError> {
    Ok(f32::from_bits(read_u32_le(bytes, off)?))
}

fn read_f64_le(bytes: &[u8], off: usize) -> Result<f64, UsdError> {
    Ok(f64::from_bits(read_u64_le(bytes, off)?))
}

pub fn parse_usdc_header(bytes: &[u8]) -> Result<UsdcHeader, UsdError> {
    if bytes.len() < HEADER_SIZE || bytes.get(..8) != Some(USDC_MAGIC.as_slice()) {
        return Err(UsdError::Invalid { reason: "invalid PXR-USDC header magic or size".to_owned() });
    }
    let version = [
        bytes.get(8).copied().unwrap_or(0),
        bytes.get(9).copied().unwrap_or(0),
        bytes.get(10).copied().unwrap_or(0),
    ];
    let toc_offset = read_u64_le(bytes, 16)?;
    let toc_pos = usize::try_from(toc_offset).map_err(|_err| UsdError::Overflow { context: "usdc toc_offset" })?;
    let count = usize::try_from(read_u64_le(bytes, toc_pos)?)
        .map_err(|_err| UsdError::Overflow { context: "usdc section count" })?;
    let mut cur = toc_pos.checked_add(8).ok_or(UsdError::Overflow { context: "usdc toc entry" })?;
    let mut sections = Vec::with_capacity(count.min(64));
    for _ in 0..count {
        let name_end = cur.checked_add(16).ok_or(UsdError::Overflow { context: "usdc section name" })?;
        let name_bytes = bytes
            .get(cur..name_end)
            .ok_or_else(|| UsdError::Invalid { reason: "truncated usdc section table".to_owned() })?;
        let nul = name_bytes.iter().position(|&b| b == 0).unwrap_or(name_bytes.len());
        let name = std::str::from_utf8(name_bytes.get(..nul).unwrap_or(&[]))
            .map_err(|_err| UsdError::InvalidUtf8)?
            .to_owned();
        let start = read_u64_le(bytes, name_end)?;
        let size = read_u64_le(bytes, name_end.saturating_add(8))?;
        sections.push(UsdcSection { name, start, size });
        cur = name_end.saturating_add(16);
    }
    Ok(UsdcHeader { version, toc_offset, sections })
}

fn find_section<'a>(header: &'a UsdcHeader, name: &str) -> Option<&'a UsdcSection> {
    header.sections.iter().find(|s| s.name == name)
}

fn decompress_lz4_block(input: &[u8], max_out: usize) -> Result<Vec<u8>, UsdError> {
    let mut out = Vec::with_capacity(max_out.min(4096));
    let mut pos = 0_usize;
    while pos < input.len() {
        let token = input.get(pos).copied().unwrap_or(0);
        pos = pos.saturating_add(1);
        let mut lit_len = usize::from(token >> 4);
        if lit_len == 15 {
            loop {
                let extra = input
                    .get(pos)
                    .copied()
                    .ok_or_else(|| UsdError::Invalid { reason: "truncated lz4 literal length".to_owned() })?;
                pos = pos.saturating_add(1);
                lit_len = lit_len.saturating_add(usize::from(extra));
                if extra != 255 {
                    break;
                }
            }
        }
        let lit_end = pos.checked_add(lit_len).ok_or(UsdError::Overflow { context: "lz4 literal" })?;
        let lit = input
            .get(pos..lit_end)
            .ok_or_else(|| UsdError::Invalid { reason: "truncated lz4 literal bytes".to_owned() })?;
        if out.len().saturating_add(lit.len()) > max_out {
            return Err(UsdError::Invalid { reason: "lz4 output exceeds limit".to_owned() });
        }
        out.extend_from_slice(lit);
        pos = lit_end;
        if pos >= input.len() {
            break;
        }
        let offset = usize::from(read_u16_le(input, pos)?);
        pos = pos.saturating_add(2);
        if offset == 0 || offset > out.len() {
            return Err(UsdError::Invalid { reason: "invalid lz4 match offset".to_owned() });
        }
        let mut match_len = usize::from(token & 0x0f).saturating_add(4);
        if (token & 0x0f) == 15 {
            loop {
                let extra = input
                    .get(pos)
                    .copied()
                    .ok_or_else(|| UsdError::Invalid { reason: "truncated lz4 match length".to_owned() })?;
                pos = pos.saturating_add(1);
                match_len = match_len.saturating_add(usize::from(extra));
                if extra != 255 {
                    break;
                }
            }
        }
        if out.len().saturating_add(match_len) > max_out {
            return Err(UsdError::Invalid { reason: "lz4 match exceeds limit".to_owned() });
        }
        for _ in 0..match_len {
            let src_idx = out.len().saturating_sub(offset);
            let b = out.get(src_idx).copied().unwrap_or(0);
            out.push(b);
        }
    }
    Ok(out)
}

fn decompress_usd_lz4(input: &[u8], expected_len: usize) -> Result<Vec<u8>, UsdError> {
    if expected_len > MAX_DECOMPRESSED_BYTES {
        return Err(UsdError::Invalid { reason: "usdc payload exceeds safety limit".to_owned() });
    }
    let Some(&nchunks) = input.first() else {
        return Err(UsdError::Invalid { reason: "empty usdc compressed payload".to_owned() });
    };
    let rest = input.get(1..).unwrap_or(&[]);
    if nchunks == 0 {
        return decompress_lz4_block(rest, expected_len);
    }
    let mut out = Vec::with_capacity(expected_len);
    let mut pos = 0_usize;
    for _ in 0..usize::from(nchunks) {
        let comp_len = usize::try_from(read_i32_le(rest, pos)?)
            .map_err(|_err| UsdError::Invalid { reason: "negative lz4 chunk size".to_owned() })?;
        pos = pos.saturating_add(4);
        let end = pos.checked_add(comp_len).ok_or(UsdError::Overflow { context: "lz4 chunk" })?;
        let chunk = rest
            .get(pos..end)
            .ok_or_else(|| UsdError::Invalid { reason: "truncated lz4 chunk".to_owned() })?;
        let rem = expected_len.saturating_sub(out.len());
        let decoded = decompress_lz4_block(chunk, rem)?;
        out.extend_from_slice(&decoded);
        pos = end;
    }
    Ok(out)
}

fn decode_usd_ints(encoded: &[u8], count: usize) -> Result<Vec<i32>, UsdError> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let common = read_i32_le(encoded, 0)?;
    let num_code_bytes = count.saturating_add(3) / 4;
    let codes_start = 4_usize;
    let codes_end = codes_start.checked_add(num_code_bytes).ok_or(UsdError::Overflow { context: "usd int codes" })?;
    let mut val_pos = codes_end;
    let mut out = Vec::with_capacity(count);
    let mut prev = 0_i32;
    for i in 0..count {
        let byte = encoded.get(codes_start.saturating_add(i / 4)).copied().unwrap_or(0);
        let code = (byte >> ((i % 4) * 2)) & 0b11;
        let delta = match code {
            0 => common,
            1 => {
                let raw = encoded
                    .get(val_pos)
                    .copied()
                    .ok_or_else(|| UsdError::Invalid { reason: "truncated usd int8 delta".to_owned() })?;
                val_pos = val_pos.saturating_add(1);
                i32::from(i8::from_ne_bytes([raw]))
            }
            2 => {
                let raw = read_u16_le(encoded, val_pos)?;
                val_pos = val_pos.saturating_add(2);
                i32::from(i16::from_le_bytes(raw.to_le_bytes()))
            }
            _ => {
                let raw = read_i32_le(encoded, val_pos)?;
                val_pos = val_pos.saturating_add(4);
                raw
            }
        };
        prev = prev.wrapping_add(delta);
        out.push(prev);
    }
    Ok(out)
}

fn decode_tokens(bytes: &[u8], sec: &UsdcSection, version: [u8; 3]) -> Result<Vec<String>, UsdError> {
    let start = usize::try_from(sec.start).map_err(|_err| UsdError::Overflow { context: "tokens start" })?;
    let size = usize::try_from(sec.size).map_err(|_err| UsdError::Overflow { context: "tokens size" })?;
    let data = bytes
        .get(start..start.saturating_add(size))
        .ok_or_else(|| UsdError::Invalid { reason: "truncated TOKENS section".to_owned() })?;
    let count = usize::try_from(read_u64_le(data, 0)?).map_err(|_err| UsdError::Overflow { context: "tokens count" })?;
    let raw = if version[0] == 0 && version[1] < 4 {
        data.get(8..).unwrap_or(&[]).to_vec()
    } else {
        let uncomp = usize::try_from(read_u64_le(data, 8)?)
            .map_err(|_err| UsdError::Overflow { context: "tokens uncompressed size" })?;
        let comp = usize::try_from(read_u64_le(data, 16)?)
            .map_err(|_err| UsdError::Overflow { context: "tokens compressed size" })?;
        let payload = data
            .get(24..24_usize.saturating_add(comp))
            .ok_or_else(|| UsdError::Invalid { reason: "truncated compressed TOKENS".to_owned() })?;
        decompress_usd_lz4(payload, uncomp)?
    };
    let mut out = Vec::with_capacity(count.min(4096));
    for part in raw.split(|&b| b == 0) {
        if out.len() == count {
            break;
        }
        let tok = std::str::from_utf8(part).map_err(|_err| UsdError::InvalidUtf8)?;
        out.push(tok.to_owned());
    }
    Ok(out)
}

fn decode_int_array(bytes: &[u8], off: usize, count: usize) -> Result<(Vec<i32>, usize), UsdError> {
    let comp_size = usize::try_from(read_u64_le(bytes, off)?)
        .map_err(|_err| UsdError::Overflow { context: "compressed int array size" })?;
    let payload_start = off.saturating_add(8);
    let payload_end = payload_start.checked_add(comp_size).ok_or(UsdError::Overflow { context: "compressed int array end" })?;
    let payload = bytes
        .get(payload_start..payload_end)
        .ok_or_else(|| UsdError::Invalid { reason: "truncated compressed int array".to_owned() })?;
    let workspace_size = count.saturating_mul(4).saturating_add((count.saturating_add(3)) / 4).saturating_add(4);
    let encoded = decompress_usd_lz4(payload, workspace_size)?;
    let ints = decode_usd_ints(&encoded, count)?;
    Ok((ints, payload_end))
}

#[derive(Clone, Copy)]
struct ValueRep {
    raw: u64,
}

impl ValueRep {
    fn payload(self) -> u64 {
        self.raw & 0x0000_FFFF_FFFF_FFFF
    }

    fn type_enum(self) -> u8 {
        let shifted = (self.raw >> 48) & 0xFF;
        u8::try_from(shifted).unwrap_or(0)
    }

    fn is_array(self) -> bool {
        (self.raw & (1_u64 << 63)) != 0
    }

    fn is_inlined(self) -> bool {
        (self.raw & (1_u64 << 62)) != 0
    }

    fn is_compressed(self) -> bool {
        (self.raw & (1_u64 << 61)) != 0
    }
}

fn read_vec3f_array(bytes: &[u8], rep: ValueRep) -> Result<Vec<[f64; 3]>, UsdError> {
    let off = usize::try_from(rep.payload()).map_err(|_err| UsdError::Overflow { context: "vec3f offset" })?;
    let count = usize::try_from(read_u64_le(bytes, off)?)
        .map_err(|_err| UsdError::Overflow { context: "vec3f count" })?;
    let data_off = off.saturating_add(8);
    let mut out = Vec::with_capacity(count.min(65536));
    if rep.type_enum() == TYPE_VEC3F {
        for i in 0..count {
            let p = data_off.saturating_add(i.saturating_mul(12));
            out.push([
                f64::from(read_f32_le(bytes, p)?),
                f64::from(read_f32_le(bytes, p.saturating_add(4))?),
                f64::from(read_f32_le(bytes, p.saturating_add(8))?),
            ]);
        }
    } else if rep.type_enum() == TYPE_VEC3D {
        for i in 0..count {
            let p = data_off.saturating_add(i.saturating_mul(24));
            out.push([
                read_f64_le(bytes, p)?,
                read_f64_le(bytes, p.saturating_add(8))?,
                read_f64_le(bytes, p.saturating_add(16))?,
            ]);
        }
    }
    Ok(out)
}

fn read_i32_array(bytes: &[u8], rep: ValueRep) -> Result<Vec<usize>, UsdError> {
    let off = usize::try_from(rep.payload()).map_err(|_err| UsdError::Overflow { context: "i32 array offset" })?;
    let count = usize::try_from(read_u64_le(bytes, off)?)
        .map_err(|_err| UsdError::Overflow { context: "i32 array count" })?;
    let data_off = off.saturating_add(8);
    let ints = if rep.is_compressed() {
        decode_int_array(bytes, data_off, count)?.0
    } else {
        let mut raw = Vec::with_capacity(count.min(65536));
        for i in 0..count {
            raw.push(read_i32_le(bytes, data_off.saturating_add(i.saturating_mul(4)))?);
        }
        raw
    };
    let mut out = Vec::with_capacity(ints.len());
    for v in ints {
        out.push(usize::try_from(v).map_err(|_err| UsdError::Invalid {
            reason: format!("negative face index or count {v} in usdc"),
        })?);
    }
    Ok(out)
}

fn read_double_scalar(bytes: &[u8], rep: ValueRep) -> Result<Option<f64>, UsdError> {
    if rep.type_enum() == TYPE_DOUBLE {
        if rep.is_inlined() {
            let bits = u32::try_from(rep.payload() & 0xFFFF_FFFF).unwrap_or(0);
            return Ok(Some(f64::from(f32::from_bits(bits))));
        }
        let off = usize::try_from(rep.payload()).map_err(|_err| UsdError::Overflow { context: "double offset" })?;
        return Ok(Some(read_f64_le(bytes, off)?));
    }
    if rep.type_enum() == TYPE_FLOAT && rep.is_inlined() {
        let bits = u32::try_from(rep.payload() & 0xFFFF_FFFF).unwrap_or(0);
        return Ok(Some(f64::from(f32::from_bits(bits))));
    }
    Ok(None)
}

fn read_token_scalar(tokens: &[String], rep: ValueRep) -> Option<&str> {
    if rep.type_enum() == TYPE_TOKEN && rep.is_inlined() {
        let idx = usize::try_from(rep.payload()).ok()?;
        return tokens.get(idx).map(String::as_str);
    }
    None
}

fn decode_fields(bytes: &[u8], sec: &UsdcSection) -> Result<Vec<(usize, ValueRep)>, UsdError> {
    let start = usize::try_from(sec.start).map_err(|_err| UsdError::Overflow { context: "fields start" })?;
    let count = usize::try_from(read_u64_le(bytes, start)?)
        .map_err(|_err| UsdError::Overflow { context: "fields count" })?;
    let (tok_indices, next) = decode_int_array(bytes, start.saturating_add(8), count)?;
    let reps_comp_size = usize::try_from(read_u64_le(bytes, next)?)
        .map_err(|_err| UsdError::Overflow { context: "field reps size" })?;
    let reps_start = next.saturating_add(8);
    let reps_bytes = bytes
        .get(reps_start..reps_start.saturating_add(reps_comp_size))
        .ok_or_else(|| UsdError::Invalid { reason: "truncated compressed FIELDS reps".to_owned() })?;
    let reps_raw = decompress_usd_lz4(reps_bytes, count.saturating_mul(8))?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let ti = usize::try_from(tok_indices.get(i).copied().unwrap_or(0)).unwrap_or(0);
        let rep = ValueRep { raw: read_u64_le(&reps_raw, i.saturating_mul(8))? };
        out.push((ti, rep));
    }
    Ok(out)
}

fn decode_fieldsets(bytes: &[u8], sec: &UsdcSection) -> Result<Vec<i32>, UsdError> {
    let start = usize::try_from(sec.start).map_err(|_err| UsdError::Overflow { context: "fieldsets start" })?;
    let count = usize::try_from(read_u64_le(bytes, start)?)
        .map_err(|_err| UsdError::Overflow { context: "fieldsets count" })?;
    Ok(decode_int_array(bytes, start.saturating_add(8), count)?.0)
}

fn decode_paths(bytes: &[u8], sec: &UsdcSection, tokens: &[String]) -> Result<Vec<String>, UsdError> {
    let start = usize::try_from(sec.start).map_err(|_err| UsdError::Overflow { context: "paths start" })?;
    let num_paths = usize::try_from(read_u64_le(bytes, start)?)
        .map_err(|_err| UsdError::Overflow { context: "paths count" })?;
    let num_encoded = usize::try_from(read_u64_le(bytes, start.saturating_add(8))?)
        .map_err(|_err| UsdError::Overflow { context: "encoded paths count" })?;
    let (path_indices, next) = decode_int_array(bytes, start.saturating_add(16), num_encoded)?;
    let (elem_tokens, _) = decode_int_array(bytes, next, num_encoded)?;
    let mut paths = vec![String::new(); num_paths];
    for i in 0..num_encoded {
        let pi = usize::try_from(path_indices.get(i).copied().unwrap_or(0)).unwrap_or(0);
        let et = elem_tokens.get(i).copied().unwrap_or(0);
        let abs = et.unsigned_abs();
        let tok = usize::try_from(abs)
            .ok()
            .and_then(|idx| tokens.get(idx))
            .map_or("", String::as_str);
        if let Some(slot) = paths.get_mut(pi) {
            if tok.is_empty() {
                *slot = "/".to_owned();
            } else if et < 0 {
                *slot = format!(".{tok}");
            } else {
                *slot = format!("/{tok}");
            }
        }
    }
    Ok(paths)
}

fn decode_specs(bytes: &[u8], sec: &UsdcSection) -> Result<Vec<(usize, usize, u32)>, UsdError> {
    let start = usize::try_from(sec.start).map_err(|_err| UsdError::Overflow { context: "specs start" })?;
    let count = usize::try_from(read_u64_le(bytes, start)?)
        .map_err(|_err| UsdError::Overflow { context: "specs count" })?;
    let (path_idxs, next1) = decode_int_array(bytes, start.saturating_add(8), count)?;
    let (fs_idxs, next2) = decode_int_array(bytes, next1, count)?;
    let (types, _) = decode_int_array(bytes, next2, count)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let pi = usize::try_from(path_idxs.get(i).copied().unwrap_or(0)).unwrap_or(0);
        let fi = usize::try_from(fs_idxs.get(i).copied().unwrap_or(0)).unwrap_or(0);
        let ty = u32::try_from(types.get(i).copied().unwrap_or(0)).unwrap_or(0);
        out.push((pi, fi, ty));
    }
    Ok(out)
}

fn fieldset_entries(fieldsets: &[i32], start: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut cur = start;
    while let Some(&raw) = fieldsets.get(cur) {
        if raw == -1 {
            break;
        }
        if let Ok(idx) = usize::try_from(raw) {
            out.push(idx);
        }
        cur = cur.saturating_add(1);
    }
    out
}

pub fn read_usdc(bytes: &[u8]) -> Result<UsdDocument, UsdError> {
    let header = parse_usdc_header(bytes)?;
    let tokens_sec = find_section(&header, "TOKENS")
        .ok_or_else(|| UsdError::Invalid { reason: "usdc missing TOKENS section".to_owned() })?;
    let fields_sec = find_section(&header, "FIELDS")
        .ok_or_else(|| UsdError::Invalid { reason: "usdc missing FIELDS section".to_owned() })?;
    let fieldsets_sec = find_section(&header, "FIELDSETS")
        .ok_or_else(|| UsdError::Invalid { reason: "usdc missing FIELDSETS section".to_owned() })?;
    let paths_sec = find_section(&header, "PATHS")
        .ok_or_else(|| UsdError::Invalid { reason: "usdc missing PATHS section".to_owned() })?;
    let specs_sec = find_section(&header, "SPECS")
        .ok_or_else(|| UsdError::Invalid { reason: "usdc missing SPECS section".to_owned() })?;

    let tokens = decode_tokens(bytes, tokens_sec, header.version)?;
    let fields = decode_fields(bytes, fields_sec)?;
    let fieldsets = decode_fieldsets(bytes, fieldsets_sec)?;
    let paths = decode_paths(bytes, paths_sec, &tokens)?;
    let specs = decode_specs(bytes, specs_sec)?;

    let mut meta = UsdStageMeta::default();
    let mut nodes = Vec::new();
    let mut meshes = Vec::new();
    let mut cur_points: Option<Vec<[f64; 3]>> = None;
    let mut cur_counts: Option<Vec<usize>> = None;
    let mut cur_indices: Option<Vec<usize>> = None;
    let mut cur_mesh_name: Option<String> = None;

    let flush_mesh = |name: &mut Option<String>,
                      pts: &mut Option<Vec<[f64; 3]>>,
                      cnts: &mut Option<Vec<usize>>,
                      idxs: &mut Option<Vec<usize>>,
                      out: &mut Vec<UsdMesh>|
     -> Result<(), UsdError> {
        let (Some(n), Some(p), Some(c), Some(ix)) = (name.take(), pts.take(), cnts.take(), idxs.take()) else {
            return Ok(());
        };
        let path = format!("/{n}");
        let topo = TopoId::derive("arc.usdc.mesh", "prim", &path)
            .map_err(|err| UsdError::Invalid { reason: err.to_string() })?;
        let mut tri_indices = Vec::new();
        let mut topo_tags = Vec::new();
        let mut cursor = 0_usize;
        for fv in c {
            let end = cursor.saturating_add(fv);
            if fv >= 3
                && let Some(slice) = ix.get(cursor..end)
                && let Some(&i0) = slice.first()
            {
                for k in 1..fv - 1 {
                    if let (Some(&i1), Some(&i2)) = (slice.get(k), slice.get(k + 1))
                        && i0 < p.len()
                        && i1 < p.len()
                        && i2 < p.len()
                    {
                        tri_indices.push([
                            u32::try_from(i0).map_err(|_err| UsdError::Overflow { context: "usdc idx" })?,
                            u32::try_from(i1).map_err(|_err| UsdError::Overflow { context: "usdc idx" })?,
                            u32::try_from(i2).map_err(|_err| UsdError::Overflow { context: "usdc idx" })?,
                        ]);
                        topo_tags.push(topo);
                    }
                }
            }
            cursor = end;
        }
        if !tri_indices.is_empty() {
            let mesh = TriMesh {
                xs: p.iter().map(|v| v[0]).collect(),
                ys: p.iter().map(|v| v[1]).collect(),
                zs: p.iter().map(|v| v[2]).collect(),
                indices: tri_indices,
                topo_tags,
            };
            out.push(UsdMesh {
                name: n,
                path,
                mesh,
                normals: None,
                display_color: None,
                world_matrix: IDENTITY_MAT4,
            });
        }
        Ok(())
    };

    for (pi, fi, spec_ty) in specs {
        let path = paths.get(pi).map_or("", String::as_str);
        let f_ids = fieldset_entries(&fieldsets, fi);
        if path == "/" {
            for f_id in f_ids {
                if let Some(&(ti, rep)) = fields.get(f_id) {
                    let key = tokens.get(ti).map_or("", String::as_str);
                    if key == "metersPerUnit"
                        && let Some(v) = read_double_scalar(bytes, rep)?
                        && v.is_finite()
                        && v > 0.0
                    {
                        meta.meters_per_unit = v;
                    } else if key == "upAxis"
                        && let Some(ax) = read_token_scalar(&tokens, rep).and_then(UsdUpAxis::parse)
                    {
                        meta.up_axis = ax;
                    } else if key == "defaultPrim"
                        && let Some(dp) = read_token_scalar(&tokens, rep)
                    {
                        meta.default_prim = dp.to_owned();
                    }
                }
            }
            continue;
        }
        if spec_ty == SPEC_PRIM {
            flush_mesh(&mut cur_mesh_name, &mut cur_points, &mut cur_counts, &mut cur_indices, &mut meshes)?;
            let mut kind = String::new();
            for f_id in f_ids {
                if let Some(&(ti, rep)) = fields.get(f_id)
                    && tokens.get(ti).map(String::as_str) == Some("typeName")
                    && let Some(tn) = read_token_scalar(&tokens, rep)
                {
                    kind = tn.to_owned();
                }
            }
            let name = path.trim_start_matches('/').to_owned();
            nodes.push(UsdNode {
                path: path.to_owned(),
                name: name.clone(),
                kind: kind.clone(),
                parent: None,
                local_matrix: IDENTITY_MAT4,
                world_matrix: IDENTITY_MAT4,
            });
            if kind == "Mesh" {
                cur_mesh_name = Some(name);
            }
            continue;
        }
        for f_id in f_ids {
            let Some(&(ti, rep)) = fields.get(f_id) else {
                continue;
            };
            if tokens.get(ti).map(String::as_str) != Some("default") {
                continue;
            }
            if path == ".points" || path.ends_with(".points") {
                if rep.is_array() {
                    cur_points = Some(read_vec3f_array(bytes, rep)?);
                }
            } else if (path == ".faceVertexCounts" || path.ends_with(".faceVertexCounts"))
                && rep.is_array()
                && rep.type_enum() == TYPE_INT
            {
                cur_counts = Some(read_i32_array(bytes, rep)?);
            } else if (path == ".faceVertexIndices" || path.ends_with(".faceVertexIndices"))
                && rep.is_array()
                && rep.type_enum() == TYPE_INT
            {
                cur_indices = Some(read_i32_array(bytes, rep)?);
            }
        }
    }
    flush_mesh(&mut cur_mesh_name, &mut cur_points, &mut cur_counts, &mut cur_indices, &mut meshes)?;

    if meshes.is_empty() {
        return Err(UsdError::EmptyGeometry);
    }
    let (bounds, total_triangles, total_vertices, total_volume) = finalize_stats(&meshes);
    Ok(UsdDocument {
        format: "usdc",
        version: format!("{}.{}.{}", header.version[0], header.version[1], header.version[2]),
        meta,
        nodes,
        meshes,
        bounds,
        total_triangles,
        total_vertices,
        total_volume,
    })
}
