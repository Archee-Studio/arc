use crate::air::container::encode_air;
use crate::air::header::{
    AirError, HEADER_SIZE, SECTION_ENTRY_SIZE, SectionCodec, SectionKind, SectionPayload,
    parse_directory, parse_header,
};
use crate::air::hot_view::decode_unit_hot_view;
use crate::air::types::Phase;
use crate::air::unit_codec::{decode_body_instances, decode_unit_hot};
use crate::air::wire::decode_strings;

fn write_u64_le(buf: &mut [u8], offset: usize, value: u64) {
    if let Some(slot) = buf.get_mut(offset..offset.saturating_add(8)) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

fn two_section_packet(first_data: Vec<u8>, second_data: Vec<u8>) -> Result<Vec<u8>, AirError> {
    encode_air(
        Phase::Unit,
        0,
        vec![
            SectionPayload {
                kind: SectionKind::Strings,
                schema_ver: 1,
                codec: SectionCodec::Raw,
                data: first_data,
            },
            SectionPayload {
                kind: SectionKind::Types,
                schema_ver: 1,
                codec: SectionCodec::Raw,
                data: second_data,
            },
        ],
    )
}

#[test]
fn parse_directory_rejects_header_and_directory_overlap() {
    let Ok(mut bytes) = two_section_packet(vec![1; 16], vec![2; 16]) else {
        unreachable!("encode_air failed");
    };
    write_u64_le(&mut bytes, HEADER_SIZE + 8, 0);
    let header = parse_header(&bytes);
    assert!(matches!(
        header.and_then(|h| parse_directory(&bytes, &h)),
        Err(AirError::SectionOutOfBounds { .. })
    ));

    let dir_offset = u64::try_from(HEADER_SIZE).unwrap_or(0);
    write_u64_le(&mut bytes, HEADER_SIZE + 8, dir_offset);
    let header = parse_header(&bytes);
    assert!(matches!(
        header.and_then(|h| parse_directory(&bytes, &h)),
        Err(AirError::SectionOutOfBounds { .. })
    ));
}

#[test]
fn parse_directory_rejects_overlapping_sections_and_overflow() {
    let Ok(mut bytes) = two_section_packet(vec![1; 24], vec![2; 24]) else {
        unreachable!("encode_air failed");
    };
    let base0 = HEADER_SIZE;
    let base1 = HEADER_SIZE + SECTION_ENTRY_SIZE;
    let start = u64::try_from(HEADER_SIZE + 2 * SECTION_ENTRY_SIZE).unwrap_or(0);

    write_u64_le(&mut bytes, base0 + 8, start);
    write_u64_le(&mut bytes, base0 + 16, 24);
    write_u64_le(&mut bytes, base1 + 8, start + 16);
    write_u64_le(&mut bytes, base1 + 16, 16);
    let header = parse_header(&bytes);
    assert!(matches!(
        header.and_then(|h| parse_directory(&bytes, &h)),
        Err(AirError::OverlappingSection { .. })
    ));

    write_u64_le(&mut bytes, base0 + 8, start + 16);
    write_u64_le(&mut bytes, base0 + 16, 16);
    write_u64_le(&mut bytes, base1 + 8, start);
    write_u64_le(&mut bytes, base1 + 16, 24);
    let header = parse_header(&bytes);
    assert!(matches!(
        header.and_then(|h| parse_directory(&bytes, &h)),
        Err(AirError::OverlappingSection { .. })
    ));

    write_u64_le(&mut bytes, base0 + 8, start);
    write_u64_le(&mut bytes, base0 + 16, 24);
    write_u64_le(&mut bytes, base1 + 8, start + 8);
    write_u64_le(&mut bytes, base1 + 16, 0);
    let header = parse_header(&bytes);
    assert!(matches!(
        header.and_then(|h| parse_directory(&bytes, &h)),
        Err(AirError::OverlappingSection { .. })
    ));

    write_u64_le(&mut bytes, base1 + 8, start);
    write_u64_le(&mut bytes, base1 + 16, u64::MAX);
    let header = parse_header(&bytes);
    assert!(matches!(
        header.and_then(|h| parse_directory(&bytes, &h)),
        Err(AirError::SectionOutOfBounds { .. })
    ));

    let total_u64 = u64::try_from(bytes.len()).unwrap_or(0);
    write_u64_le(&mut bytes, base1 + 8, start + 24);
    write_u64_le(&mut bytes, base1 + 16, total_u64);
    let header = parse_header(&bytes);
    assert!(matches!(
        header.and_then(|h| parse_directory(&bytes, &h)),
        Err(AirError::SectionOutOfBounds { .. })
    ));
}

#[test]
fn parse_directory_accepts_adjacent_and_empty_sections() {
    let Ok(bytes) = two_section_packet(Vec::new(), vec![7; 16]) else {
        unreachable!("encode_air failed");
    };
    let header = parse_header(&bytes);
    assert!(header.and_then(|h| parse_directory(&bytes, &h)).is_ok());
}

#[test]
fn decoders_cap_capacity_and_reject_truncated_huge_counts() {
    let huge_count = u32::MAX.to_le_bytes();
    assert!(decode_strings(&huge_count).is_err());
    assert!(decode_body_instances(&huge_count).is_err());

    let Ok(packet) = encode_air(
        Phase::Unit,
        0,
        vec![
            SectionPayload {
                kind: SectionKind::Strings,
                schema_ver: 1,
                codec: SectionCodec::Raw,
                data: huge_count.to_vec(),
            },
            SectionPayload {
                kind: SectionKind::Types,
                schema_ver: 1,
                codec: SectionCodec::Raw,
                data: huge_count.to_vec(),
            },
            SectionPayload {
                kind: SectionKind::Interface,
                schema_ver: 1,
                codec: SectionCodec::Raw,
                data: vec![0; 17],
            },
            SectionPayload {
                kind: SectionKind::EffectsGrants,
                schema_ver: 1,
                codec: SectionCodec::Raw,
                data: vec![0; 12],
            },
        ],
    ) else {
        unreachable!("encode_air failed");
    };
    assert!(decode_unit_hot(&packet).is_err());
    assert!(decode_unit_hot_view(&packet).is_err());
}

#[test]
fn encode_unit_preserves_flags_tolerances_ports_and_bodies() {
    use crate::air::header::FLAG_HAS_PROOFS;
    use crate::air::types::{
        BodyInstance, DepSeal, Digest, EffectNeed, EffectProvide, ExportedSymbol, GrantSet,
        Interval, PackageInterface, PortDirection, PortDomain, PortSignature, SemVer, SymbolKind,
    };
    use crate::air::unit_codec::encode_unit;
    use arc_kernel::units::Dims;

    let iface = PackageInterface {
        package: "std.kits.gearbox.golden".to_owned(),
        version: SemVer::new(0, 2, 0),
        is_standard_truth: false,
        exports: vec![ExportedSymbol {
            name: "pitch_d".to_owned(),
            kind: SymbolKind::Const,
            dims: Dims::LENGTH,
            tolerance: Some(Interval { lo: 0.123, hi: 0.125 }),
            envelope_mm: Some([0.0, 0.0, 0.0, 250.0, 250.0, 180.0]),
        }],
        ports: vec![PortSignature {
            name: "shaft_out".to_owned(),
            domain: PortDomain::Mechanical,
            direction: PortDirection::Out,
            effort_dims: Dims::TORQUE,
            flow_dims: Dims::ANGULAR_VELOCITY,
            tolerance: Some(Interval { lo: 0.0, hi: 0.01 }),
            required: true,
            topo_id: 42,
        }],
        dep_seals: vec![DepSeal {
            package: "std.mcad.drives.gear".to_owned(),
            min_version: SemVer::new(0, 2, 0),
            expected_seal: Some(Digest([7_u8; 32])),
        }],
        needs: vec![EffectNeed {
            service: "fea.c3d10".to_owned(),
            constraint: Some("tol<=1e-6".to_owned()),
        }],
        provides: vec![EffectProvide {
            service: "step.ap242".to_owned(),
            layer: "cad".to_owned(),
            digest: Digest([9_u8; 32]),
        }],
        grants: GrantSet(0b101),
        body_instances: vec![BodyInstance {
            name: "mid.pinion".to_owned(),
            body_digest: Digest([3_u8; 32]),
            transform: [
                1.0, 0.0, 0.0, 0.0,
                0.0, 1.0, 0.0, 0.0,
                0.0, 0.0, 1.0, 0.0,
                0.04, 0.0, 0.0, 1.0,
            ],
        }],
    };
    let proof_sec = SectionPayload {
        kind: SectionKind::Proofs,
        schema_ver: 1,
        codec: SectionCodec::Raw,
        data: vec![1, 2, 3, 4],
    };
    let Ok(packet) = encode_unit(&iface, vec![proof_sec]) else {
        unreachable!("encode_unit failed");
    };
    assert_ne!(packet.header.flags & FLAG_HAS_PROOFS, 0);
    let Ok(decoded) = decode_unit_hot(&packet.bytes) else {
        unreachable!("decode_unit_hot failed");
    };
    assert_eq!(decoded.interface.package, iface.package);
    assert_eq!(decoded.interface.version, iface.version);
    assert_eq!(decoded.interface.exports, iface.exports);
    assert_eq!(decoded.interface.ports, iface.ports);
    assert_eq!(decoded.interface.dep_seals, iface.dep_seals);
    assert_eq!(decoded.interface.needs, iface.needs);
    assert_eq!(decoded.interface.provides, iface.provides);
    assert_eq!(decoded.interface.grants, iface.grants);
    assert_eq!(decoded.interface.body_instances, iface.body_instances);
}
