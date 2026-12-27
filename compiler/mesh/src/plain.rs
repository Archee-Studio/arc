use std::fmt::Write as _;

use arc_solid::V3;

use crate::skin::Skin;

const FX_K: u64 = 0x517c_c1b7_2722_0a95;
const EMPTY_SLOT: u32 = u32::MAX;
const B64_ENCODE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn corners(skin: &Skin) -> impl Iterator<Item = [V3; 3]> + '_ {
    let at = |index: usize| skin.points.get(index).copied().unwrap_or_default();
    skin.faces.iter().map(move |face| face.map(at))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "STL and GLB store 32-bit numbers and the standard library has no other way down"
)]
const fn small(value: f64) -> f32 {
    value as f32
}

fn finite_small(value: f64) -> f32 {
    let out = small(value);
    if !out.is_finite() || out.to_bits() == (-0.0_f32).to_bits() {
        0.0
    } else {
        out
    }
}

const fn unit_rot(p: V3) -> V3 {
    V3::new(p.x, p.z, -p.y)
}

fn count(size: usize) -> u32 {
    u32::try_from(size).unwrap_or(u32::MAX)
}

fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let mut buf = [0_u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    let _written = write!(out, "\\u{unit:04x}");
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn pack_v3_le(v: V3) -> [u8; 12] {
    let [x0, x1, x2, x3] = finite_small(v.x).to_le_bytes();
    let [y0, y1, y2, y3] = finite_small(v.y).to_le_bytes();
    let [z0, z1, z2, z3] = finite_small(v.z).to_le_bytes();
    [x0, x1, x2, x3, y0, y1, y2, y3, z0, z1, z2, z3]
}

const fn stl_record(n: [u8; 12], a: [u8; 12], b: [u8; 12], c: [u8; 12]) -> [u8; 50] {
    [
        n[0], n[1], n[2], n[3], n[4], n[5], n[6], n[7], n[8], n[9], n[10], n[11], a[0], a[1], a[2],
        a[3], a[4], a[5], a[6], a[7], a[8], a[9], a[10], a[11], b[0], b[1], b[2], b[3], b[4], b[5],
        b[6], b[7], b[8], b[9], b[10], b[11], c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7], c[8],
        c[9], c[10], c[11], 0, 0,
    ]
}

#[must_use]
pub fn stl(parts: &[(String, Skin)]) -> Vec<u8> {
    let total: usize = parts.iter().map(|(_, skin)| skin.faces.len()).sum();
    let mut out = Vec::with_capacity(84_usize.saturating_add(total.saturating_mul(50)));
    let mut header = [b' '; 84];
    let maker = concat!("arc ", env!("CARGO_PKG_VERSION")).as_bytes();
    if let Some(name) = header.get_mut(..maker.len()) {
        name.copy_from_slice(maker);
    }
    if let Some(cnt) = header.get_mut(80..84) {
        cnt.copy_from_slice(&count(total).to_le_bytes());
    }
    out.extend_from_slice(&header);
    let mut packed_pts: Vec<[u8; 12]> = Vec::new();
    let zero_p = [0_u8; 12];
    for (_, skin) in parts {
        let reuse =
            !skin.points.is_empty() && skin.points.len() <= skin.faces.len().saturating_mul(2);
        if reuse {
            packed_pts.clear();
            packed_pts.reserve(skin.points.len());
            for &p in &skin.points {
                packed_pts.push(pack_v3_le(p));
            }
        }
        for &[ia, ib, ic] in &skin.faces {
            let a = skin.points.get(ia).copied().unwrap_or_default();
            let b = skin.points.get(ib).copied().unwrap_or_default();
            let c = skin.points.get(ic).copied().unwrap_or_default();
            let n = pack_v3_le((b - a).cross(c - a).unit());
            let (pa, pb, pc) = if reuse {
                (
                    packed_pts.get(ia).copied().unwrap_or(zero_p),
                    packed_pts.get(ib).copied().unwrap_or(zero_p),
                    packed_pts.get(ic).copied().unwrap_or(zero_p),
                )
            } else {
                (pack_v3_le(a), pack_v3_le(b), pack_v3_le(c))
            };
            out.extend_from_slice(&stl_record(n, pa, pb, pc));
        }
    }
    out
}

