use super::glb::decode_data_uri;
use super::json::{JsonParser, JsonValue};
use super::{ExportFormat, ExportIssue, ExportProof, push_unique, read_f32_le};

const TARGET_ARRAY_BUFFER: usize = 34_962;
const TARGET_ELEMENT_ARRAY_BUFFER: usize = 34_963;
const COMP_FLOAT: usize = 5126;
const COMP_UNSIGNED_BYTE: usize = 5121;
const COMP_UNSIGNED_SHORT: usize = 5123;
const COMP_UNSIGNED_INT: usize = 5125;
const AABB_EPS: f64 = 1e-6;

#[derive(Clone, Copy)]
struct ViewInfo {
    buffer: usize,
    byte_offset: usize,
    byte_length: usize,
    byte_stride: Option<usize>,
}

#[derive(Clone)]
struct AccessorInfo {
    buffer_view: Option<usize>,
    byte_offset: usize,
    component_type: usize,
    count: usize,
    elem_count: usize,
    min: Option<Vec<f64>>,
    max: Option<Vec<f64>>,
}

fn component_size(component_type: usize) -> Option<usize> {
    match component_type {
        5120 | COMP_UNSIGNED_BYTE => Some(1),
        5122 | COMP_UNSIGNED_SHORT => Some(2),
        COMP_UNSIGNED_INT | COMP_FLOAT => Some(4),
        _ => None,
    }
}

fn type_components(name: &str) -> Option<usize> {
    match name {
        "SCALAR" => Some(1),
        "VEC2" => Some(2),
        "VEC3" => Some(3),
        "VEC4" | "MAT2" => Some(4),
        "MAT3" => Some(9),
        "MAT4" => Some(16),
        _ => None,
    }
}

#[derive(Clone, Copy)]
pub(super) enum BufferPolicy {
    AllowGlb,
    RequireEmbedded,
}

fn resolve_single_buffer(
    idx: usize,
    buf: &JsonValue,
    glb_bin: Option<&[u8]>,
    policy: BufferPolicy,
    issues: &mut Vec<ExportIssue>,
) -> Option<(usize, Option<Vec<u8>>)> {
    let Some(declared) = buf.get("byteLength").and_then(JsonValue::as_usize) else {
        push_unique(issues, ExportIssue::InvalidBinChunk);
        return None;
    };
    if let Some(uri) = buf.get("uri").and_then(JsonValue::as_str) {
        return Some(match decode_data_uri(uri) {
            Some(bytes) => {
                if bytes.len() != declared {
                    push_unique(issues, ExportIssue::InvalidBinChunk);
                }
                (declared, Some(bytes))
            }
            None => {
                if uri.starts_with("data:") {
                    push_unique(issues, ExportIssue::InvalidBase64);
                }
                (declared, None)
            }
        });
    }
    let missing_bin = match (idx, glb_bin) {
        (0, Some(bin)) => declared > bin.len(),
        (0, None) => matches!(policy, BufferPolicy::RequireEmbedded) || declared != 0,
        _ => true,
    };
    if missing_bin {
        push_unique(issues, ExportIssue::InvalidBinChunk);
    }
    Some((declared, None))
}

fn resolve_buffers(
    root: &JsonValue,
    glb_bin: Option<&[u8]>,
    policy: BufferPolicy,
    issues: &mut Vec<ExportIssue>,
) -> Vec<(usize, Option<Vec<u8>>)> {
    let Some(buffers) = root.get("buffers").and_then(JsonValue::as_array) else {
        push_unique(issues, ExportIssue::MissingGltfField);
        return Vec::new();
    };
    buffers
        .iter()
        .enumerate()
        .filter_map(|(idx, buf)| resolve_single_buffer(idx, buf, glb_bin, policy, issues))
        .collect()
}

