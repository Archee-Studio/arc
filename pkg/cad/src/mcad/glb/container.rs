use arc_sys::io::json::{parse_json, JsonVal};

use crate::mcad::error::GltfError;
use crate::mcad::glb::codec::{
    GLB_CHUNK_BIN, GLB_CHUNK_HEADER_SIZE, GLB_CHUNK_JSON, GLB_HEADER_SIZE, GLB_MAGIC, GLB_VERSION,
};
use crate::mcad::num::{read_magic4, read_u32_le};

const BASE64_TABLE: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn encode_base64(input: &[u8]) -> String {
    let cap = input.len().div_ceil(3).saturating_mul(4);
    let mut out = String::with_capacity(cap);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk.first().copied().unwrap_or(0));
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        let idx0 = usize::try_from((triple >> 18) & 0x3F).unwrap_or(0);
        let idx1 = usize::try_from((triple >> 12) & 0x3F).unwrap_or(0);
        let idx2 = usize::try_from((triple >> 6) & 0x3F).unwrap_or(0);
        let idx3 = usize::try_from(triple & 0x3F).unwrap_or(0);
        if let Some(&c) = BASE64_TABLE.get(idx0) {
            out.push(char::from(c));
        }
        if let Some(&c) = BASE64_TABLE.get(idx1) {
            out.push(char::from(c));
        }
        if chunk.len() > 1 {
            if let Some(&c) = BASE64_TABLE.get(idx2) {
                out.push(char::from(c));
            }
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            if let Some(&c) = BASE64_TABLE.get(idx3) {
                out.push(char::from(c));
            }
        } else {
            out.push('=');
        }
    }
    out
}

pub(crate) fn decode_base64(input: &str) -> Result<Vec<u8>, GltfError> {
    let mut out = Vec::with_capacity(input.len().saturating_mul(3) / 4);
    let mut buf = [0_u8; 4];
    let mut count = 0_usize;
    let mut padded = false;
    for b in input.bytes() {
        if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
            continue;
        }
        if b == b'=' {
            padded = true;
            break;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => {
                return Err(GltfError::Format(format!(
                    "invalid base64 byte 0x{b:02X}"
                )));
            }
        };
        if let Some(slot) = buf.get_mut(count) {
            *slot = val;
        }
        count += 1;
        if count == 4 {
            out.push((buf[0] << 2) | (buf[1] >> 4));
            out.push(((buf[1] & 0x0F) << 4) | (buf[2] >> 2));
            out.push(((buf[2] & 0x03) << 6) | buf[3]);
            count = 0;
        }
    }
    match count {
        0 => {}
        2 => {
            out.push((buf[0] << 2) | (buf[1] >> 4));
        }
        3 => {
            out.push((buf[0] << 2) | (buf[1] >> 4));
            out.push(((buf[1] & 0x0F) << 4) | (buf[2] >> 2));
        }
        _ => {
            return Err(GltfError::Format(format!(
                "invalid base64 length (padded={padded}, remainder={count})"
            )));
        }
    }
    Ok(out)
}

