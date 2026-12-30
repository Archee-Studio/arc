use crate::air::header::{
    AirError, AirHeader, ENDIAN_MARK, FILE_DIGEST_START, FORMAT_MAJOR, FORMAT_MINOR, FORMAT_PATCH,
    FORMAT_SEMVER, HEADER_SIZE, MAGIC, SECTION_ENTRY_SIZE, SectionCodec, SectionEntry, SectionKind,
    SectionPayload, parse_directory, parse_header, section_slice,
};
use crate::air::types::{Digest, Phase};

const fn align8(n: usize) -> usize {
    (n + 7) & !7
}

pub fn hash_tier(
    domain: &[u8],
    format_semver: (u16, u16, u16),
    sections: &[(SectionKind, u16, &[u8])],
) -> Digest {
    let mut hasher = blake3::Hasher::new();
    let domain_len = u64::try_from(domain.len()).unwrap_or(u64::MAX);
    hasher.update(&domain_len.to_le_bytes());
    hasher.update(domain);
    hasher.update(&format_semver.0.to_le_bytes());
    hasher.update(&format_semver.1.to_le_bytes());
    hasher.update(&format_semver.2.to_le_bytes());
    let count = u64::try_from(sections.len()).unwrap_or(u64::MAX);
    hasher.update(&count.to_le_bytes());
    for &(kind, schema_ver, data) in sections {
        hasher.update(&kind.as_u16().to_le_bytes());
        hasher.update(&schema_ver.to_le_bytes());
        let len = u64::try_from(data.len()).unwrap_or(u64::MAX);
        hasher.update(&len.to_le_bytes());
        hasher.update(data);
    }
    Digest::from_hash(hasher.finalize())
}

pub fn encode_air(
    phase: Phase,
    flags: u8,
    mut sections: Vec<SectionPayload>,
) -> Result<Vec<u8>, AirError> {
    sections.sort_by_key(|s| s.kind);
    for pair in sections.windows(2) {
        if let [a, b] = pair
            && a.kind == b.kind
        {
            return Err(AirError::UnsortedOrDuplicateSection(a.kind.as_u16()));
        }
    }
    for sec in &sections {
        if sec.kind.is_hot() && sec.codec != SectionCodec::Raw {
            return Err(AirError::CompressedHotSection(sec.kind.as_u16()));
        }
    }

    let hot_refs: Vec<(SectionKind, u16, &[u8])> = sections
        .iter()
        .filter(|s| s.kind.is_hot())
        .map(|s| (s.kind, s.schema_ver, s.data.as_slice()))
        .collect();
    let body_refs: Vec<(SectionKind, u16, &[u8])> = sections
        .iter()
        .filter(|s| s.kind.is_body())
        .map(|s| (s.kind, s.schema_ver, s.data.as_slice()))
        .collect();

    let seal_id = hash_tier(b"arc.air.seal.0.1.0", FORMAT_SEMVER, &hot_refs);
    let body_id = hash_tier(b"arc.air.body.0.1.0", FORMAT_SEMVER, &body_refs);

    let dir_size = sections.len().saturating_mul(SECTION_ENTRY_SIZE);
    let mut cursor = align8(HEADER_SIZE.saturating_add(dir_size));
    let mut entries = Vec::with_capacity(sections.len());
    for sec in &sections {
        let offset = u64::try_from(cursor)
            .map_err(|err| AirError::Codec(format!("section offset overflow: {err}")))?;
        let len = u64::try_from(sec.data.len())
            .map_err(|err| AirError::Codec(format!("section length overflow: {err}")))?;
        entries.push(SectionEntry {
            kind: sec.kind,
            schema_ver: sec.schema_ver,
            codec: sec.codec,
            offset,
            stored_len: len,
            unpacked_len: len,
        });
        cursor = align8(cursor.saturating_add(sec.data.len()));
    }

    let mut out = vec![0_u8; cursor];
    write_slice(&mut out, 0, &MAGIC);
    write_slice(&mut out, 4, &FORMAT_MAJOR.to_le_bytes());
    write_slice(&mut out, 6, &[phase.as_u8(), flags]);
    let section_count = u32::try_from(sections.len())
        .map_err(|err| AirError::Codec(format!("section count overflow: {err}")))?;
    write_slice(&mut out, 8, &section_count.to_le_bytes());
    write_slice(&mut out, 12, &ENDIAN_MARK.to_le_bytes());
    write_slice(&mut out, 0x10, seal_id.as_bytes());
    write_slice(&mut out, 0x30, body_id.as_bytes());
    write_slice(&mut out, 0x70, &FORMAT_MINOR.to_le_bytes());
    write_slice(&mut out, 0x72, &FORMAT_PATCH.to_le_bytes());

    for (idx, entry) in entries.iter().enumerate() {
        let base = HEADER_SIZE + idx * SECTION_ENTRY_SIZE;
        write_slice(&mut out, base, &entry.kind.as_u16().to_le_bytes());
        write_slice(&mut out, base + 2, &entry.schema_ver.to_le_bytes());
        write_slice(&mut out, base + 4, &[entry.codec.as_u8()]);
        write_slice(&mut out, base + 8, &entry.offset.to_le_bytes());
        write_slice(&mut out, base + 16, &entry.stored_len.to_le_bytes());
        write_slice(&mut out, base + 24, &entry.unpacked_len.to_le_bytes());
    }

    for (entry, sec) in entries.iter().zip(sections.iter()) {
        let start = usize::try_from(entry.offset)
            .map_err(|err| AirError::Codec(format!("offset overflow: {err}")))?;
        write_slice(&mut out, start, &sec.data);
    }

    let tail = out.get(FILE_DIGEST_START..).ok_or(AirError::Truncated {
        need: FILE_DIGEST_START,
        got: out.len(),
    })?;
    let file_digest = Digest::from_hash(blake3::hash(tail));
    write_slice(&mut out, 0x50, file_digest.as_bytes());
    Ok(out)
}

