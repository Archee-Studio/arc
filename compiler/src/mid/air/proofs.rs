use crate::mid::air::header::{
    AirError, AirHeader, ENDIAN_MARK, FORMAT_MAJOR, FORMAT_MINOR, FORMAT_PATCH, FORMAT_SEMVER,
    HEADER_SIZE, MAGIC, SECTION_ENTRY_SIZE, SectionCodec, parse_directory, parse_header,
    section_slice,
};
use crate::mid::air::types::{Digest, Phase};

fn check_dir(slice: &[u8], section_count: u32) {
    let header = AirHeader {
        format_major: FORMAT_MAJOR,
        format_minor: FORMAT_MINOR,
        format_patch: FORMAT_PATCH,
        phase: Phase::Unit,
        flags: 0,
        section_count,
        seal_id: Digest::ZERO,
        body_id: Digest::ZERO,
        file_digest: Digest::ZERO,
    };
    let res = parse_directory(slice, &header);
    if let Ok(entries) = res {
        assert_eq!(u32::try_from(entries.len()), Ok(section_count));
        let mut prev_kind: Option<u16> = None;
        for entry in &entries {
            let kind_raw = entry.kind.as_u16();
            if let Some(prev) = prev_kind {
                assert!(kind_raw > prev);
            }
            prev_kind = Some(kind_raw);
            assert_eq!(entry.offset % 8, 0);
            let end = entry.offset.checked_add(entry.stored_len);
            assert!(end.is_some());
            assert!(section_slice(slice, entry).is_ok());
            if entry.kind.is_hot() {
                assert_eq!(entry.codec, SectionCodec::Raw);
            }
        }
    }
}

#[kani::proof]
fn verify_parse_header_total_no_panic() {
    let buf: [u8; HEADER_SIZE] = kani::any();
    let res = parse_header(&buf);
    let magic_ok = buf.get(0..4) == Some(MAGIC.as_slice());
    let major_ok = buf.get(4..6) == Some(FORMAT_MAJOR.to_le_bytes().as_slice());
    let minor_ok = buf.get(0x70..0x72) == Some(FORMAT_MINOR.to_le_bytes().as_slice());
    let patch_ok = buf.get(0x72..0x74) == Some(FORMAT_PATCH.to_le_bytes().as_slice());
    let semver_ok = major_ok && minor_ok && patch_ok;
    let phase_opt = buf.get(6).copied().and_then(Phase::from_u8);
    let endian_ok = buf.get(12..16) == Some(ENDIAN_MARK.to_le_bytes().as_slice());

    if !magic_ok {
        assert!(matches!(res, Err(AirError::InvalidMagic)));
        return;
    }
    if !semver_ok {
        assert!(matches!(res, Err(AirError::UnsupportedVersion(_, _, _))));
        return;
    }
    if phase_opt.is_none() {
        assert!(matches!(res, Err(AirError::InvalidPhase(_))));
        return;
    }
    if !endian_ok {
        assert!(matches!(res, Err(AirError::InvalidEndian(_))));
        return;
    }
    assert!(res.is_ok());
    if let Ok(header) = res {
        assert_eq!(header.format_semver(), FORMAT_SEMVER);
        assert_eq!(Some(header.phase), phase_opt);
        assert_eq!(buf.get(7).copied(), Some(header.flags));
        assert_eq!(
            buf.get(8..12),
            Some(header.section_count.to_le_bytes().as_slice())
        );
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn verify_section_entry_alignment_no_panic() {
    let buf0: [u8; HEADER_SIZE] = kani::any();
    check_dir(&buf0, 0);

    let buf1: [u8; HEADER_SIZE + SECTION_ENTRY_SIZE] = kani::any();
    check_dir(&buf1, 1);

    let buf2: [u8; HEADER_SIZE + 2 * SECTION_ENTRY_SIZE] = kani::any();
    check_dir(&buf2, 2);

    let header_short = AirHeader {
        format_major: FORMAT_MAJOR,
        format_minor: FORMAT_MINOR,
        format_patch: FORMAT_PATCH,
        phase: Phase::Unit,
        flags: 0,
        section_count: u32::MAX,
        seal_id: Digest::ZERO,
        body_id: Digest::ZERO,
        file_digest: Digest::ZERO,
    };
    assert!(parse_directory(&buf0, &header_short).is_err());
    let header_trunc = AirHeader {
        section_count: 1,
        ..header_short
    };
    assert!(parse_directory(&buf0, &header_trunc).is_err());
}
