use crate::front::provenance::error::ProvenanceError;
use crate::front::provenance::graph::{ProvId, ProvenanceGraph};
use crate::front::provenance::norm_ref::NormRef;
use crate::front::provenance::origin::Origin;

pub const PROVENANCE_MAGIC: [u8; 4] = *b"APRV";
pub const PROVENANCE_SECTION_KIND: u16 = 0x15;
pub const PROVENANCE_SCHEMA_VERSION: u16 = 1;
pub const PROVENANCE_FORMAT_MAJOR: u16 = 0;
pub const PROVENANCE_FORMAT_MINOR: u16 = 1;
pub const PROVENANCE_FORMAT_PATCH: u16 = 0;
pub const PROVENANCE_DOMAIN: &str = "arc.provenance.0.1.0";

const HEADER_BYTES: usize = 16;
const DIGEST_BYTES: usize = 32;
const TAG_GIVEN: u8 = 0;
const TAG_MEASURED: u8 = 1;
const TAG_ASSUMED: u8 = 2;
const TAG_NORMATIVE: u8 = 3;
const TAG_DERIVED: u8 = 4;

fn hash_payload(payload: &[u8]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    let domain_bytes = PROVENANCE_DOMAIN.as_bytes();
    let domain_len = u32::try_from(domain_bytes.len()).unwrap_or(0);
    hasher.update(&domain_len.to_le_bytes());
    hasher.update(domain_bytes);
    hasher.update(payload);
    *hasher.finalize().as_bytes()
}