pub(crate) fn percent_decode(input: &str) -> Result<String, GltfError> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0_usize;
    while let Some(&b) = bytes.get(i) {
        if b == b'%' {
            let (Some(&h1), Some(&h2)) = (bytes.get(i + 1), bytes.get(i + 2)) else {
                return Err(GltfError::Format("truncated percent-escape in uri".to_owned()));
            };
            let d1 = hex_digit(h1)
                .ok_or_else(|| GltfError::Format("invalid percent-escape in uri".to_owned()))?;
            let d2 = hex_digit(h2)
                .ok_or_else(|| GltfError::Format("invalid percent-escape in uri".to_owned()))?;
            out.push((d1 << 4) | d2);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|err| GltfError::Format(format!("invalid UTF-8 uri: {err}")))
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub(crate) fn parse_glb_container(bytes: &[u8]) -> Result<(JsonVal, Option<&[u8]>), GltfError> {
    if bytes.len() < GLB_HEADER_SIZE {
        return Err(GltfError::GlbTruncated {
            expected: GLB_HEADER_SIZE,
            actual: bytes.len(),
        });
    }
    if read_magic4(bytes, 0)? != GLB_MAGIC {
        return Err(GltfError::InvalidGlbMagic);
    }
    let version = read_u32_le(bytes, 4)?;
    if version != GLB_VERSION {
        return Err(GltfError::UnsupportedGlbVersion { version });
    }
    let declared = usize::try_from(read_u32_le(bytes, 8)?)
        .ok()
        .ok_or(GltfError::IntegerOverflow { field: "glb header length" })?;
    if !declared.is_multiple_of(4) {
        return Err(GltfError::GlbUnaligned { value: declared });
    }
    if declared != bytes.len() {
        return Err(GltfError::GlbLengthMismatch {
            declared,
            actual: bytes.len(),
        });
    }
    let mut off = GLB_HEADER_SIZE;
    let json_len = usize::try_from(read_u32_le(bytes, off)?)
        .ok()
        .ok_or(GltfError::IntegerOverflow { field: "json chunk length" })?;
    let json_type = read_u32_le(bytes, off + 4)?;
    if json_type != GLB_CHUNK_JSON {
        return Err(GltfError::InvalidChunkType {
            chunk_index: 0,
            chunk_type: json_type,
        });
    }
    if json_len == 0 {
        return Err(GltfError::EmptyChunk { chunk_index: 0 });
    }
    if !json_len.is_multiple_of(4) {
        return Err(GltfError::GlbUnaligned { value: json_len });
    }
    let json_start = off
        .checked_add(GLB_CHUNK_HEADER_SIZE)
        .ok_or(GltfError::IntegerOverflow { field: "json chunk start" })?;
    let json_end = json_start
        .checked_add(json_len)
        .ok_or(GltfError::IntegerOverflow { field: "json chunk end" })?;
    let json_bytes = bytes
        .get(json_start..json_end)
        .ok_or(GltfError::GlbTruncated {
            expected: json_end,
            actual: bytes.len(),
        })?;
    let json_str = std::str::from_utf8(json_bytes)
        .map_err(|err| GltfError::Format(format!("invalid UTF-8 in glb json chunk: {err}")))?;
    let doc = parse_json(json_str.trim())
        .map_err(|err| GltfError::Format(format!("invalid gltf json: {err}")))?;
    off = json_end;
    let mut bin_chunk: Option<&[u8]> = None;
    let mut chunk_idx = 1_u32;
    while off < bytes.len() {
        let len = usize::try_from(read_u32_le(bytes, off)?)
            .ok()
            .ok_or(GltfError::IntegerOverflow { field: "glb chunk length" })?;
        let chunk_type = read_u32_le(bytes, off + 4)?;
        if !len.is_multiple_of(4) {
            return Err(GltfError::GlbUnaligned { value: len });
        }
        let start = off
            .checked_add(GLB_CHUNK_HEADER_SIZE)
            .ok_or(GltfError::IntegerOverflow { field: "glb chunk start" })?;
        let end = start
            .checked_add(len)
            .ok_or(GltfError::IntegerOverflow { field: "glb chunk end" })?;
        let slice = bytes.get(start..end).ok_or(GltfError::GlbTruncated {
            expected: end,
            actual: bytes.len(),
        })?;
        if chunk_idx == 1 && chunk_type == GLB_CHUNK_BIN {
            bin_chunk = Some(slice);
        }
        off = end;
        chunk_idx = chunk_idx.saturating_add(1);
    }
    Ok((doc, bin_chunk))
}

pub fn encode_glb_to_gltf_embedded(glb: &[u8]) -> Result<String, GltfError> {
    let (mut doc, bin_chunk) = parse_glb_container(glb)?;
    let raw_bin = bin_chunk.unwrap_or(&[]);
    let declared = doc
        .get_array("buffers")
        .and_then(|arr| arr.first())
        .and_then(|b| crate::mcad::glb::decode::get_json_usize(b, "byteLength"))
        .unwrap_or(raw_bin.len());
    let bin = raw_bin.get(..declared.min(raw_bin.len())).unwrap_or(raw_bin);
    let uri = format!("data:application/octet-stream;base64,{}", encode_base64(bin));
    if let JsonVal::Object(ref mut root) = doc
        && let Some(JsonVal::Array(buffers)) = root.get_mut("buffers")
        && let Some(JsonVal::Object(buf0)) = buffers.first_mut()
    {
        let _prev = buf0.insert("uri".to_owned(), JsonVal::Str(uri));
        let _len = buf0.insert(
            "byteLength".to_owned(),
            JsonVal::Int(i64::try_from(bin.len()).unwrap_or(0)),
        );
    }
    Ok(arc_sys::io::json::encode_json(&doc))
}