fn parse_buffer_views(
    root: &JsonValue,
    buffer_lens: &[usize],
    issues: &mut Vec<ExportIssue>,
) -> Vec<ViewInfo> {
    let Some(raw_views) = root.get("bufferViews").and_then(JsonValue::as_array) else {
        push_unique(issues, ExportIssue::MissingGltfField);
        return Vec::new();
    };
    let mut views = Vec::with_capacity(raw_views.len());
    for view in raw_views {
        let (Some(buffer), Some(byte_length)) = (
            view.get("buffer").and_then(JsonValue::as_usize),
            view.get("byteLength").and_then(JsonValue::as_usize),
        ) else {
            push_unique(issues, ExportIssue::InvalidBufferView);
            continue;
        };
        let byte_offset = view
            .get("byteOffset")
            .and_then(JsonValue::as_usize)
            .unwrap_or(0);
        let Some(&buf_len) = buffer_lens.get(buffer) else {
            push_unique(issues, ExportIssue::InvalidBufferView);
            continue;
        };
        if byte_offset
            .checked_add(byte_length)
            .is_none_or(|end| end > buf_len)
        {
            push_unique(issues, ExportIssue::InvalidBufferView);
        }
        if let Some(target) = view.get("target").and_then(JsonValue::as_usize)
            && matches!(target, TARGET_ARRAY_BUFFER | TARGET_ELEMENT_ARRAY_BUFFER)
            && !byte_offset.is_multiple_of(4)
        {
            push_unique(issues, ExportIssue::InvalidAlignment);
        }
        let byte_stride = match view.get("byteStride") {
            Some(val) => match val.as_usize() {
                Some(s) if (4..=252).contains(&s) && s.is_multiple_of(4) => Some(s),
                _ => {
                    push_unique(issues, ExportIssue::InvalidBufferView);
                    None
                }
            },
            None => None,
        };
        views.push(ViewInfo {
            buffer,
            byte_offset,
            byte_length,
            byte_stride,
        });
    }
    views
}

fn parse_float_vec(val: &JsonValue, expected: usize) -> Option<Vec<f64>> {
    let items = val.as_array()?;
    if items.len() != expected {
        return None;
    }
    items.iter().map(JsonValue::as_f64).collect()
}

fn validate_accessor_bounds(
    info: &AccessorInfo,
    views: &[ViewInfo],
    issues: &mut Vec<ExportIssue>,
) {
    let Some(comp_bytes) = component_size(info.component_type) else {
        push_unique(issues, ExportIssue::InvalidAccessor);
        return;
    };
    if !info.byte_offset.is_multiple_of(comp_bytes) {
        push_unique(issues, ExportIssue::InvalidAlignment);
    }
    let Some(view_idx) = info.buffer_view else {
        return;
    };
    let Some(view) = views.get(view_idx) else {
        push_unique(issues, ExportIssue::InvalidAccessor);
        return;
    };
    let Some(elem_bytes) = info.elem_count.checked_mul(comp_bytes) else {
        push_unique(issues, ExportIssue::InvalidAccessor);
        return;
    };
    let required = if info.count == 0 {
        Some(0)
    } else {
        let stride = view.byte_stride.unwrap_or(elem_bytes);
        if stride < elem_bytes {
            push_unique(issues, ExportIssue::InvalidBufferView);
            return;
        }
        info.count
            .saturating_sub(1)
            .checked_mul(stride)
            .and_then(|s| s.checked_add(elem_bytes))
    };
    let Some(req) = required else {
        push_unique(issues, ExportIssue::InvalidAccessor);
        return;
    };
    if info
        .byte_offset
        .checked_add(req)
        .is_none_or(|end| end > view.byte_length)
    {
        push_unique(issues, ExportIssue::InvalidAccessor);
    }
}