fn write_string(out: &mut Vec<u8>, value: &str) -> Result<(), ProvenanceError> {
    let bytes = value.as_bytes();
    let len = u32::try_from(bytes.len()).map_err(|_overflow| ProvenanceError::EdgeCapacityExceeded)?;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

fn write_opt_string(out: &mut Vec<u8>, value: Option<&str>) -> Result<(), ProvenanceError> {
    match value {
        Some(text) => {
            out.push(1);
            write_string(out, text)?;
        }
        None => out.push(0),
    }
    Ok(())
}

pub fn encode_provenance(graph: &ProvenanceGraph) -> Result<Vec<u8>, ProvenanceError> {
    let node_count =
        u32::try_from(graph.origins.len()).map_err(|_overflow| ProvenanceError::NodeCapacityExceeded)?;
    let edge_count = u32::try_from(graph.upstream_edges.len())
        .map_err(|_overflow| ProvenanceError::EdgeCapacityExceeded)?;

    let mut payload = Vec::new();
    payload.extend_from_slice(&PROVENANCE_MAGIC);
    payload.extend_from_slice(&PROVENANCE_SECTION_KIND.to_le_bytes());
    payload.extend_from_slice(&PROVENANCE_SCHEMA_VERSION.to_le_bytes());
    payload.extend_from_slice(&PROVENANCE_FORMAT_MAJOR.to_le_bytes());
    payload.extend_from_slice(&PROVENANCE_FORMAT_MINOR.to_le_bytes());
    payload.extend_from_slice(&PROVENANCE_FORMAT_PATCH.to_le_bytes());
    payload.extend_from_slice(&0u16.to_le_bytes());
    payload.extend_from_slice(&node_count.to_le_bytes());
    payload.extend_from_slice(&edge_count.to_le_bytes());

    for origin in &graph.origins {
        match origin {
            Origin::Given(text) => {
                payload.push(TAG_GIVEN);
                write_string(&mut payload, text)?;
            }
            Origin::Measured {
                reading,
                instrument,
            } => {
                payload.push(TAG_MEASURED);
                write_string(&mut payload, reading)?;
                write_opt_string(&mut payload, instrument.as_deref())?;
            }
            Origin::Assumed(text) => {
                payload.push(TAG_ASSUMED);
                write_string(&mut payload, text)?;
            }
            Origin::Normative(reference) => {
                payload.push(TAG_NORMATIVE);
                write_string(&mut payload, &reference.body)?;
                write_string(&mut payload, &reference.code)?;
                write_opt_string(&mut payload, reference.edition.as_deref())?;
                write_opt_string(&mut payload, reference.clause.as_deref())?;
                match reference.source_digest {
                    Some(digest) => {
                        payload.push(1);
                        payload.extend_from_slice(&digest);
                    }
                    None => payload.push(0),
                }
            }
            Origin::Derived => payload.push(TAG_DERIVED),
        }
    }

    for &offset in &graph.upstream_offsets {
        payload.extend_from_slice(&offset.to_le_bytes());
    }
    for &edge in &graph.upstream_edges {
        payload.extend_from_slice(&edge.0.to_le_bytes());
    }

    let digest = hash_payload(&payload);
    payload.extend_from_slice(&digest);
    Ok(payload)
}

pub fn provenance_digest(graph: &ProvenanceGraph) -> Result<[u8; 32], ProvenanceError> {
    let encoded = encode_provenance(graph)?;
    let split = encoded.len().saturating_sub(DIGEST_BYTES);
    let payload = encoded.get(..split).ok_or(ProvenanceError::Truncated {
        need: HEADER_BYTES.saturating_add(DIGEST_BYTES),
        got: encoded.len(),
    })?;
    Ok(hash_payload(payload))
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], ProvenanceError> {
        let end = self.pos.checked_add(len).ok_or(ProvenanceError::Truncated {
            need: usize::MAX,
            got: self.bytes.len(),
        })?;
        let slice = self.bytes.get(self.pos..end).ok_or(ProvenanceError::Truncated {
            need: end,
            got: self.bytes.len(),
        })?;
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> Result<u8, ProvenanceError> {
        let slice = self.take(1)?;
        slice.first().copied().ok_or(ProvenanceError::Truncated {
            need: self.pos,
            got: self.bytes.len(),
        })
    }

    fn read_u16(&mut self) -> Result<u16, ProvenanceError> {
        let slice = self.take(2)?;
        let arr: [u8; 2] = slice.try_into().map_err(|_len_err| ProvenanceError::Truncated {
            need: self.pos,
            got: self.bytes.len(),
        })?;
        Ok(u16::from_le_bytes(arr))
    }

    fn read_u32(&mut self) -> Result<u32, ProvenanceError> {
        let slice = self.take(4)?;
        let arr: [u8; 4] = slice.try_into().map_err(|_len_err| ProvenanceError::Truncated {
            need: self.pos,
            got: self.bytes.len(),
        })?;
        Ok(u32::from_le_bytes(arr))
    }

    fn read_digest(&mut self) -> Result<[u8; 32], ProvenanceError> {
        let slice = self.take(32)?;
        slice.try_into().map_err(|_len_err| ProvenanceError::Truncated {
            need: self.pos,
            got: self.bytes.len(),
        })
    }

    fn read_string(&mut self) -> Result<String, ProvenanceError> {
        let len_u32 = self.read_u32()?;
        let len = usize::try_from(len_u32).map_err(|_overflow| ProvenanceError::Truncated {
            need: usize::MAX,
            got: self.bytes.len(),
        })?;
        let slice = self.take(len)?;
        std::str::from_utf8(slice)
            .map(ToOwned::to_owned)
            .map_err(|err| ProvenanceError::InvalidUtf8(err.to_string()))
    }

    fn read_opt_string(&mut self) -> Result<Option<String>, ProvenanceError> {
        match self.read_u8()? {
            0 => Ok(None),
            1 => Ok(Some(self.read_string()?)),
            other => Err(ProvenanceError::InvalidOptionFlag(other)),
        }
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }
}

pub fn decode_provenance(bytes: &[u8]) -> Result<ProvenanceGraph, ProvenanceError> {
    let min_len = HEADER_BYTES.saturating_add(8).saturating_add(DIGEST_BYTES);
    if bytes.len() < min_len {
        return Err(ProvenanceError::Truncated {
            need: min_len,
            got: bytes.len(),
        });
    }

    let split = bytes.len().saturating_sub(DIGEST_BYTES);
    let payload = bytes.get(..split).ok_or(ProvenanceError::Truncated {
        need: min_len,
        got: bytes.len(),
    })?;
    let expected_slice = bytes.get(split..).ok_or(ProvenanceError::Truncated {
        need: bytes.len(),
        got: bytes.len(),
    })?;
    let expected: [u8; 32] = expected_slice
        .try_into()
        .map_err(|_len_err| ProvenanceError::Truncated {
            need: bytes.len(),
            got: bytes.len(),
        })?;
    if hash_payload(payload) != expected {
        return Err(ProvenanceError::DigestMismatch);
    }

    let mut cur = Cursor::new(payload);
    if cur.take(4)? != PROVENANCE_MAGIC {
        return Err(ProvenanceError::InvalidMagic);
    }
    let kind = cur.read_u16()?;
    if kind != PROVENANCE_SECTION_KIND {
        return Err(ProvenanceError::InvalidSectionKind(kind));
    }
    let schema_ver = cur.read_u16()?;
    if schema_ver != PROVENANCE_SCHEMA_VERSION {
        return Err(ProvenanceError::UnsupportedSchemaVersion(schema_ver));
    }
    let major = cur.read_u16()?;
    let minor = cur.read_u16()?;
    let patch = cur.read_u16()?;
    if (major, minor, patch) != (
        PROVENANCE_FORMAT_MAJOR,
        PROVENANCE_FORMAT_MINOR,
        PROVENANCE_FORMAT_PATCH,
    ) {
        return Err(ProvenanceError::UnsupportedFormatVersion(major, minor, patch));
    }
    let reserved = cur.read_u16()?;
    if reserved != 0 {
        return Err(ProvenanceError::NonZeroReserved(reserved));
    }

    let node_count_u32 = cur.read_u32()?;
    let edge_count_u32 = cur.read_u32()?;
    let node_count =
        usize::try_from(node_count_u32).map_err(|_overflow| ProvenanceError::NodeCapacityExceeded)?;
    let edge_count =
        usize::try_from(edge_count_u32).map_err(|_overflow| ProvenanceError::EdgeCapacityExceeded)?;

    let mut origins = Vec::with_capacity(node_count.min(1024));
    for _ in 0..node_count {
        let tag = cur.read_u8()?;
        let origin = match tag {
            TAG_GIVEN => Origin::Given(cur.read_string()?),
            TAG_MEASURED => Origin::Measured {
                reading: cur.read_string()?,
                instrument: cur.read_opt_string()?,
            },
            TAG_ASSUMED => Origin::Assumed(cur.read_string()?),
            TAG_NORMATIVE => {
                let body = cur.read_string()?;
                let code = cur.read_string()?;
                let edition = cur.read_opt_string()?;
                let clause = cur.read_opt_string()?;
                let source_digest = match cur.read_u8()? {
                    0 => None,
                    1 => Some(cur.read_digest()?),
                    other => return Err(ProvenanceError::InvalidOptionFlag(other)),
                };
                Origin::Normative(NormRef {
                    body,
                    code,
                    edition,
                    clause,
                    source_digest,
                })
            }
            TAG_DERIVED => Origin::Derived,
            other => return Err(ProvenanceError::InvalidOriginTag(other)),
        };
        origins.push(origin);
    }

    let offsets_len = node_count
        .checked_add(1)
        .ok_or(ProvenanceError::NodeCapacityExceeded)?;
    let mut upstream_offsets = Vec::with_capacity(offsets_len.min(1025));
    let mut prev_offset = 0u32;
    for idx in 0..offsets_len {
        let offset = cur.read_u32()?;
        if (idx == 0 && offset != 0) || offset < prev_offset || offset > edge_count_u32 {
            return Err(ProvenanceError::InvalidCsrOffsets(idx));
        }
        prev_offset = offset;
        upstream_offsets.push(offset);
    }
    if prev_offset != edge_count_u32 {
        return Err(ProvenanceError::InvalidCsrOffsets(offsets_len.saturating_sub(1)));
    }

    let mut upstream_edges = Vec::with_capacity(edge_count.min(4096));
    for _ in 0..edge_count {
        let dep = cur.read_u32()?;
        if dep >= node_count_u32 {
            return Err(ProvenanceError::InvalidNodeId(dep, node_count));
        }
        upstream_edges.push(ProvId(dep));
    }

    if cur.remaining() != 0 {
        return Err(ProvenanceError::TrailingBytes(cur.remaining()));
    }

    for node_idx in 0..node_count {
        let node_u32 =
            u32::try_from(node_idx).map_err(|_overflow| ProvenanceError::NodeCapacityExceeded)?;
        let start = upstream_offsets
            .get(node_idx)
            .copied()
            .and_then(|v| usize::try_from(v).ok())
            .ok_or(ProvenanceError::InvalidCsrOffsets(node_idx))?;
        let end = upstream_offsets
            .get(node_idx.saturating_add(1))
            .copied()
            .and_then(|v| usize::try_from(v).ok())
            .ok_or(ProvenanceError::InvalidCsrOffsets(node_idx.saturating_add(1)))?;
        let slice = upstream_edges
            .get(start..end)
            .ok_or(ProvenanceError::InvalidCsrOffsets(node_idx))?;
        let mut prev_dep: Option<ProvId> = None;
        for &dep in slice {
            if dep.0 == node_u32 {
                return Err(ProvenanceError::SelfDependency(node_u32));
            }
            if let Some(prev) = prev_dep
                && dep <= prev
            {
                return Err(ProvenanceError::NonCanonicalEdge {
                    node: node_u32,
                    edge: dep.0,
                });
            }
            prev_dep = Some(dep);
        }
    }

    ProvenanceGraph::from_canonical_csr(origins, upstream_offsets, upstream_edges)
}
