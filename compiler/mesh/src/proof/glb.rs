use super::gltf::{BufferPolicy, validate_gltf_document};
use super::json::JsonParser;
use super::{ExportFormat, ExportIssue, ExportProof, push_unique, read_u32_le};

#[expect(
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    clippy::indexing_slicing,
    reason = "compile-time 64-byte ASCII base64 decode table"
)]
const fn build_b64_decode() -> [u8; 256] {
    let mut t = [0xff_u8; 256];
    let alpha = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut i = 0;
    while i < 64 {
        t[alpha[i] as usize] = i as u8;
        i += 1;
    }
    t
}

const B64_DECODE: [u8; 256] = build_b64_decode();

fn b64_val(byte: u8) -> u8 {
    B64_DECODE.get(usize::from(byte)).copied().unwrap_or(0xff)
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return Some(Vec::new());
    }
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let (chunks, _) = bytes.as_chunks::<4>();
    let (&[la, lb, lc, ld], body) = chunks.split_last()?;
    let pad = usize::from(ld == b'=') + usize::from(lc == b'=');
    let out_len = (bytes.len() / 4).saturating_mul(3).checked_sub(pad)?;
    let mut out = vec![0_u8; out_len];
    let (body_dst, rem) = out.split_at_mut_checked(body.len().checked_mul(3)?)?;
    for (&[a, b, c, d], slot) in body.iter().zip(body_dst.as_chunks_mut::<3>().0) {
        let (v0, v1, v2, v3) = (b64_val(a), b64_val(b), b64_val(c), b64_val(d));
        if (v0 | v1 | v2 | v3) & 0x80 != 0 {
            return None;
        }
        *slot = [
            (v0 << 2) | (v1 >> 4),
            ((v1 & 0x0f) << 4) | (v2 >> 2),
            ((v2 & 0x03) << 6) | v3,
        ];
    }
    let (v0, v1) = (b64_val(la), b64_val(lb));
    if (v0 | v1) & 0x80 != 0 {
        return None;
    }
    match (lc, ld, rem) {
        (b'=', b'=', [o0]) => *o0 = (v0 << 2) | (v1 >> 4),
        (b'=', _, _) => return None,
        (_, b'=', [o0, o1]) => {
            let v2 = b64_val(lc);
            if v2 & 0x80 != 0 {
                return None;
            }
            *o0 = (v0 << 2) | (v1 >> 4);
            *o1 = ((v1 & 0x0f) << 4) | (v2 >> 2);
        }
        (_, _, [o0, o1, o2]) => {
            let (v2, v3) = (b64_val(lc), b64_val(ld));
            if (v2 | v3) & 0x80 != 0 {
                return None;
            }
            *o0 = (v0 << 2) | (v1 >> 4);
            *o1 = ((v1 & 0x0f) << 4) | (v2 >> 2);
            *o2 = ((v2 & 0x03) << 6) | v3;
        }
        _ => return None,
    }
    Some(out)
}

pub(super) fn decode_data_uri(uri: &str) -> Option<Vec<u8>> {
    let (meta, payload) = uri.strip_prefix("data:")?.split_once(',')?;
    if !meta.ends_with(";base64") {
        return None;
    }
    base64_decode(payload)
}

const GLB_MAGIC: &[u8; 4] = b"glTF";
const GLB_VERSION: u32 = 2;
const CHUNK_JSON: u32 = 0x4E4F_534A;
const CHUNK_BIN: u32 = 0x004E_4942;

type ChunkRange = Option<(usize, usize)>;