fn parse_accessors(
    root: &JsonValue,
    views: &[ViewInfo],
    issues: &mut Vec<ExportIssue>,
) -> Vec<AccessorInfo> {
    let Some(raw_accessors) = root.get("accessors").and_then(JsonValue::as_array) else {
        push_unique(issues, ExportIssue::MissingGltfField);
        return Vec::new();
    };
    let mut accessors = Vec::with_capacity(raw_accessors.len());
    for acc in raw_accessors {
        let (Some(component_type), Some(count), Some(kind)) = (
            acc.get("componentType").and_then(JsonValue::as_usize),
            acc.get("count").and_then(JsonValue::as_usize),
            acc.get("type").and_then(JsonValue::as_str),
        ) else {
            push_unique(issues, ExportIssue::InvalidAccessor);
            continue;
        };
        let Some(elem_count) = type_components(kind) else {
            push_unique(issues, ExportIssue::InvalidAccessor);
            continue;
        };
        let buffer_view = acc.get("bufferView").and_then(JsonValue::as_usize);
        let byte_offset = acc
            .get("byteOffset")
            .and_then(JsonValue::as_usize)
            .unwrap_or(0);
        let min = acc.get("min").and_then(|v| {
            let parsed = parse_float_vec(v, elem_count);
            if parsed.is_none() {
                push_unique(issues, ExportIssue::InvalidAccessor);
            }
            parsed
        });
        let max = acc.get("max").and_then(|v| {
            let parsed = parse_float_vec(v, elem_count);
            if parsed.is_none() {
                push_unique(issues, ExportIssue::InvalidAccessor);
            }
            parsed
        });
        if let (Some(lo), Some(hi)) = (&min, &max)
            && lo.iter().zip(hi).any(|(a, b)| a > b)
        {
            push_unique(issues, ExportIssue::InvalidAccessor);
        }
        let info = AccessorInfo {
            buffer_view,
            byte_offset,
            component_type,
            count,
            elem_count,
            min,
            max,
        };
        validate_accessor_bounds(&info, views, issues);
        accessors.push(info);
    }
    accessors
}

struct GltfBuffers<'a> {
    glb_bin: Option<&'a [u8]>,
    owned: &'a [(usize, Option<Vec<u8>>)],
    views: &'a [ViewInfo],
    accessors: &'a [AccessorInfo],
}

