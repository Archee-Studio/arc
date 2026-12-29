use arc_compiler::provenance::{
    FIRST_CLASS_BODIES, NormBody, NormRef, Origin, PROVENANCE_DOMAIN, PROVENANCE_SECTION_KIND,
    ProvId, ProvenanceError, ProvenanceGraph, decode_provenance, encode_provenance, parse_norm_ref,
    provenance_digest,
};

fn must_parse(raw: &str) -> NormRef {
    match parse_norm_ref(raw) {
        Ok(parsed) => parsed,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            NormRef {
                body: String::new(),
                code: String::new(),
                edition: None,
                clause: None,
                source_digest: None,
            }
        }
    }
}

fn must_add(graph: &mut ProvenanceGraph, origin: Origin, deps: &[ProvId]) -> ProvId {
    match graph.add_node_with_deps(origin, deps) {
        Ok(id) => id,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            ProvId(u32::MAX)
        }
    }
}

#[test]
fn parses_global_normative_references_without_body_enum() {
    let iso = must_parse("ISO 286-2:2010#Table-1");
    assert_eq!(iso.body, "ISO");
    assert_eq!(iso.code, "286-2");
    assert_eq!(iso.edition.as_deref(), Some("2010"));
    assert_eq!(iso.clause.as_deref(), Some("Table-1"));
    assert!(iso.is_dated());
    assert_eq!(iso.to_string(), "ISO 286-2:2010#Table-1");

    let tcvn = must_parse("TCVN 5575:2012#7.4.1");
    assert_eq!(tcvn.body, "TCVN");
    assert_eq!(tcvn.code, "5575");
    assert_eq!(tcvn.edition.as_deref(), Some("2012"));
    assert_eq!(tcvn.clause.as_deref(), Some("7.4.1"));

    let ipc = must_parse("IPC-2221B#6.2");
    assert_eq!(ipc.body, "IPC");
    assert_eq!(ipc.code, "2221B");
    assert_eq!(ipc.edition, None);
    assert_eq!(ipc.clause.as_deref(), Some("6.2"));
    assert!(!ipc.is_dated());

    let iec = must_parse("IEC 60664-1:2020#Table-F.2");
    assert_eq!(iec.body, "IEC");
    assert_eq!(iec.code, "60664-1");
    assert_eq!(iec.edition.as_deref(), Some("2020"));
    assert_eq!(iec.clause.as_deref(), Some("Table-F.2"));

    let nasa = must_parse("NASA-STD-5012B#4.3.1");
    assert_eq!(nasa.body, "NASA-STD");
    assert_eq!(nasa.code, "5012B");
    assert_eq!(nasa.edition, None);
    assert_eq!(nasa.clause.as_deref(), Some("4.3.1"));

    let asme = must_parse("ASME Y14.5-2018");
    assert_eq!(asme.body, "ASME");
    assert_eq!(asme.code, "Y14.5");
    assert_eq!(asme.edition.as_deref(), Some("2018"));
    assert_eq!(asme.clause, None);

    let gbt = must_parse("GB/T 1800.2:2020#4.1");
    assert_eq!(gbt.body, "GB/T");
    assert_eq!(gbt.code, "1800.2");
    assert_eq!(gbt.edition.as_deref(), Some("2020"));
    assert_eq!(gbt.clause.as_deref(), Some("4.1"));

    let en = must_parse("EN 1993-1-1:2005#5.5");
    assert_eq!(en.body, "EN");
    assert_eq!(en.code, "1993-1-1");
    assert_eq!(en.edition.as_deref(), Some("2005"));
    assert_eq!(en.clause.as_deref(), Some("5.5"));

    let round_trip = must_parse(&asme.canonical_id());
    assert_eq!(round_trip, asme);
}

#[test]
fn rejects_malformed_normative_references() {
    let invalid_inputs = [
        "",
        "   ",
        "ISO",
        "ISO 286-2:2010#",
        "ISO 286-2:2010#Table#1",
        "ISO 286-2:abc#4.1",
        "ISO :2010",
        "#4.1",
        "ISO 286-2:2010#Table 1",
        "ISO\n286-2:2010",
    ];
    for raw in invalid_inputs {
        let result = parse_norm_ref(raw);
        assert!(
            matches!(result, Err(ProvenanceError::InvalidNormRef { .. })),
            "expected error for '{raw}'"
        );
    }
}