#[must_use]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "internal ASCII STL helper exercised by tests")
)]
pub(crate) fn stl_ascii(parts: &[(String, Skin)]) -> Vec<u8> {
    let total: usize = parts.iter().map(|(_, skin)| skin.faces.len()).sum();
    let mut out = String::with_capacity(24_usize.saturating_add(total.saturating_mul(220)));
    out.push_str("solid arc\n");
    for (_, skin) in parts {
        for [a, b, c] in corners(skin) {
            let n = (b - a).cross(c - a).unit();
            let _written = write!(
                out,
                "  facet normal {} {} {}\n    outer loop\n      vertex {} {} {}\n      vertex {} {} {}\n      vertex {} {} {}\n    endloop\n  endfacet\n",
                finite_small(n.x),
                finite_small(n.y),
                finite_small(n.z),
                finite_small(a.x),
                finite_small(a.y),
                finite_small(a.z),
                finite_small(b.x),
                finite_small(b.y),
                finite_small(b.z),
                finite_small(c.x),
                finite_small(c.y),
                finite_small(c.z),
            );
        }
    }
    out.push_str("endsolid arc\n");
    out.into_bytes()
}

enum BufferMode {
    External,
    Embedded,
}

fn base64_encode_into(bytes: &[u8], out: &mut Vec<u8>) {
    let ch = |idx: u8| {
        B64_ENCODE
            .get(usize::from(idx & 0x3f))
            .copied()
            .unwrap_or(b'=')
    };
    let enc_len = bytes.len().div_ceil(3).saturating_mul(4);
    let start = out.len();
    out.resize(start.saturating_add(enc_len), 0);
    let Some(dst) = out.get_mut(start..) else {
        return;
    };
    let (in_chunks, rest) = bytes.as_chunks::<3>();
    let Some((body_dst, out_rem)) = dst.split_at_mut_checked(in_chunks.len().saturating_mul(4))
    else {
        return;
    };
    let (out_chunks, _) = body_dst.as_chunks_mut::<4>();
    for (&[a, b, c], slot) in in_chunks.iter().zip(out_chunks) {
        *slot = [
            ch(a >> 2),
            ch(((a & 0x03) << 4) | (b >> 4)),
            ch(((b & 0x0f) << 2) | (c >> 6)),
            ch(c & 0x3f),
        ];
    }
    if let Some([o0, o1, o2, o3]) = out_rem.get_mut(..4) {
        match *rest {
            [a] => {
                *o0 = ch(a >> 2);
                *o1 = ch((a & 0x03) << 4);
                *o2 = b'=';
                *o3 = b'=';
            }
            [a, b] => {
                *o0 = ch(a >> 2);
                *o1 = ch(((a & 0x03) << 4) | (b >> 4));
                *o2 = ch((b & 0x0f) << 2);
                *o3 = b'=';
            }
            _ => {}
        }
    }
}

#[cfg(test)]
pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    let mut out = Vec::with_capacity(bytes.len().div_ceil(3).saturating_mul(4));
    base64_encode_into(bytes, &mut out);
    String::from_utf8(out).unwrap_or_default()
}

fn buffer_json(data: &[u8], mode: BufferMode) -> Vec<u8> {
    match mode {
        BufferMode::Embedded => {
            let prefix = format!(
                "{{\"byteLength\":{},\"uri\":\"data:application/octet-stream;base64,",
                data.len()
            );
            let enc_len = data.len().div_ceil(3).saturating_mul(4);
            let mut out =
                Vec::with_capacity(prefix.len().saturating_add(enc_len).saturating_add(2));
            out.extend_from_slice(prefix.as_bytes());
            base64_encode_into(data, &mut out);
            out.extend_from_slice(b"\"}");
            out
        }
        BufferMode::External => format!("{{\"byteLength\":{}}}", data.len()).into_bytes(),
    }
}