fn scan_chunks(bytes: &[u8], issues: &mut Vec<ExportIssue>) -> (ChunkRange, ChunkRange) {
    let byte_len = bytes.len();
    let mut offset = 12_usize;
    let mut json_range: ChunkRange = None;
    let mut bin_range: ChunkRange = None;
    let mut first = true;

    while offset < byte_len {
        let (Some(raw_len), Some(chunk_type)) = (
            read_u32_le(bytes, offset),
            read_u32_le(bytes, offset.saturating_add(4)),
        ) else {
            push_unique(issues, ExportIssue::InvalidChunk);
            break;
        };
        let Ok(chunk_len) = usize::try_from(raw_len) else {
            push_unique(issues, ExportIssue::InvalidLength);
            break;
        };
        if !chunk_len.is_multiple_of(4) {
            push_unique(issues, ExportIssue::InvalidAlignment);
        }
        let Some(data_start) = offset.checked_add(8) else {
            push_unique(issues, ExportIssue::InvalidLength);
            break;
        };
        let Some(data_end) = data_start.checked_add(chunk_len) else {
            push_unique(issues, ExportIssue::InvalidLength);
            break;
        };
        if data_end > byte_len {
            push_unique(issues, ExportIssue::InvalidLength);
            break;
        }
        if first && chunk_type != CHUNK_JSON {
            push_unique(issues, ExportIssue::MissingJsonChunk);
        }
        first = false;
        match chunk_type {
            CHUNK_JSON if json_range.is_some() => push_unique(issues, ExportIssue::InvalidChunk),
            CHUNK_JSON => json_range = Some((data_start, data_end)),
            CHUNK_BIN if bin_range.is_some() => push_unique(issues, ExportIssue::InvalidBinChunk),
            CHUNK_BIN => bin_range = Some((data_start, data_end)),
            _ => {}
        }
        offset = data_end;
    }

    (json_range, bin_range)
}

#[must_use]
pub fn verify_glb_bytes(bytes: &[u8]) -> ExportProof {
    let mut issues = Vec::new();
    let byte_len = bytes.len();
    if bytes.is_empty() {
        push_unique(&mut issues, ExportIssue::EmptyInput);
        return ExportProof {
            passed: false,
            format: ExportFormat::Glb,
            byte_len,
            element_count: 0,
            issues,
        };
    }
    if bytes.len() < 12 {
        push_unique(&mut issues, ExportIssue::InvalidHeader);
        return ExportProof {
            passed: false,
            format: ExportFormat::Glb,
            byte_len,
            element_count: 0,
            issues,
        };
    }
    if bytes.get(..4) != Some(GLB_MAGIC.as_slice()) || read_u32_le(bytes, 4) != Some(GLB_VERSION) {
        push_unique(&mut issues, ExportIssue::InvalidHeader);
    }
    let declared_len = read_u32_le(bytes, 8).and_then(|v| usize::try_from(v).ok());
    if declared_len != Some(byte_len) {
        push_unique(&mut issues, ExportIssue::InvalidLength);
    }
    if !byte_len.is_multiple_of(4) {
        push_unique(&mut issues, ExportIssue::InvalidAlignment);
    }

    let (json_range, bin_range) = scan_chunks(bytes, &mut issues);
    let Some((start, end)) = json_range else {
        push_unique(&mut issues, ExportIssue::MissingJsonChunk);
        return ExportProof {
            passed: false,
            format: ExportFormat::Glb,
            byte_len,
            element_count: 0,
            issues,
        };
    };
    let Some(raw_json) = bytes.get(start..end) else {
        push_unique(&mut issues, ExportIssue::InvalidLength);
        return ExportProof {
            passed: false,
            format: ExportFormat::Glb,
            byte_len,
            element_count: 0,
            issues,
        };
    };
    let bin_slice = bin_range.and_then(|(s, e)| bytes.get(s..e));

    let mut element_count = 0_usize;
    match std::str::from_utf8(raw_json) {
        Ok(text) => match JsonParser::new(text.trim_end_matches([' ', '\0'])).parse() {
            Some(root) => {
                element_count =
                    validate_gltf_document(&root, bin_slice, BufferPolicy::AllowGlb, &mut issues);
            }
            None => push_unique(&mut issues, ExportIssue::InvalidJson),
        },
        Err(_) => push_unique(&mut issues, ExportIssue::InvalidUtf8),
    }

    ExportProof {
        passed: issues.is_empty(),
        format: ExportFormat::Glb,
        byte_len,
        element_count,
        issues,
    }
}