#[test]
fn turbopump_ranks_assumptions_and_traces_blame_chain() {
    let mut g = ProvenanceGraph::new();
    let torque = must_add(
        &mut g,
        Origin::Given("turbopump cycle rev 4: 340 Nm".to_owned()),
        &[],
    );
    let cryo_temp = must_add(
        &mut g,
        Origin::Measured {
            reading: "90.4 K".to_owned(),
            instrument: Some("PT1000-cryo-bank-A".to_owned()),
        },
        &[],
    );
    let fit_ref = must_add(
        &mut g,
        Origin::Normative(must_parse("ISO 286-2:2010#Table-1")),
        &[],
    );
    let nasa_ref = must_add(
        &mut g,
        Origin::Normative(must_parse("NASA-STD-5012B#4.3.1")),
        &[],
    );
    let yield_assumed = must_add(
        &mut g,
        Origin::Assumed("Inconel 718 SLM cryo knockdown = 0.88".to_owned()),
        &[],
    );
    let roughness_assumed = must_add(
        &mut g,
        Origin::Assumed("as-machined bearing journal Ra = 0.4 um".to_owned()),
        &[],
    );
    let gbt_ref = must_add(
        &mut g,
        Origin::Normative(must_parse("GB/T 1800.2:2020#4.1")),
        &[],
    );

    let shaft_dia = must_add(&mut g, Origin::Derived, &[torque, yield_assumed]);
    let interference_fit = must_add(
        &mut g,
        Origin::Derived,
        &[shaft_dia, fit_ref, gbt_ref, roughness_assumed],
    );
    let burst_margin = must_add(
        &mut g,
        Origin::Derived,
        &[shaft_dia, cryo_temp, yield_assumed, nasa_ref],
    );
    let bearing_life = must_add(
        &mut g,
        Origin::Derived,
        &[interference_fit, burst_margin],
    );

    let ranked = g.rank_assumptions();
    assert_eq!(ranked.len(), 2);
    let first = ranked.first();
    let second = ranked.get(1);
    assert_eq!(first.map(|a| a.id), Some(yield_assumed));
    assert_eq!(first.map(|a| a.downstream_count), Some(4));
    assert_eq!(first.map(|a| a.direct_dependents), Some(2));
    assert_eq!(second.map(|a| a.id), Some(roughness_assumed));
    assert_eq!(second.map(|a| a.downstream_count), Some(2));
    assert_eq!(second.map(|a| a.direct_dependents), Some(1));

    let blame = g.blame_chain(bearing_life);
    assert_eq!(
        blame,
        vec![
            torque,
            cryo_temp,
            fit_ref,
            nasa_ref,
            yield_assumed,
            roughness_assumed,
            gbt_ref
        ]
    );
    assert!(g.blame_chain(ProvId(99)).is_empty());

    let audit = g.audit_citations();
    assert_eq!(audit.citations.len(), 3);
    assert_eq!(audit.undated.len(), 1);
    assert_eq!(
        audit.undated.first().map(|c| c.id),
        Some(nasa_ref)
    );
    assert!(audit.edition_conflicts.is_empty());
    assert!(audit.has_warnings());
}

