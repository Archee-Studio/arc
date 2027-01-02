use arc_sys::io::json::JsonVal;

use crate::mcad::error::GltfError;
use crate::mcad::glb::container::{decode_base64, percent_decode};

const COMP_BYTE: u32 = 5120;
const COMP_UNSIGNED_BYTE: u32 = 5121;
const COMP_SHORT: u32 = 5122;
const COMP_UNSIGNED_SHORT: u32 = 5123;
const COMP_UNSIGNED_INT: u32 = 5125;
const COMP_FLOAT: u32 = 5126;

pub(crate) fn load_buffers(
    doc: &JsonVal,
    bin_chunk: Option<&[u8]>,
    resolve: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<Vec<Vec<u8>>, GltfError> {
    let Some(buffers_json) = doc.get_array("buffers") else {
        return Ok(match bin_chunk {
            Some(chunk) => vec![chunk.to_vec()],
            None => Vec::new(),
        });
    };
    let mut out = Vec::with_capacity(buffers_json.len());
    for (idx, buf) in buffers_json.iter().enumerate() {
        match buf.get_str("uri") {
            None => {
                if idx == 0 {
                    out.push(bin_chunk.unwrap_or(&[]).to_vec());
                } else {
                    return Err(GltfError::Format(format!(
                        "gltf buffer {idx} has no uri and is not buffer 0"
                    )));
                }
            }
            Some(uri) => {
                if let Some(rest) = uri.strip_prefix("data:") {
                    let (_, payload) = rest
                        .split_once(";base64,")
                        .ok_or_else(|| GltfError::Format("unsupported data uri encoding".to_owned()))?;
                    out.push(decode_base64(payload)?);
                } else {
                    let decoded = percent_decode(uri)?;
                    let bytes = resolve(&decoded).map_err(|err| {
                        GltfError::Format(format!("failed to load gltf buffer `{decoded}`: {err}"))
                    })?;
                    out.push(bytes);
                }
            }
        }
    }
    Ok(out)
}

pub(crate) fn json_usize(val: &JsonVal) -> Option<usize> {
    val.as_i64()
        .and_then(|n| usize::try_from(n).ok())
        .or_else(|| {
            val.as_f64().and_then(|f| {
                if f.is_finite() && f >= 0.0 && f.fract() == 0.0 && f <= 9_007_199_254_740_992.0 {
                    format!("{f:.0}").parse::<usize>().ok()
                } else {
                    None
                }
            })
        })
}

pub(crate) fn get_json_usize(val: &JsonVal, key: &str) -> Option<usize> {
    val.get(key).and_then(json_usize)
}

fn component_size(comp_type: u32) -> Result<usize, GltfError> {
    match comp_type {
        COMP_BYTE | COMP_UNSIGNED_BYTE => Ok(1),
        COMP_SHORT | COMP_UNSIGNED_SHORT => Ok(2),
        COMP_UNSIGNED_INT | COMP_FLOAT => Ok(4),
        other => Err(GltfError::Format(format!(
            "unsupported gltf componentType {other}"
        ))),
    }
}

fn element_components(kind: &str) -> Result<usize, GltfError> {
    match kind {
        "SCALAR" => Ok(1),
        "VEC2" => Ok(2),
        "VEC3" => Ok(3),
        "VEC4" | "MAT2" => Ok(4),
        "MAT3" => Ok(9),
        "MAT4" => Ok(16),
        other => Err(GltfError::Format(format!(
            "unsupported gltf accessor type `{other}`"
        ))),
    }
}

fn view_slice<'a>(
    doc: &JsonVal,
    buffers: &'a [Vec<u8>],
    view_idx: usize,
) -> Result<(&'a [u8], usize), GltfError> {
    let view = doc
        .get_array("bufferViews")
        .and_then(|a| a.get(view_idx))
        .ok_or_else(|| GltfError::Format(format!("missing bufferView {view_idx}")))?;
    let buf_idx = get_json_usize(view, "buffer").unwrap_or(0);
    let buf = buffers
        .get(buf_idx)
        .ok_or_else(|| GltfError::Format(format!("missing buffer {buf_idx}")))?;
    let offset = get_json_usize(view, "byteOffset").unwrap_or(0);
    let length = get_json_usize(view, "byteLength")
        .ok_or_else(|| GltfError::Format(format!("bufferView {view_idx} missing byteLength")))?;
    let end = offset
        .checked_add(length)
        .ok_or(GltfError::IntegerOverflow { field: "bufferView end" })?;
    let slice = buf
        .get(offset..end)
        .ok_or_else(|| GltfError::Format(format!("bufferView {view_idx} out of bounds")))?;
    let stride = get_json_usize(view, "byteStride").unwrap_or(0);
    Ok((slice, stride))
}

