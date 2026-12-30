use std::marker::PhantomData;

use thiserror::Error;

use crate::air::types::{AirPhase, Digest, Phase};

pub const MAGIC: [u8; 4] = *b"AIR\0";
pub const FORMAT_MAJOR: u16 = 0;
pub const FORMAT_MINOR: u16 = 1;
pub const FORMAT_PATCH: u16 = 0;
pub const FORMAT_SEMVER: (u16, u16, u16) = (FORMAT_MAJOR, FORMAT_MINOR, FORMAT_PATCH);
pub const HEADER_SIZE: usize = 128;
pub const SECTION_ENTRY_SIZE: usize = 32;
pub const ENDIAN_MARK: u32 = 0x0102_0304;
pub const FILE_DIGEST_START: usize = 0x70;

pub const FLAG_ZSTD_COLD: u8 = 1 << 0;
pub const FLAG_HAS_PROOFS: u8 = 1 << 1;
pub const FLAG_HAS_SPANS: u8 = 1 << 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
pub enum SectionKind {
    Strings = 0x01,
    Types = 0x02,
    Interface = 0x03,
    EffectsGrants = 0x04,
    RegionsDag = 0x10,
    Equations = 0x11,
    Relations = 0x12,
    PortNets = 0x13,
    GeomOps = 0x14,
    Provenance = 0x15,
    SolvedVals = 0x20,
    BrepBlob = 0x21,
    MeshBlob = 0x22,
    FieldTable = 0x23,
    Proofs = 0x24,
    Machine = 0x25,
    Spans = 0x30,
}

impl SectionKind {
    #[must_use]
    pub const fn as_u16(self) -> u16 {
        match self {
            Self::Strings => 0x01,
            Self::Types => 0x02,
            Self::Interface => 0x03,
            Self::EffectsGrants => 0x04,
            Self::RegionsDag => 0x10,
            Self::Equations => 0x11,
            Self::Relations => 0x12,
            Self::PortNets => 0x13,
            Self::GeomOps => 0x14,
            Self::Provenance => 0x15,
            Self::SolvedVals => 0x20,
            Self::BrepBlob => 0x21,
            Self::MeshBlob => 0x22,
            Self::FieldTable => 0x23,
            Self::Proofs => 0x24,
            Self::Machine => 0x25,
            Self::Spans => 0x30,
        }
    }

    #[must_use]
    pub const fn from_u16(raw: u16) -> Option<Self> {
        match raw {
            0x01 => Some(Self::Strings),
            0x02 => Some(Self::Types),
            0x03 => Some(Self::Interface),
            0x04 => Some(Self::EffectsGrants),
            0x10 => Some(Self::RegionsDag),
            0x11 => Some(Self::Equations),
            0x12 => Some(Self::Relations),
            0x13 => Some(Self::PortNets),
            0x14 => Some(Self::GeomOps),
            0x15 => Some(Self::Provenance),
            0x20 => Some(Self::SolvedVals),
            0x21 => Some(Self::BrepBlob),
            0x22 => Some(Self::MeshBlob),
            0x23 => Some(Self::FieldTable),
            0x24 => Some(Self::Proofs),
            0x25 => Some(Self::Machine),
            0x30 => Some(Self::Spans),
            _ => None,
        }
    }

    #[must_use]
    pub const fn is_hot(self) -> bool {
        let code = self.as_u16();
        code >= 0x01 && code <= 0x04
    }

