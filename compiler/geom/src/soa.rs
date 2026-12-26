use std::io::Read as _;

use ruzstd::decoding::StreamingDecoder;
use ruzstd::encoding::{CompressionLevel, compress_to_vec};

use crate::GeomError;

pub const SOA_MAGIC: [u8; 4] = *b"ARCH";
pub const SOA_VERSION: u32 = 1;
pub const FLAG_ZSTD: u32 = 1;
pub const HEADER_BYTES: usize = 48;
const MAX_PAYLOAD_BYTES: usize = 256 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SoaScene {
    pub entity_count: u32,
    pub boxes: Vec<f64>,
    pub segments: Vec<f64>,
    pub segment_entities: Vec<u32>,
    pub segment_layers: Vec<u16>,
    pub circles: Vec<f64>,
    pub circle_entities: Vec<u32>,
    pub circle_layers: Vec<u16>,
    pub arcs: Vec<f64>,
    pub arc_entities: Vec<u32>,
    pub arc_layers: Vec<u16>,
    pub entity_boxes: Vec<f64>,
    pub entity_layers: Vec<u16>,
}

#[derive(Debug, Clone, Copy)]
struct SoaCounts {
    entities: usize,
    segments: usize,
    circles: usize,
    arcs: usize,
    boxes: usize,
}

impl SoaCounts {
    fn payload_len(self) -> Result<usize, GeomError> {
        let len = section_bytes(self.boxes, 32)
            .and_then(|v| v.checked_add(section_bytes(self.segments, 32)?))
            .and_then(|v| v.checked_add(aligned_section_bytes(self.segments, 4)?))
            .and_then(|v| v.checked_add(aligned_section_bytes(self.segments, 2)?))
            .and_then(|v| v.checked_add(section_bytes(self.circles, 24)?))
            .and_then(|v| v.checked_add(aligned_section_bytes(self.circles, 4)?))
            .and_then(|v| v.checked_add(aligned_section_bytes(self.circles, 2)?))
            .and_then(|v| v.checked_add(section_bytes(self.arcs, 40)?))
            .and_then(|v| v.checked_add(aligned_section_bytes(self.arcs, 4)?))
            .and_then(|v| v.checked_add(aligned_section_bytes(self.arcs, 2)?))
            .and_then(|v| v.checked_add(section_bytes(self.entities, 32)?))
            .and_then(|v| v.checked_add(aligned_section_bytes(self.entities, 2)?))
            .ok_or(GeomError::BadShape("soa payload overflow"))?;
        if len > MAX_PAYLOAD_BYTES {
            return Err(GeomError::BadShape("soa payload exceeds limit"));
        }
        Ok(len)
    }
}

fn section_bytes(count: usize, stride: usize) -> Option<usize> {
    count.checked_mul(stride)
}

fn align8(len: usize) -> Option<usize> {
    len.checked_add(7).map(|v| v & !7)
}

fn aligned_section_bytes(count: usize, elem_size: usize) -> Option<usize> {
    count.checked_mul(elem_size).and_then(align8)
}

fn to_geom_err<T, E>(res: Result<T, E>, msg: &'static str) -> Result<T, GeomError> {
    res.ok().ok_or(GeomError::BadShape(msg))
}

impl SoaScene {
    fn counts(&self) -> Result<SoaCounts, GeomError> {
        let entities = to_geom_err(
            usize::try_from(self.entity_count),
            "soa entity count overflow",
        )?;
        if !self.boxes.len().is_multiple_of(4) {
            return Err(GeomError::BadShape("soa boxes length"));
        }
        if !self.segments.len().is_multiple_of(4) {
            return Err(GeomError::BadShape("soa segments length"));
        }
        if !self.circles.len().is_multiple_of(3) {
            return Err(GeomError::BadShape("soa circles length"));
        }
        if !self.arcs.len().is_multiple_of(5) {
            return Err(GeomError::BadShape("soa arcs length"));
        }
        let boxes = self.boxes.len() / 4;
        let segments = self.segments.len() / 4;
        let circles = self.circles.len() / 3;
        let arcs = self.arcs.len() / 5;
        if self.segment_entities.len() != segments || self.segment_layers.len() != segments {
            return Err(GeomError::BadShape("soa segment metadata length"));
        }
        if self.circle_entities.len() != circles || self.circle_layers.len() != circles {
            return Err(GeomError::BadShape("soa circle metadata length"));
        }
        if self.arc_entities.len() != arcs || self.arc_layers.len() != arcs {
            return Err(GeomError::BadShape("soa arc metadata length"));
        }
        if self.entity_boxes.len() != entities.saturating_mul(4)
            || self.entity_layers.len() != entities
        {
            return Err(GeomError::BadShape("soa entity metadata length"));
        }
        Ok(SoaCounts {
            entities,
            segments,
            circles,
            arcs,
            boxes,
        })
    }
}