fn write_slice(dst: &mut [u8], offset: usize, src: &[u8]) {
    if let Some(slot) = dst.get_mut(offset..offset.saturating_add(src.len())) {
        slot.copy_from_slice(src);
    }
}

pub fn verify_file_digest(bytes: &[u8]) -> Result<AirHeader, AirError> {
    let header = parse_header(bytes)?;
    let tail = bytes.get(FILE_DIGEST_START..).ok_or(AirError::Truncated {
        need: FILE_DIGEST_START,
        got: bytes.len(),
    })?;
    let actual = Digest::from_hash(blake3::hash(tail));
    if actual != header.file_digest {
        return Err(AirError::FileDigestMismatch {
            expected: header.file_digest,
            actual,
        });
    }
    Ok(header)
}

pub fn read_section(bytes: &[u8], kind: SectionKind) -> Result<Option<&[u8]>, AirError> {
    let header = verify_file_digest(bytes)?;
    let entries = parse_directory(bytes, &header)?;
    let found = entries.iter().find(|entry| entry.kind == kind);
    found.map(|entry| section_slice(bytes, entry)).transpose()
}

#[derive(Clone, Debug)]
pub struct HotSections<'a> {
    pub header: AirHeader,
    pub strings: &'a [u8],
    pub types: &'a [u8],
    pub interface: &'a [u8],
    pub effects_grants: &'a [u8],
    pub geom_ops: Option<&'a [u8]>,
    pub hot_bytes_read: usize,
}

pub fn read_hot_sections<'a>(bytes: &'a [u8]) -> Result<HotSections<'a>, AirError> {
    let header = parse_header(bytes)?;
    let entries = parse_directory(bytes, &header)?;
    let mut strings: &'a [u8] = &[];
    let mut types: &'a [u8] = &[];
    let mut interface: &'a [u8] = &[];
    let mut effects_grants: &'a [u8] = &[];
    let mut geom_ops: Option<&'a [u8]> = None;
    let mut hot_refs: Vec<(SectionKind, u16, &'a [u8])> = Vec::with_capacity(4);
    let mut hot_bytes_read = HEADER_SIZE + entries.len() * SECTION_ENTRY_SIZE;

    for entry in &entries {
        if entry.kind == SectionKind::GeomOps {
            geom_ops = Some(section_slice(bytes, entry)?);
            continue;
        }
        if !entry.kind.is_hot() {
            continue;
        }
        let slice = section_slice(bytes, entry)?;
        hot_bytes_read = hot_bytes_read.saturating_add(slice.len());
        hot_refs.push((entry.kind, entry.schema_ver, slice));
        match entry.kind {
            SectionKind::Strings => strings = slice,
            SectionKind::Types => types = slice,
            SectionKind::Interface => interface = slice,
            SectionKind::EffectsGrants => effects_grants = slice,
            _ => {}
        }
    }

    let computed_seal = hash_tier(b"arc.air.seal.0.1.0", header.format_semver(), &hot_refs);
    if computed_seal != header.seal_id {
        return Err(AirError::SealDigestMismatch {
            expected: header.seal_id,
            actual: computed_seal,
        });
    }

    Ok(HotSections {
        header,
        strings,
        types,
        interface,
        effects_grants,
        geom_ops,
        hot_bytes_read,
    })
}