    #[must_use]
    pub const fn is_body(self) -> bool {
        let code = self.as_u16();
        code >= 0x10 && code <= 0x25
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SectionCodec {
    Raw = 0,
    Zstd = 1,
}

impl SectionCodec {
    #[must_use]
    pub const fn from_u8(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Raw),
            1 => Some(Self::Zstd),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Raw => 0,
            Self::Zstd => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AirHeader {
    pub format_major: u16,
    pub format_minor: u16,
    pub format_patch: u16,
    pub phase: Phase,
    pub flags: u8,
    pub section_count: u32,
    pub seal_id: Digest,
    pub body_id: Digest,
    pub file_digest: Digest,
}

impl AirHeader {
    #[must_use]
    pub const fn format_semver(self) -> (u16, u16, u16) {
        (self.format_major, self.format_minor, self.format_patch)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SectionEntry {
    pub kind: SectionKind,
    pub schema_ver: u16,
    pub codec: SectionCodec,
    pub offset: u64,
    pub stored_len: u64,
    pub unpacked_len: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionPayload {
    pub kind: SectionKind,
    pub schema_ver: u16,
    pub codec: SectionCodec,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum AirError {
    #[error("air buffer too short: need {need} bytes, got {got}")]
    Truncated { need: usize, got: usize },
    #[error("invalid air magic bytes")]
    InvalidMagic,
    #[error("unsupported air format version {0}.{1}.{2}")]
    UnsupportedVersion(u16, u16, u16),
    #[error("invalid air phase byte {0}")]
    InvalidPhase(u8),
    #[error("phase mismatch: expected {expected:?}, got {actual:?}")]
    PhaseMismatch { expected: Phase, actual: Phase },
    #[error("invalid air endian marker 0x{0:08x}")]
    InvalidEndian(u32),
    #[error("unknown section kind 0x{0:04x}")]
    UnknownSection(u16),
    #[error("invalid section codec {0}")]
    InvalidCodec(u8),
    #[error("duplicate or unsorted section kind 0x{0:04x}")]
    UnsortedOrDuplicateSection(u16),
    #[error("section offset 0x{0:x} is not 8-byte aligned")]
    UnalignedSection(u64),
    #[error("section 0x{kind:04x} range [{offset}..{end}) out of bounds for {total} bytes")]
    SectionOutOfBounds {
        kind: u16,
        offset: u64,
        end: u64,
        total: usize,
    },
    #[error("section 0x{kind:04x} range [{offset}..{end}) overlaps another section")]
    OverlappingSection { kind: u16, offset: u64, end: u64 },
    #[error("hot section 0x{0:04x} must use raw codec")]
    CompressedHotSection(u16),
    #[error("seal digest mismatch: header={expected}, computed={actual}")]
    SealDigestMismatch { expected: Digest, actual: Digest },
    #[error("file digest mismatch: header={expected}, computed={actual}")]
    FileDigestMismatch { expected: Digest, actual: Digest },
    #[error("codec error: {0}")]
    Codec(String),
}

#[derive(Clone, Debug)]
pub struct AirPacket<P: AirPhase> {
    pub bytes: Vec<u8>,
    pub header: AirHeader,
    _phase: PhantomData<P>,
}

impl<P: AirPhase> AirPacket<P> {
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, AirError> {
        let header = parse_header(&bytes)?;
        if header.phase != P::PHASE {
            return Err(AirError::PhaseMismatch {
                expected: P::PHASE,
                actual: header.phase,
            });
        }
        Ok(Self {
            bytes,
            header,
            _phase: PhantomData,
        })
    }
}

fn read_array<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N], AirError> {
    let end = offset.saturating_add(N);
    let slice = bytes.get(offset..end).ok_or(AirError::Truncated {
        need: end,
        got: bytes.len(),
    })?;
    slice
        .try_into()
        .map_err(|err| AirError::Codec(format!("slice conversion failed: {err}")))
}

pub fn parse_header(bytes: &[u8]) -> Result<AirHeader, AirError> {
    if bytes.len() < HEADER_SIZE {
        return Err(AirError::Truncated {
            need: HEADER_SIZE,
            got: bytes.len(),
        });
    }
    if bytes.get(0..4) != Some(&MAGIC) {
        return Err(AirError::InvalidMagic);
    }
    let format_major = u16::from_le_bytes(read_array(bytes, 4)?);
    let format_minor = u16::from_le_bytes(read_array(bytes, 0x70)?);
    let format_patch = u16::from_le_bytes(read_array(bytes, 0x72)?);
    if (format_major, format_minor, format_patch) != FORMAT_SEMVER {
        return Err(AirError::UnsupportedVersion(
            format_major,
            format_minor,
            format_patch,
        ));
    }
    let phase_byte = *bytes.get(6).ok_or(AirError::Truncated {
        need: 7,
        got: bytes.len(),
    })?;
    let phase = Phase::from_u8(phase_byte).ok_or(AirError::InvalidPhase(phase_byte))?;
    let flags = *bytes.get(7).ok_or(AirError::Truncated {
        need: 8,
        got: bytes.len(),
    })?;
    let section_count = u32::from_le_bytes(read_array(bytes, 8)?);
    let endian = u32::from_le_bytes(read_array(bytes, 12)?);
    if endian != ENDIAN_MARK {
        return Err(AirError::InvalidEndian(endian));
    }
    Ok(AirHeader {
        format_major,
        format_minor,
        format_patch,
        phase,
        flags,
        section_count,
        seal_id: Digest(read_array(bytes, 0x10)?),
        body_id: Digest(read_array(bytes, 0x30)?),
        file_digest: Digest(read_array(bytes, 0x50)?),
    })
}

pub fn parse_directory(bytes: &[u8], header: &AirHeader) -> Result<Vec<SectionEntry>, AirError> {
    let count = usize::try_from(header.section_count)
        .map_err(|err| AirError::Codec(format!("section count overflow: {err}")))?;
    let dir_end = HEADER_SIZE
        .checked_add(
            count
                .checked_mul(SECTION_ENTRY_SIZE)
                .ok_or_else(|| AirError::Codec("section directory overflow".to_owned()))?,
        )
        .ok_or_else(|| AirError::Codec("section directory overflow".to_owned()))?;
    if bytes.len() < dir_end {
        return Err(AirError::Truncated {
            need: dir_end,
            got: bytes.len(),
        });
    }
    let dir_end_u64 = u64::try_from(dir_end)
        .map_err(|err| AirError::Codec(format!("section directory overflow: {err}")))?;
    let mut entries = Vec::with_capacity(count);
    let mut non_empty_ranges: Vec<(u64, u64, u16)> = Vec::new();
    let mut prev_kind: Option<u16> = None;
    for idx in 0..count {
        let base = HEADER_SIZE + idx * SECTION_ENTRY_SIZE;
        let kind_raw = u16::from_le_bytes(read_array(bytes, base)?);
        if let Some(prev) = prev_kind
            && kind_raw <= prev
        {
            return Err(AirError::UnsortedOrDuplicateSection(kind_raw));
        }
        prev_kind = Some(kind_raw);
        let kind = SectionKind::from_u16(kind_raw).ok_or(AirError::UnknownSection(kind_raw))?;
        let schema_ver = u16::from_le_bytes(read_array(bytes, base + 2)?);
        let codec_raw = *bytes.get(base + 4).ok_or(AirError::Truncated {
            need: base + 5,
            got: bytes.len(),
        })?;
        let codec = SectionCodec::from_u8(codec_raw).ok_or(AirError::InvalidCodec(codec_raw))?;
        if kind.is_hot() && codec != SectionCodec::Raw {
            return Err(AirError::CompressedHotSection(kind_raw));
        }
        let offset = u64::from_le_bytes(read_array(bytes, base + 8)?);
        if offset % 8 != 0 {
            return Err(AirError::UnalignedSection(offset));
        }
        let stored_len = u64::from_le_bytes(read_array(bytes, base + 16)?);
        let unpacked_len = u64::from_le_bytes(read_array(bytes, base + 24)?);
        let end = offset.checked_add(stored_len).ok_or(AirError::SectionOutOfBounds {
            kind: kind_raw,
            offset,
            end: u64::MAX,
            total: bytes.len(),
        })?;
        let end_usize = usize::try_from(end).map_err(|_overflow| AirError::SectionOutOfBounds {
            kind: kind_raw,
            offset,
            end,
            total: bytes.len(),
        })?;
        if offset < dir_end_u64 || end < offset || end_usize > bytes.len() {
            return Err(AirError::SectionOutOfBounds {
                kind: kind_raw,
                offset,
                end,
                total: bytes.len(),
            });
        }
        if stored_len > 0 {
            non_empty_ranges.push((offset, end, kind_raw));
        }
        entries.push(SectionEntry {
            kind,
            schema_ver,
            codec,
            offset,
            stored_len,
            unpacked_len,
        });
    }
    non_empty_ranges.sort_unstable_by_key(|&(start, end, _)| (start, end));
    for pair in non_empty_ranges.windows(2) {
        if let &[(prev_start, prev_end, _), (cur_start, cur_end, cur_kind)] = pair {
            let _ = prev_start;
            if cur_start < prev_end {
                return Err(AirError::OverlappingSection {
                    kind: cur_kind,
                    offset: cur_start,
                    end: cur_end,
                });
            }
        }
    }
    for entry in &entries {
        if entry.stored_len == 0
            && non_empty_ranges
                .iter()
                .any(|&(start, end, _)| entry.offset > start && entry.offset < end)
        {
            return Err(AirError::OverlappingSection {
                kind: entry.kind.as_u16(),
                offset: entry.offset,
                end: entry.offset,
            });
        }
    }
    Ok(entries)
}

pub fn section_slice<'a>(bytes: &'a [u8], entry: &SectionEntry) -> Result<&'a [u8], AirError> {
    let end_u64 = entry.offset.saturating_add(entry.stored_len);
    let start = usize::try_from(entry.offset).map_err(|_overflow| AirError::SectionOutOfBounds {
        kind: entry.kind.as_u16(),
        offset: entry.offset,
        end: end_u64,
        total: bytes.len(),
    })?;
    let len = usize::try_from(entry.stored_len).map_err(|_overflow| AirError::SectionOutOfBounds {
        kind: entry.kind.as_u16(),
        offset: entry.offset,
        end: end_u64,
        total: bytes.len(),
    })?;
    bytes
        .get(start..start.saturating_add(len))
        .ok_or(AirError::SectionOutOfBounds {
            kind: entry.kind.as_u16(),
            offset: entry.offset,
            end: end_u64,
            total: bytes.len(),
        })
}