fn push_pad8(out: &mut Vec<u8>) {
    let rem = out.len() % 8;
    if rem != 0 {
        out.resize(out.len() + (8 - rem), 0);
    }
}

fn write_f64s(out: &mut Vec<u8>, values: &[f64]) {
    for &v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

fn write_u32s(out: &mut Vec<u8>, values: &[u32]) {
    for &v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    push_pad8(out);
}

fn write_u16s(out: &mut Vec<u8>, values: &[u16]) {
    for &v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
    push_pad8(out);
}

fn to_u32(value: usize) -> Result<u32, GeomError> {
    to_geom_err(u32::try_from(value), "soa count exceeds u32")
}

fn write_header(
    out: &mut Vec<u8>,
    flags: u32,
    counts: SoaCounts,
    uncompressed_len: u64,
) -> Result<(), GeomError> {
    out.extend_from_slice(&SOA_MAGIC);
    out.extend_from_slice(&SOA_VERSION.to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&to_u32(counts.entities)?.to_le_bytes());
    out.extend_from_slice(&to_u32(counts.segments)?.to_le_bytes());
    out.extend_from_slice(&to_u32(counts.circles)?.to_le_bytes());
    out.extend_from_slice(&to_u32(counts.arcs)?.to_le_bytes());
    out.extend_from_slice(&to_u32(counts.boxes)?.to_le_bytes());
    out.extend_from_slice(&uncompressed_len.to_le_bytes());
    out.extend_from_slice(&0_u64.to_le_bytes());
    Ok(())
}

fn write_f64_transposed(out: &mut Vec<u8>, values: &[f64]) {
    let n = values.len();
    let start = out.len();
    out.resize(start + n * 8, 0);
    if let Some(dst) = out.get_mut(start..) {
        for (i, &v) in values.iter().enumerate() {
            let bytes = v.to_le_bytes();
            for (plane, &b) in bytes.iter().enumerate() {
                if let Some(slot) = dst.get_mut(plane * n + i) {
                    *slot = b;
                }
            }
        }
    }
}

fn read_f64_transposed(cursor: &mut &[u8], count: usize) -> Result<Vec<f64>, GeomError> {
    let byte_len = count
        .checked_mul(8)
        .ok_or(GeomError::BadShape("soa f64 count overflow"))?;
    let bytes = take_aligned_slice(cursor, byte_len)?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let mut buf = [0_u8; 8];
        for (plane, slot) in buf.iter_mut().enumerate() {
            *slot = bytes
                .get(plane * count + i)
                .copied()
                .ok_or(GeomError::BadShape("soa transposed f64 slice"))?;
        }
        out.push(f64::from_le_bytes(buf));
    }
    Ok(out)
}

fn write_payload_raw(out: &mut Vec<u8>, scene: &SoaScene) {
    write_f64s(out, &scene.boxes);
    write_f64s(out, &scene.segments);
    write_u32s(out, &scene.segment_entities);
    write_u16s(out, &scene.segment_layers);
    write_f64s(out, &scene.circles);
    write_u32s(out, &scene.circle_entities);
    write_u16s(out, &scene.circle_layers);
    write_f64s(out, &scene.arcs);
    write_u32s(out, &scene.arc_entities);
    write_u16s(out, &scene.arc_layers);
    write_f64s(out, &scene.entity_boxes);
    write_u16s(out, &scene.entity_layers);
}