#[test]
fn structural_tower_flags_edition_conflict_and_en_reference() {
    let mut g = ProvenanceGraph::new();
    let tcvn_2012 = must_add(
        &mut g,
        Origin::Normative(must_parse("TCVN 5575:2012#7.4.1")),
        &[],
    );
    let tcvn_2024 = must_add(
        &mut g,
        Origin::Normative(must_parse("tcvn 5575:2024#7.4.1")),
        &[],
    );
    let en_buckling = must_add(
        &mut g,
        Origin::Normative(must_parse("EN 1993-1-1:2005#5.5")),
        &[],
    );
    let column_check = must_add(&mut g, Origin::Derived, &[tcvn_2012, en_buckling]);
    let brace_check = must_add(&mut g, Origin::Derived, &[tcvn_2024, column_check]);

    let audit = g.audit_citations();
    assert_eq!(audit.citations.len(), 3);
    assert!(audit.undated.is_empty());
    assert_eq!(audit.edition_conflicts.len(), 1);

    let conflict = audit.edition_conflicts.first();
    assert_eq!(conflict.map(|c| c.body.as_str()), Some("TCVN"));
    assert_eq!(conflict.map(|c| c.code.as_str()), Some("5575"));
    let editions = conflict.map(|c| c.editions.as_slice()).unwrap_or(&[]);
    assert_eq!(editions.len(), 2);
    assert_eq!(editions.first().map(|e| e.edition.as_str()), Some("2012"));
    assert_eq!(editions.first().map(|e| e.nodes.as_slice()), Some([tcvn_2012].as_slice()));
    assert_eq!(editions.get(1).map(|e| e.edition.as_str()), Some("2024"));
    assert_eq!(editions.get(1).map(|e| e.nodes.as_slice()), Some([tcvn_2024].as_slice()));

    assert_eq!(g.blame_chain(brace_check), vec![tcvn_2012, tcvn_2024, en_buckling]);
}