struct SparseMeta<'a> {
    count: usize,
    idx_bytes: &'a [u8],
    idx_off: usize,
    idx_stride: usize,
    idx_comp: u32,
    val_bytes: &'a [u8],
    val_off: usize,
    val_stride: usize,
}

fn sparse_meta<'a>(
    doc: &JsonVal,
    buffers: &'a [Vec<u8>],
    acc: &JsonVal,
    acc_idx: usize,
    val_default_stride: usize,
) -> Result<Option<SparseMeta<'a>>, GltfError> {
    let Some(sparse) = acc.get("sparse") else {
        return Ok(None);
    };
    let count = get_json_usize(sparse, "count").unwrap_or(0);
    if count == 0 {
        return Ok(None);
    }
    let indices = sparse.get("indices").ok_or_else(|| {
        GltfError::Format(format!("accessor {acc_idx} sparse missing indices"))
    })?;
    let values = sparse.get("values").ok_or_else(|| {
        GltfError::Format(format!("accessor {acc_idx} sparse missing values"))
    })?;
    let idx_view_i = get_json_usize(indices, "bufferView").ok_or_else(|| {
        GltfError::Format(format!("accessor {acc_idx} sparse.indices missing bufferView"))
    })?;
    let idx_off = get_json_usize(indices, "byteOffset").unwrap_or(0);
    let idx_comp = indices.get_u32("componentType").ok_or_else(|| {
        GltfError::Format(format!("accessor {acc_idx} sparse.indices missing componentType"))
    })?;
    let idx_size = component_size(idx_comp)?;
    let (idx_bytes, idx_vs) = view_slice(doc, buffers, idx_view_i)?;
    let idx_stride = if idx_vs == 0 { idx_size } else { idx_vs };
    let val_view_i = get_json_usize(values, "bufferView").ok_or_else(|| {
        GltfError::Format(format!("accessor {acc_idx} sparse.values missing bufferView"))
    })?;
    let val_off = get_json_usize(values, "byteOffset").unwrap_or(0);
    let (val_bytes, val_vs) = view_slice(doc, buffers, val_view_i)?;
    let val_stride = if val_vs == 0 { val_default_stride } else { val_vs };
    Ok(Some(SparseMeta {
        count,
        idx_bytes,
        idx_off,
        idx_stride,
        idx_comp,
        val_bytes,
        val_off,
        val_stride,
    }))
}

fn decode_component_f64(
    bytes: &[u8],
    off: usize,
    comp_type: u32,
    normalized: bool,
) -> Result<f64, GltfError> {
    let val = match comp_type {
        COMP_BYTE => {
            let b = bytes.get(off).copied().ok_or_else(|| {
                GltfError::Format("accessor read out of bounds (BYTE)".to_owned())
            })?;
            let v = f64::from(i8::from_le_bytes([b]));
            if normalized { (v / 127.0).max(-1.0) } else { v }
        }
        COMP_UNSIGNED_BYTE => {
            let b = bytes.get(off).copied().ok_or_else(|| {
                GltfError::Format("accessor read out of bounds (UNSIGNED_BYTE)".to_owned())
            })?;
            let v = f64::from(b);
            if normalized { v / 255.0 } else { v }
        }
        COMP_SHORT => {
            let s = bytes.get(off..).and_then(|rest| rest.first_chunk::<2>()).ok_or_else(|| {
                GltfError::Format("accessor read out of bounds (SHORT)".to_owned())
            })?;
            let v = f64::from(i16::from_le_bytes(*s));
            if normalized { (v / 32_767.0).max(-1.0) } else { v }
        }
        COMP_UNSIGNED_SHORT => {
            let s = bytes.get(off..).and_then(|rest| rest.first_chunk::<2>()).ok_or_else(|| {
                GltfError::Format("accessor read out of bounds (UNSIGNED_SHORT)".to_owned())
            })?;
            let v = f64::from(u16::from_le_bytes(*s));
            if normalized { v / 65_535.0 } else { v }
        }
        COMP_UNSIGNED_INT => {
            let s = bytes.get(off..).and_then(|rest| rest.first_chunk::<4>()).ok_or_else(|| {
                GltfError::Format("accessor read out of bounds (UNSIGNED_INT)".to_owned())
            })?;
            let v = f64::from(u32::from_le_bytes(*s));
            if normalized { v / 4_294_967_295.0 } else { v }
        }
        COMP_FLOAT => {
            let s = bytes.get(off..).and_then(|rest| rest.first_chunk::<4>()).ok_or_else(|| {
                GltfError::Format("accessor read out of bounds (FLOAT)".to_owned())
            })?;
            f64::from(f32::from_le_bytes(*s))
        }
        other => {
            return Err(GltfError::Format(format!(
                "unsupported gltf componentType {other}"
            )));
        }
    };
    Ok(val)
}