fn write_payload_zstd(out: &mut Vec<u8>, scene: &SoaScene) {
    write_f64_transposed(out, &scene.boxes);
    write_f64_transposed(out, &scene.segments);
    write_u32s(out, &scene.segment_entities);
    write_u16s(out, &scene.segment_layers);
    write_f64_transposed(out, &scene.circles);
    write_u32s(out, &scene.circle_entities);
    write_u16s(out, &scene.circle_layers);
    write_f64_transposed(out, &scene.arcs);
    write_u32s(out, &scene.arc_entities);
    write_u16s(out, &scene.arc_layers);
    write_f64_transposed(out, &scene.entity_boxes);
    write_u16s(out, &scene.entity_layers);
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "boolean toggle selects raw vs zstd soa frame"
)]
pub fn encode_soa(scene: &SoaScene, compress: bool) -> Result<Vec<u8>, GeomError> {
    let counts = scene.counts()?;
    let payload_len = counts.payload_len()?;
    let uncompressed_u64 = to_geom_err(u64::try_from(payload_len), "soa length overflow")?;
    if !compress {
        let mut out = Vec::with_capacity(HEADER_BYTES + payload_len);
        write_header(&mut out, 0, counts, uncompressed_u64)?;
        write_payload_raw(&mut out, scene);
        return Ok(out);
    }
    let mut raw = Vec::with_capacity(payload_len);
    write_payload_zstd(&mut raw, scene);
    let compressed = compress_to_vec(raw.as_slice(), CompressionLevel::Fastest);
    let mut out = Vec::with_capacity(HEADER_BYTES + compressed.len());
    write_header(&mut out, FLAG_ZSTD, counts, uncompressed_u64)?;
    out.extend_from_slice(&compressed);
    Ok(out)
}

fn take_chunk<const N: usize>(cursor: &mut &[u8]) -> Result<[u8; N], GeomError> {
    let (head, rest) = cursor
        .split_first_chunk::<N>()
        .ok_or(GeomError::BadShape("soa truncated"))?;
    *cursor = rest;
    Ok(*head)
}

fn read_u32_header(cursor: &mut &[u8]) -> Result<u32, GeomError> {
    Ok(u32::from_le_bytes(take_chunk::<4>(cursor)?))
}

fn read_u64_header(cursor: &mut &[u8]) -> Result<u64, GeomError> {
    Ok(u64::from_le_bytes(take_chunk::<8>(cursor)?))
}

fn take_aligned_slice<'a>(cursor: &mut &'a [u8], byte_len: usize) -> Result<&'a [u8], GeomError> {
    let padded = align8(byte_len).ok_or(GeomError::BadShape("soa alignment overflow"))?;
    let (block, rest) = cursor
        .split_at_checked(padded)
        .ok_or(GeomError::BadShape("soa section truncated"))?;
    *cursor = rest;
    block
        .get(..byte_len)
        .ok_or(GeomError::BadShape("soa section slice"))
}

fn read_f64s(cursor: &mut &[u8], count: usize) -> Result<Vec<f64>, GeomError> {
    let byte_len = count
        .checked_mul(8)
        .ok_or(GeomError::BadShape("soa f64 count overflow"))?;
    let bytes = take_aligned_slice(cursor, byte_len)?;
    let (chunks, rem) = bytes.as_chunks::<8>();
    if !rem.is_empty() {
        return Err(GeomError::BadShape("soa f64 alignment"));
    }
    let mut out = Vec::with_capacity(count);
    for chunk in chunks {
        out.push(f64::from_le_bytes(*chunk));
    }
    Ok(out)
}

fn read_u32s(cursor: &mut &[u8], count: usize) -> Result<Vec<u32>, GeomError> {
    let byte_len = count
        .checked_mul(4)
        .ok_or(GeomError::BadShape("soa u32 count overflow"))?;
    let bytes = take_aligned_slice(cursor, byte_len)?;
    let (chunks, rem) = bytes.as_chunks::<4>();
    if !rem.is_empty() {
        return Err(GeomError::BadShape("soa u32 alignment"));
    }
    let mut out = Vec::with_capacity(count);
    for chunk in chunks {
        out.push(u32::from_le_bytes(*chunk));
    }
    Ok(out)
}

fn read_u16s(cursor: &mut &[u8], count: usize) -> Result<Vec<u16>, GeomError> {
    let byte_len = count
        .checked_mul(2)
        .ok_or(GeomError::BadShape("soa u16 count overflow"))?;
    let bytes = take_aligned_slice(cursor, byte_len)?;
    let (chunks, rem) = bytes.as_chunks::<2>();
    if !rem.is_empty() {
        return Err(GeomError::BadShape("soa u16 alignment"));
    }
    let mut out = Vec::with_capacity(count);
    for chunk in chunks {
        out.push(u16::from_le_bytes(*chunk));
    }
    Ok(out)
}