impl GltfBuffers<'_> {
    fn bytes(&self, buffer_idx: usize) -> Option<&[u8]> {
        if let Some((_, Some(bytes))) = self.owned.get(buffer_idx) {
            return Some(bytes.as_slice());
        }
        (buffer_idx == 0).then_some(self.glb_bin).flatten()
    }

    fn check_vec3(&self, acc: &AccessorInfo, issues: &mut Vec<ExportIssue>) {
        let Some(view) = acc.buffer_view.and_then(|i| self.views.get(i)) else {
            return;
        };
        let Some(bytes) = self.bytes(view.buffer) else {
            return;
        };
        let stride = view.byte_stride.unwrap_or(12);
        let base = view.byte_offset.saturating_add(acc.byte_offset);
        let bounds = match (acc.min.as_deref(), acc.max.as_deref()) {
            (Some(&[lx, ly, lz]), Some(&[hx, hy, hz])) => Some(([lx, ly, lz], [hx, hy, hz])),
            _ => None,
        };
        for i in 0..acc.count {
            let off = base.saturating_add(i.saturating_mul(stride));
            let (Some(x), Some(y), Some(z)) = (
                read_f32_le(bytes, off),
                read_f32_le(bytes, off.saturating_add(4)),
                read_f32_le(bytes, off.saturating_add(8)),
            ) else {
                push_unique(issues, ExportIssue::InvalidAccessor);
                return;
            };
            if !x.is_finite() || !y.is_finite() || !z.is_finite() {
                push_unique(issues, ExportIssue::NonFiniteNumber);
                return;
            }
            if let Some(([lx, ly, lz], [hx, hy, hz])) = bounds {
                let (fx, fy, fz) = (f64::from(x), f64::from(y), f64::from(z));
                if fx < lx - AABB_EPS
                    || fx > hx + AABB_EPS
                    || fy < ly - AABB_EPS
                    || fy > hy + AABB_EPS
                    || fz < lz - AABB_EPS
                    || fz > hz + AABB_EPS
                {
                    push_unique(issues, ExportIssue::InvalidAccessor);
                    return;
                }
            }
        }
    }

    fn check_indices(
        &self,
        acc: &AccessorInfo,
        vertex_count: usize,
        issues: &mut Vec<ExportIssue>,
    ) {
        let Some(view) = acc.buffer_view.and_then(|i| self.views.get(i)) else {
            return;
        };
        let Some(bytes) = self.bytes(view.buffer) else {
            return;
        };
        let base = view.byte_offset.saturating_add(acc.byte_offset);
        let Some(tail) = bytes.get(base..) else {
            if acc.count > 0 {
                push_unique(issues, ExportIssue::InvalidAccessor);
            }
            return;
        };
        match acc.component_type {
            COMP_UNSIGNED_BYTE => {
                let Some(slice) = tail.get(..acc.count) else {
                    push_unique(issues, ExportIssue::InvalidAccessor);
                    return;
                };
                if slice.iter().any(|&v| usize::from(v) >= vertex_count) {
                    push_unique(issues, ExportIssue::IndexOutOfRange);
                }
            }
            COMP_UNSIGNED_SHORT => {
                let Some(slice) = tail.get(..acc.count.saturating_mul(2)) else {
                    push_unique(issues, ExportIssue::InvalidAccessor);
                    return;
                };
                if slice
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .any(|&b| usize::from(u16::from_le_bytes(b)) >= vertex_count)
                {
                    push_unique(issues, ExportIssue::IndexOutOfRange);
                }
            }
            COMP_UNSIGNED_INT => {
                let Some(slice) = tail.get(..acc.count.saturating_mul(4)) else {
                    push_unique(issues, ExportIssue::InvalidAccessor);
                    return;
                };
                if slice.as_chunks::<4>().0.iter().any(|&b| {
                    !usize::try_from(u32::from_le_bytes(b)).is_ok_and(|v| v < vertex_count)
                }) {
                    push_unique(issues, ExportIssue::IndexOutOfRange);
                }
            }
            _ => {}
        }
    }

    fn validate_primitive(
        &self,
        prim: &JsonValue,
        material_count: usize,
        issues: &mut Vec<ExportIssue>,
    ) {
        if let Some(mat_idx) = prim.get("material").and_then(JsonValue::as_usize)
            && mat_idx >= material_count
        {
            push_unique(issues, ExportIssue::MissingGltfField);
        }
        let attrs = prim.get("attributes");
        let pos = attrs
            .and_then(|a| a.get("POSITION"))
            .and_then(JsonValue::as_usize)
            .and_then(|i| self.accessors.get(i));
        let Some(pos) = pos else {
            push_unique(issues, ExportIssue::InvalidAccessor);
            return;
        };
        if pos.component_type != COMP_FLOAT
            || pos.elem_count != 3
            || pos.min.is_none()
            || pos.max.is_none()
        {
            push_unique(issues, ExportIssue::InvalidAccessor);
        } else {
            self.check_vec3(pos, issues);
        }
        if let Some(norm_idx) = attrs
            .and_then(|a| a.get("NORMAL"))
            .and_then(JsonValue::as_usize)
        {
            match self.accessors.get(norm_idx) {
                Some(norm) if norm.component_type == COMP_FLOAT && norm.elem_count == 3 => {
                    self.check_vec3(norm, issues);
                }
                _ => push_unique(issues, ExportIssue::InvalidAccessor),
            }
        }
        if let Some(idx_id) = prim.get("indices").and_then(JsonValue::as_usize) {
            match self.accessors.get(idx_id) {
                Some(idx_acc)
                    if idx_acc.elem_count == 1
                        && matches!(
                            idx_acc.component_type,
                            COMP_UNSIGNED_BYTE | COMP_UNSIGNED_SHORT | COMP_UNSIGNED_INT
                        ) =>
                {
                    self.check_indices(idx_acc, pos.count, issues);
                }
                _ => push_unique(issues, ExportIssue::InvalidAccessor),
            }
        }
    }
}