fn decode_component_u32(bytes: &[u8], off: usize, comp_type: u32) -> Result<u32, GltfError> {
    match comp_type {
        COMP_UNSIGNED_BYTE => bytes
            .get(off)
            .copied()
            .map(u32::from)
            .ok_or_else(|| GltfError::Format("index read out of bounds (u8)".to_owned())),
        COMP_UNSIGNED_SHORT => {
            let s = bytes
                .get(off..)
                .and_then(|rest| rest.first_chunk::<2>())
                .ok_or_else(|| GltfError::Format("index read out of bounds (u16)".to_owned()))?;
            Ok(u32::from(u16::from_le_bytes(*s)))
        }
        COMP_UNSIGNED_INT => {
            let s = bytes
                .get(off..)
                .and_then(|rest| rest.first_chunk::<4>())
                .ok_or_else(|| GltfError::Format("index read out of bounds (u32)".to_owned()))?;
            Ok(u32::from_le_bytes(*s))
        }
        other => Err(GltfError::Format(format!(
            "unsupported index componentType {other}"
        ))),
    }
}

pub(crate) fn read_accessor_f64(
    doc: &JsonVal,
    buffers: &[Vec<u8>],
    acc_idx: usize,
) -> Result<(usize, usize, Vec<f64>), GltfError> {
    let acc = doc
        .get_array("accessors")
        .and_then(|a| a.get(acc_idx))
        .ok_or_else(|| GltfError::Format(format!("missing accessor {acc_idx}")))?;
    let comp_type = acc
        .get_u32("componentType")
        .ok_or_else(|| GltfError::Format(format!("accessor {acc_idx} missing componentType")))?;
    let comp_bytes = component_size(comp_type)?;
    let kind = acc
        .get_str("type")
        .ok_or_else(|| GltfError::Format(format!("accessor {acc_idx} missing type")))?;
    let comps = element_components(kind)?;
    let count = get_json_usize(acc, "count")
        .ok_or_else(|| GltfError::Format(format!("accessor {acc_idx} missing count")))?;
    let normalized = acc.get_bool("normalized").unwrap_or(false);
    let elem_bytes = comps
        .checked_mul(comp_bytes)
        .ok_or(GltfError::IntegerOverflow { field: "accessor element size" })?;
    let total = count
        .checked_mul(comps)
        .ok_or(GltfError::IntegerOverflow { field: "accessor total elements" })?;
    let mut out = vec![0.0_f64; total];
    if let Some(view_idx) = get_json_usize(acc, "bufferView") {
        let (view, view_stride) = view_slice(doc, buffers, view_idx)?;
        let base = get_json_usize(acc, "byteOffset").unwrap_or(0);
        let stride = if view_stride == 0 { elem_bytes } else { view_stride };
        if comp_type == COMP_FLOAT && stride == elem_bytes {
            let need = count
                .checked_mul(elem_bytes)
                .and_then(|n| base.checked_add(n))
                .ok_or(GltfError::IntegerOverflow { field: "float accessor end" })?;
            let slice = view.get(base..need).ok_or_else(|| {
                GltfError::Format(format!("accessor {acc_idx} exceeds bufferView"))
            })?;
            for (dst, chunk) in out.iter_mut().zip(slice.as_chunks::<4>().0) {
                *dst = f64::from(f32::from_le_bytes(*chunk));
            }
        } else {
            for i in 0..count {
                let row = base
                    .checked_add(i.saturating_mul(stride))
                    .ok_or(GltfError::IntegerOverflow { field: "accessor row offset" })?;
                for c in 0..comps {
                    let val = decode_component_f64(view, row + c * comp_bytes, comp_type, normalized)?;
                    if let Some(dst) = out.get_mut(i * comps + c) {
                        *dst = val;
                    }
                }
            }
        }
    }
    if let Some(sp) = sparse_meta(doc, buffers, acc, acc_idx, elem_bytes)? {
        for k in 0..sp.count {
            let target_i = usize::try_from(decode_component_u32(
                sp.idx_bytes,
                sp.idx_off + k * sp.idx_stride,
                sp.idx_comp,
            )?)
            .ok()
            .ok_or(GltfError::IntegerOverflow { field: "sparse target index" })?;
            if target_i >= count {
                return Err(GltfError::Format(format!(
                    "accessor {acc_idx} sparse index {target_i} >= count {count}"
                )));
            }
            let vrow = sp.val_off + k * sp.val_stride;
            for c in 0..comps {
                let v = decode_component_f64(sp.val_bytes, vrow + c * comp_bytes, comp_type, normalized)?;
                if let Some(dst) = out.get_mut(target_i * comps + c) {
                    *dst = v;
                }
            }
        }
    }
    Ok((comps, count, out))
}