struct PackedMesh {
    spots: Vec<u8>,
    normals: Vec<u8>,
    indices: Vec<u8>,
    vertex_count: usize,
    index_count: usize,
    face_count: usize,
    surface_count: usize,
    index_component: u16,
    low: [f32; 3],
    high: [f32; 3],
}

fn push_vec3_bits(out: &mut Vec<u8>, v: [u32; 3]) {
    let [a, b, c] = v.map(u32::to_le_bytes);
    out.extend_from_slice(&[
        a[0], a[1], a[2], a[3], b[0], b[1], b[2], b[3], c[0], c[1], c[2], c[3],
    ]);
}

fn read_u32_le(bytes: &[u8], at: usize) -> u32 {
    bytes
        .get(at..at.saturating_add(4))
        .and_then(|s| s.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

fn read_vec3_bits(bytes: &[u8], idx: usize) -> [u32; 3] {
    let base = idx.saturating_mul(12);
    [
        read_u32_le(bytes, base),
        read_u32_le(bytes, base.saturating_add(4)),
        read_u32_le(bytes, base.saturating_add(8)),
    ]
}

fn hash_vertex(pos: [u32; 3], norm: [u32; 3]) -> u64 {
    let a = u64::from(pos[0]) | (u64::from(pos[1]) << 32);
    let b = u64::from(pos[2]) | (u64::from(norm[0]) << 32);
    let c = u64::from(norm[1]) | (u64::from(norm[2]) << 32);
    let mut h = a.wrapping_mul(FX_K);
    h = h.rotate_left(5) ^ b;
    h = h.wrapping_mul(FX_K);
    h = h.rotate_left(5) ^ c;
    h.wrapping_mul(FX_K)
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::as_conversions,
    reason = "hash index is immediately masked by a power-of-two table length"
)]
fn slot_of(hash: u64, mask: usize) -> usize {
    (hash as usize) & mask
}

struct VertexTable {
    slots: Vec<u32>,
    mask: usize,
}

impl VertexTable {
    fn with_faces(faces: usize) -> Self {
        let cap = faces.saturating_mul(2).max(16).next_power_of_two();
        Self {
            slots: vec![EMPTY_SLOT; cap],
            mask: cap.saturating_sub(1),
        }
    }

    fn grow(&mut self, spots: &[u8], normals: &[u8], vcount: usize) {
        let new_cap = self.slots.len().saturating_mul(2).max(16);
        let mask = new_cap.saturating_sub(1);
        let mut next = vec![EMPTY_SLOT; new_cap];
        for i in 0..vcount {
            let p = read_vec3_bits(spots, i);
            let n = read_vec3_bits(normals, i);
            let mut slot = slot_of(hash_vertex(p, n), mask);
            while next.get(slot).copied().unwrap_or(EMPTY_SLOT) != EMPTY_SLOT {
                slot = slot.wrapping_add(1) & mask;
            }
            if let Some(cell) = next.get_mut(slot) {
                *cell = count(i);
            }
        }
        self.slots = next;
        self.mask = mask;
    }

    fn find_or_insert_slot(
        &mut self,
        pos_bits: [u32; 3],
        norm_bits: [u32; 3],
        spots: &[u8],
        normals: &[u8],
        vcount: usize,
    ) -> Result<u32, usize> {
        if vcount.saturating_add(1).saturating_mul(10) >= self.slots.len().saturating_mul(7) {
            self.grow(spots, normals, vcount);
        }
        let mask = self.mask;
        let mut slot = slot_of(hash_vertex(pos_bits, norm_bits), mask);
        loop {
            let entry = self.slots.get(slot).copied().unwrap_or(EMPTY_SLOT);
            if entry == EMPTY_SLOT {
                return Err(slot);
            }
            let idx = usize::try_from(entry).unwrap_or(0);
            if read_vec3_bits(spots, idx) == pos_bits && read_vec3_bits(normals, idx) == norm_bits {
                return Ok(entry);
            }
            slot = slot.wrapping_add(1) & mask;
        }
    }
}

pub(crate) fn pack_indices(indices: &[u32], vertex_count: usize) -> (Vec<u8>, u16) {
    if vertex_count <= usize::from(u16::MAX) {
        let mut bytes = Vec::with_capacity(indices.len().saturating_mul(2));
        for &idx in indices {
            bytes.extend_from_slice(&u16::try_from(idx).unwrap_or(u16::MAX).to_le_bytes());
        }
        (bytes, 5123)
    } else {
        let mut bytes = Vec::with_capacity(indices.len().saturating_mul(4));
        for &idx in indices {
            bytes.extend_from_slice(&idx.to_le_bytes());
        }
        (bytes, 5125)
    }
}

fn pack_skin(skin: &Skin) -> PackedMesh {
    let face_count = skin.faces.len();
    if face_count == 0 {
        return PackedMesh {
            spots: Vec::new(),
            normals: Vec::new(),
            indices: Vec::new(),
            vertex_count: 0,
            index_count: 0,
            face_count: 0,
            surface_count: skin.surfaces.len(),
            index_component: 5123,
            low: [0.0; 3],
            high: [0.0; 3],
        };
    }
    let turn = |p: V3| unit_rot(p) * 1e-3;
    let mut table = VertexTable::with_faces(face_count);
    let mut spots = Vec::with_capacity(face_count.saturating_mul(12));
    let mut normals = Vec::with_capacity(face_count.saturating_mul(12));
    let mut raw_indices = Vec::with_capacity(face_count.saturating_mul(3));
    let mut low = [f32::MAX; 3];
    let mut high = [f32::MIN; 3];
    let mut vertex_count = 0_usize;
    for [a, b, c] in corners(skin) {
        let n = unit_rot((b - a).cross(c - a).unit());
        let norm = [finite_small(n.x), finite_small(n.y), finite_small(n.z)];
        let norm_bits = norm.map(f32::to_bits);
        for p in [a, b, c].map(turn) {
            let pos = [finite_small(p.x), finite_small(p.y), finite_small(p.z)];
            let pos_bits = pos.map(f32::to_bits);
            let idx = match table.find_or_insert_slot(
                pos_bits,
                norm_bits,
                &spots,
                &normals,
                vertex_count,
            ) {
                Ok(existing) => existing,
                Err(slot) => {
                    let next = count(vertex_count);
                    if let Some(cell) = table.slots.get_mut(slot) {
                        *cell = next;
                    }
                    push_vec3_bits(&mut spots, pos_bits);
                    push_vec3_bits(&mut normals, norm_bits);
                    for (lo, value) in low.iter_mut().zip(pos) {
                        *lo = lo.min(value);
                    }
                    for (hi, value) in high.iter_mut().zip(pos) {
                        *hi = hi.max(value);
                    }
                    vertex_count = vertex_count.saturating_add(1);
                    next
                }
            };
            raw_indices.push(idx);
        }
    }
    if vertex_count == 0 {
        low = [0.0; 3];
        high = [0.0; 3];
    }
    let index_count = raw_indices.len();
    let (indices, index_component) = pack_indices(&raw_indices, vertex_count);
    PackedMesh {
        spots,
        normals,
        indices,
        vertex_count,
        index_count,
        face_count,
        surface_count: skin.surfaces.len(),
        index_component,
        low,
        high,
    }
}

fn scene(parts: &[(String, Skin)], mode: BufferMode) -> (Vec<u8>, Vec<u8>) {
    let mut data: Vec<u8> = Vec::new();
    let (mut views, mut access, mut meshes, mut nodes) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (index, (name, skin)) in parts.iter().enumerate() {
        let packed = pack_skin(skin);
        let escaped_name = json_string(name);
        data.reserve(
            packed
                .spots
                .len()
                .saturating_add(packed.normals.len())
                .saturating_add(packed.indices.len())
                .saturating_add(3),
        );
        for (bytes, limits) in [
            (
                &packed.spots,
                format!(",\"min\":{:?},\"max\":{:?}", packed.low, packed.high),
            ),
            (&packed.normals, String::new()),
        ] {
            access.push(format!(
                "{{\"bufferView\":{},\"componentType\":5126,\"count\":{},\"type\":\"VEC3\"{limits}}}",
                views.len(),
                packed.vertex_count
            ));
            views.push(format!(
                "{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{},\"target\":34962}}",
                data.len(),
                bytes.len()
            ));
            data.extend_from_slice(bytes);
        }
        access.push(format!(
            "{{\"bufferView\":{},\"componentType\":{},\"count\":{},\"type\":\"SCALAR\"}}",
            views.len(),
            packed.index_component,
            packed.index_count
        ));
        views.push(format!(
            "{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{},\"target\":34963}}",
            data.len(),
            packed.indices.len()
        ));
        data.extend_from_slice(&packed.indices);
        while !data.len().is_multiple_of(4) {
            data.push(0);
        }
        meshes.push(format!(
            "{{\"name\":{escaped_name},\"primitives\":[{{\"attributes\":{{\"POSITION\":{},\"NORMAL\":{}}},\"indices\":{},\"material\":0}}]}}",
            3 * index,
            3 * index + 1,
            3 * index + 2
        ));
        nodes.push(format!(
            "{{\"name\":{escaped_name},\"mesh\":{index},\"extras\":{{\"faceCount\":{},\"vertexCount\":{},\"surfaceCount\":{},\"units\":\"m\",\"sourceUnits\":\"mm\"}}}}",
            packed.face_count, packed.vertex_count, packed.surface_count
        ));
    }
    let all: Vec<String> = (0..parts.len()).map(|index| index.to_string()).collect();
    let buffer = buffer_json(&data, mode);
    let prefix = format!(
        "{{\"asset\":{{\"version\":\"2.0\",\"generator\":\"arc {}\"}},\"scene\":0,\"scenes\":[{{\"name\":\"scene\",\"nodes\":[{}],\"extras\":{{\"units\":\"m\",\"sourceUnits\":\"mm\",\"partCount\":{}}}}}],\"nodes\":[{}],\"meshes\":[{}],\"materials\":[{{\"name\":\"arc-default\",\"doubleSided\":false,\"pbrMetallicRoughness\":{{\"baseColorFactor\":[0.72,0.74,0.77,1.0],\"metallicFactor\":0.3,\"roughnessFactor\":0.5}}}}],\"accessors\":[{}],\"bufferViews\":[{}],\"buffers\":[",
        env!("CARGO_PKG_VERSION"),
        all.join(","),
        parts.len(),
        nodes.join(","),
        meshes.join(","),
        access.join(","),
        views.join(","),
    );
    let mut json = Vec::with_capacity(prefix.len().saturating_add(buffer.len()).saturating_add(5));
    json.extend_from_slice(prefix.as_bytes());
    json.extend_from_slice(&buffer);
    json.extend_from_slice(b"]}");
    (json, data)
}

#[must_use]
pub fn glb(parts: &[(String, Skin)]) -> Vec<u8> {
    let (mut json, data) = scene(parts, BufferMode::External);
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let mut out = Vec::with_capacity(
        28_usize
            .saturating_add(json.len())
            .saturating_add(data.len()),
    );
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2_u32.to_le_bytes());
    out.extend_from_slice(&count(28 + json.len() + data.len()).to_le_bytes());
    out.extend_from_slice(&count(json.len()).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json);
    out.extend_from_slice(&count(data.len()).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&data);
    out
}

#[must_use]
pub fn gltf(parts: &[(String, Skin)]) -> Vec<u8> {
    let (json, _data) = scene(parts, BufferMode::Embedded);
    json
}