fn validate_meshes(root: &JsonValue, ctx: &GltfBuffers<'_>, issues: &mut Vec<ExportIssue>) {
    let Some(meshes) = root.get("meshes").and_then(JsonValue::as_array) else {
        push_unique(issues, ExportIssue::MissingGltfField);
        return;
    };
    let material_count = root
        .get("materials")
        .and_then(JsonValue::as_array)
        .map_or(0, <[JsonValue]>::len);
    for mesh in meshes {
        let Some(prims) = mesh.get("primitives").and_then(JsonValue::as_array) else {
            continue;
        };
        for prim in prims {
            ctx.validate_primitive(prim, material_count, issues);
        }
    }
}

fn validate_graph(root: &JsonValue, issues: &mut Vec<ExportIssue>) {
    let Some(scenes) = root.get("scenes").and_then(JsonValue::as_array) else {
        push_unique(issues, ExportIssue::MissingGltfField);
        return;
    };
    let Some(nodes) = root.get("nodes").and_then(JsonValue::as_array) else {
        push_unique(issues, ExportIssue::MissingGltfField);
        return;
    };
    let mesh_count = root
        .get("meshes")
        .and_then(JsonValue::as_array)
        .map_or(0, <[JsonValue]>::len);
    if let Some(default_scene) = root.get("scene").and_then(JsonValue::as_usize)
        && default_scene >= scenes.len()
    {
        push_unique(issues, ExportIssue::MissingGltfField);
    }
    for scene in scenes {
        if let Some(scene_nodes) = scene.get("nodes").and_then(JsonValue::as_array)
            && scene_nodes
                .iter()
                .any(|n| n.as_usize().is_none_or(|i| i >= nodes.len()))
        {
            push_unique(issues, ExportIssue::MissingGltfField);
        }
    }
    for node in nodes {
        if let Some(mesh_idx) = node.get("mesh").and_then(JsonValue::as_usize)
            && mesh_idx >= mesh_count
        {
            push_unique(issues, ExportIssue::MissingGltfField);
        }
    }
}

pub(super) fn validate_gltf_document(
    root: &JsonValue,
    glb_bin: Option<&[u8]>,
    policy: BufferPolicy,
    issues: &mut Vec<ExportIssue>,
) -> usize {
    let asset_ok = root
        .get("asset")
        .and_then(|a| a.get("version"))
        .and_then(JsonValue::as_str)
        == Some("2.0");
    if !asset_ok {
        push_unique(issues, ExportIssue::MissingGltfField);
    }
    validate_graph(root, issues);
    let owned_buffers = resolve_buffers(root, glb_bin, policy, issues);
    let buffer_lens: Vec<usize> = owned_buffers.iter().map(|(len, _)| *len).collect();
    let views = parse_buffer_views(root, &buffer_lens, issues);
    let accessors = parse_accessors(root, &views, issues);
    let ctx = GltfBuffers {
        glb_bin,
        owned: &owned_buffers,
        views: &views,
        accessors: &accessors,
    };
    validate_meshes(root, &ctx, issues);
    accessors.len()
}

#[must_use]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "internal glTF validator exercised by tests")
)]
pub(crate) fn verify_gltf_bytes(bytes: &[u8]) -> ExportProof {
    let mut issues = Vec::new();
    let byte_len = bytes.len();
    if bytes.is_empty() {
        push_unique(&mut issues, ExportIssue::EmptyInput);
        return ExportProof {
            passed: false,
            format: ExportFormat::Gltf,
            byte_len,
            element_count: 0,
            issues,
        };
    }
    let mut element_count = 0_usize;
    match std::str::from_utf8(bytes) {
        Ok(text) => match JsonParser::new(text.trim_end_matches([' ', '\0'])).parse() {
            Some(root) => {
                element_count =
                    validate_gltf_document(&root, None, BufferPolicy::RequireEmbedded, &mut issues);
            }
            None => push_unique(&mut issues, ExportIssue::InvalidJson),
        },
        Err(_) => push_unique(&mut issues, ExportIssue::InvalidUtf8),
    }
    ExportProof {
        passed: issues.is_empty(),
        format: ExportFormat::Gltf,
        byte_len,
        element_count,
        issues,
    }
}