pub(crate) fn read_accessor_u32(
    doc: &JsonVal,
    buffers: &[Vec<u8>],
    acc_idx: usize,
) -> Result<Vec<u32>, GltfError> {
    let acc = doc
        .get_array("accessors")
        .and_then(|a| a.get(acc_idx))
        .ok_or_else(|| GltfError::Format(format!("missing index accessor {acc_idx}")))?;
    let comp_type = acc
        .get_u32("componentType")
        .ok_or_else(|| GltfError::Format(format!("accessor {acc_idx} missing componentType")))?;
    let comp_bytes = component_size(comp_type)?;
    let count = get_json_usize(acc, "count")
        .ok_or_else(|| GltfError::Format(format!("accessor {acc_idx} missing count")))?;
    let mut out = vec![0_u32; count];
    if let Some(view_idx) = get_json_usize(acc, "bufferView") {
        let (view, view_stride) = view_slice(doc, buffers, view_idx)?;
        let base = get_json_usize(acc, "byteOffset").unwrap_or(0);
        let stride = if view_stride == 0 { comp_bytes } else { view_stride };
        if stride == comp_bytes && comp_type == COMP_UNSIGNED_SHORT {
            let slice = view.get(base..base + count.saturating_mul(2)).ok_or_else(|| {
                GltfError::Format(format!("index accessor {acc_idx} exceeds bufferView"))
            })?;
            for (dst, pair) in out.iter_mut().zip(slice.as_chunks::<2>().0) {
                *dst = u32::from(u16::from_le_bytes(*pair));
            }
        } else if stride == comp_bytes && comp_type == COMP_UNSIGNED_INT {
            let slice = view.get(base..base + count.saturating_mul(4)).ok_or_else(|| {
                GltfError::Format(format!("index accessor {acc_idx} exceeds bufferView"))
            })?;
            for (dst, quad) in out.iter_mut().zip(slice.as_chunks::<4>().0) {
                *dst = u32::from_le_bytes(*quad);
            }
        } else {
            for (i, dst) in out.iter_mut().enumerate() {
                *dst = decode_component_u32(view, base + i * stride, comp_type)?;
            }
        }
    }
    if let Some(sp) = sparse_meta(doc, buffers, acc, acc_idx, comp_bytes)? {
        for k in 0..sp.count {
            let target_i = usize::try_from(decode_component_u32(
                sp.idx_bytes,
                sp.idx_off + k * sp.idx_stride,
                sp.idx_comp,
            )?)
            .ok()
            .ok_or(GltfError::IntegerOverflow { field: "sparse target index" })?;
            let v = decode_component_u32(sp.val_bytes, sp.val_off + k * sp.val_stride, comp_type)?;
            if let Some(dst) = out.get_mut(target_i) {
                *dst = v;
            }
        }
    }
    Ok(out)
}