fn decode_zstd(compressed: &[u8], expected_len: usize) -> Result<Vec<u8>, GeomError> {
    let mut decoder = to_geom_err(StreamingDecoder::new(compressed), "soa invalid zstd stream")?;
    let cap = to_geom_err(
        u64::try_from(expected_len.saturating_add(1)),
        "soa length overflow",
    )?;
    let mut out = Vec::with_capacity(expected_len);
    let mut bounded = (&mut decoder).take(cap);
    to_geom_err(bounded.read_to_end(&mut out), "soa corrupt zstd frame")?;
    if out.len() != expected_len {
        return Err(GeomError::BadShape("soa zstd length mismatch"));
    }
    Ok(out)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FloatLayout {
    Interleaved,
    Transposed,
}

fn parse_payload(
    mut payload: &[u8],
    counts: SoaCounts,
    entity_count: u32,
    layout: FloatLayout,
) -> Result<SoaScene, GeomError> {
    let read_floats = |cursor: &mut &[u8], n: usize| match layout {
        FloatLayout::Transposed => read_f64_transposed(cursor, n),
        FloatLayout::Interleaved => read_f64s(cursor, n),
    };
    let boxes = read_floats(&mut payload, counts.boxes.saturating_mul(4))?;
    let segments = read_floats(&mut payload, counts.segments.saturating_mul(4))?;
    let segment_entities = read_u32s(&mut payload, counts.segments)?;
    let segment_layers = read_u16s(&mut payload, counts.segments)?;
    let circles = read_floats(&mut payload, counts.circles.saturating_mul(3))?;
    let circle_entities = read_u32s(&mut payload, counts.circles)?;
    let circle_layers = read_u16s(&mut payload, counts.circles)?;
    let arcs = read_floats(&mut payload, counts.arcs.saturating_mul(5))?;
    let arc_entities = read_u32s(&mut payload, counts.arcs)?;
    let arc_layers = read_u16s(&mut payload, counts.arcs)?;
    let entity_boxes = read_floats(&mut payload, counts.entities.saturating_mul(4))?;
    let entity_layers = read_u16s(&mut payload, counts.entities)?;
    if !payload.is_empty() {
        return Err(GeomError::BadShape("soa trailing payload bytes"));
    }
    Ok(SoaScene {
        entity_count,
        boxes,
        segments,
        segment_entities,
        segment_layers,
        circles,
        circle_entities,
        circle_layers,
        arcs,
        arc_entities,
        arc_layers,
        entity_boxes,
        entity_layers,
    })
}

pub fn decode_soa(bytes: &[u8]) -> Result<SoaScene, GeomError> {
    let mut cursor = bytes;
    let magic = take_chunk::<4>(&mut cursor)?;
    if magic != SOA_MAGIC {
        return Err(GeomError::BadShape("soa bad magic"));
    }
    let version = read_u32_header(&mut cursor)?;
    if version != SOA_VERSION {
        return Err(GeomError::Unsupported("soa version"));
    }
    let flags = read_u32_header(&mut cursor)?;
    if flags & !FLAG_ZSTD != 0 {
        return Err(GeomError::Unsupported("soa flags"));
    }
    let entity_count = read_u32_header(&mut cursor)?;
    let segment_count = read_u32_header(&mut cursor)?;
    let circle_count = read_u32_header(&mut cursor)?;
    let arc_count = read_u32_header(&mut cursor)?;
    let box_count = read_u32_header(&mut cursor)?;
    let uncompressed_len = read_u64_header(&mut cursor)?;
    let _reserved = read_u64_header(&mut cursor)?;

    let to_usize = |v: u32| -> Result<usize, GeomError> {
        to_geom_err(usize::try_from(v), "soa count overflow")
    };
    let counts = SoaCounts {
        entities: to_usize(entity_count)?,
        segments: to_usize(segment_count)?,
        circles: to_usize(circle_count)?,
        arcs: to_usize(arc_count)?,
        boxes: to_usize(box_count)?,
    };
    let expected_len = counts.payload_len()?;
    let declared_len = to_geom_err(
        usize::try_from(uncompressed_len),
        "soa declared length overflow",
    )?;
    if declared_len != expected_len {
        return Err(GeomError::BadShape("soa payload length mismatch"));
    }
    if flags & FLAG_ZSTD != 0 {
        let decompressed = decode_zstd(cursor, expected_len)?;
        parse_payload(&decompressed, counts, entity_count, FloatLayout::Transposed)
    } else {
        if cursor.len() != expected_len {
            return Err(GeomError::BadShape("soa raw payload length mismatch"));
        }
        parse_payload(cursor, counts, entity_count, FloatLayout::Interleaved)
    }
}