#[test]
fn flight_pcb_round_trips_binary_section_and_verifies_blake3_digest() {
    let mut g = ProvenanceGraph::new();
    let source_hash = *blake3::hash(b"IEC 60664-1:2020 table F.2 excerpt").as_bytes();
    let ipc = must_add(
        &mut g,
        Origin::Normative(must_parse("IPC-2221B#6.2")),
        &[],
    );
    let iec = must_add(
        &mut g,
        Origin::Normative(must_parse("IEC 60664-1:2020#Table-F.2").with_source_digest(source_hash)),
        &[],
    );
    let pollution_deg = must_add(
        &mut g,
        Origin::Assumed("conformal coat keeps PCB at pollution degree 2".to_owned()),
        &[],
    );
    let vbus = must_add(&mut g, Origin::Given("48 V flight bus".to_owned()), &[]);
    let clearance = must_add(&mut g, Origin::Derived, &[ipc, iec, pollution_deg, vbus]);
    assert_eq!(clearance, ProvId(4));

    assert_eq!(PROVENANCE_SECTION_KIND, 0x15);
    assert_eq!(PROVENANCE_DOMAIN, "arc.provenance.0.1.0");

    let encoded_a = match encode_provenance(&g) {
        Ok(bytes) => bytes,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    let encoded_b = match encode_provenance(&g) {
        Ok(bytes) => bytes,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    assert_eq!(encoded_a, encoded_b);

    let decoded = match decode_provenance(&encoded_a) {
        Ok(graph) => graph,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    assert_eq!(decoded, g);
    assert_eq!(
        provenance_digest(&decoded).ok(),
        provenance_digest(&g).ok()
    );
    assert_eq!(
        decoded
            .origin(iec)
            .and_then(Origin::norm_ref)
            .and_then(|r| r.source_digest),
        Some(source_hash)
    );

    let mut tampered = encoded_a.clone();
    if let Some(byte) = tampered.get_mut(20) {
        *byte ^= 0x01;
    }
    assert_eq!(
        decode_provenance(&tampered),
        Err(ProvenanceError::DigestMismatch)
    );
}

#[test]
fn rejects_cycles_self_dependencies_and_duplicate_edges() {
    let mut g = ProvenanceGraph::new();
    let a = must_add(&mut g, Origin::Given("shaft torque".to_owned()), &[]);
    let b = must_add(&mut g, Origin::Derived, &[a]);
    let c = must_add(&mut g, Origin::Derived, &[b]);

    assert_eq!(g.add_dep(a, a), Err(ProvenanceError::SelfDependency(a.0)));
    assert_eq!(g.add_dep(a, c), Err(ProvenanceError::CycleDetected(a.0)));
    assert_eq!(g.add_dep(b, a), Ok(()));
    assert_eq!(g.upstream(b), &[a]);
    assert!(matches!(
        g.add_dep(b, ProvId(42)),
        Err(ProvenanceError::InvalidNodeId(42, 3))
    ));
}

#[test]
fn rejects_non_numeric_dash_strings_as_norm_refs() {
    assert!(parse_norm_ref("not-a-valid-ref").is_err());
    assert!(parse_norm_ref("ISO alpha-only").is_err());
    assert!(parse_norm_ref("IPC-2221B#6.2").is_ok());
    assert!(parse_norm_ref("NASA-STD-5012B#4.3.1").is_ok());
}

#[test]
fn classifies_first_class_norm_bodies_and_pack_paths() {
    assert_eq!(
        FIRST_CLASS_BODIES,
        [
            NormBody::Iso,
            NormBody::Tcvn,
            NormBody::Asme,
            NormBody::Iec,
            NormBody::Ipc,
        ]
    );

    let expected_packs = [
        (NormBody::Iso, "ISO", "std/norms/iso"),
        (NormBody::Tcvn, "TCVN", "std/norms/tcvn"),
        (NormBody::Asme, "ASME", "std/norms/asme"),
        (NormBody::Iec, "IEC", "std/norms/iec"),
        (NormBody::Ipc, "IPC", "std/norms/ipc"),
    ];
    for (body, label, pack) in expected_packs {
        assert_eq!(body.as_str(), label);
        assert_eq!(body.to_string(), label);
        assert_eq!(body.pack_path(), pack);
        assert_eq!(NormBody::parse(label), Some(body));
        assert_eq!(NormBody::parse(&label.to_ascii_lowercase()), Some(body));
    }

    assert_eq!(NormBody::parse("  ISO/TS  "), Some(NormBody::Iso));
    assert_eq!(NormBody::parse("ISO/TR"), Some(NormBody::Iso));
    assert_eq!(NormBody::parse("QCVN"), Some(NormBody::Tcvn));
    assert_eq!(NormBody::parse("qcvn"), Some(NormBody::Tcvn));
    assert_eq!(NormBody::parse("DIN"), None);
    assert_eq!(NormBody::parse(""), None);
    assert_eq!(NormBody::parse("   "), None);

    let cases = [
        ("ISO 286-2:2010#Table-1", NormBody::Iso, "ISO", "286-2", "2010", "Table-1"),
        ("TCVN 2261:1977#4", NormBody::Tcvn, "TCVN", "2261", "1977", "4"),
        ("ASME Y14.5:2018#3", NormBody::Asme, "ASME", "Y14.5", "2018", "3"),
        ("IEC 60034-1:2022#4", NormBody::Iec, "IEC", "60034-1", "2022", "4"),
        ("IPC 2221B:2012#6.3", NormBody::Ipc, "IPC", "2221B", "2012", "6.3"),
        ("ISO/TS 15066:2016#5.5", NormBody::Iso, "ISO/TS", "15066", "2016", "5.5"),
        ("ISO/TR 20218-1:2018#4.1", NormBody::Iso, "ISO/TR", "20218-1", "2018", "4.1"),
        ("QCVN 01:2020#2.1", NormBody::Tcvn, "QCVN", "01", "2020", "2.1"),
    ];
    for (raw, expected_body, body_text, code, edition, clause) in cases {
        let parsed = must_parse(raw);
        assert_eq!(parsed.body, body_text);
        assert_eq!(parsed.code, code);
        assert_eq!(parsed.edition.as_deref(), Some(edition));
        assert_eq!(parsed.clause.as_deref(), Some(clause));
        assert_eq!(parsed.known_body(), Some(expected_body));
        assert!(parsed.is_first_class());
        assert!(parsed.is_dated());
    }

    for non_first_class in [
        "DIN 127:1987#4",
        "EN 1993-1-1:2005#5.5",
        "GB/T 1800.2:2020#4.1",
        "NASA-STD-5012B:2019#4.2",
    ] {
        let parsed = must_parse(non_first_class);
        assert_eq!(parsed.known_body(), None);
        assert!(!parsed.is_first_class());
        assert!(parsed.is_dated());
    }
}
