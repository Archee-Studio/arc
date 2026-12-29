use std::collections::BTreeMap;

use arc_compiler::provenance::{
    GateStatus, GoverningScope, NormRef, Origin, OriginMetadata, ProvId, ProvenanceError,
    ProvenanceGraph, StandardBridgeRecord, StandardId, check_governing_coherence,
    parse_multi_norm_refs, parse_norm_ref, parse_pinned_norm_ref, release_gate_audit,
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
fn detects_iso_1101_vs_asme_y145_conflict_and_resolves_with_bridge() {
    let mut g = ProvenanceGraph::new();
    let iso_flatness = must_add(
        &mut g,
        Origin::Normative(must_parse("ISO 1101:2017#17.2")),
        &[],
    );
    let asme_position = must_add(
        &mut g,
        Origin::Normative(must_parse("ASME Y14.5:2018#10.3")),
        &[],
    );
    let _datum_check = must_add(&mut g, Origin::Derived, &[iso_flatness, asme_position]);

    let primary = StandardId::new("ISO", "1101").with_edition("2017");
    let foreign = StandardId::new("ASME", "Y14.5").with_edition("2018");
    let scope_unbridged = GoverningScope::new(primary.clone());
    let empty_meta = BTreeMap::new();

    let report = check_governing_coherence(&g, &scope_unbridged, &empty_meta);
    assert!(report.has_conflicts());
    assert!(!report.is_coherent());
    assert_eq!(report.aligned_nodes, vec![iso_flatness]);
    assert!(report.bridged_nodes.is_empty());
    assert_eq!(report.conflicts.len(), 1);
    assert_eq!(report.conflicts.first().map(|c| c.id), Some(asme_position));

    let bridge = StandardBridgeRecord::new(
        primary.clone(),
        foreign.clone(),
        "MMB position mapped to ISO 1101 envelope equivalence per QA-204",
    );
    let scope_bridged = GoverningScope::new(primary.clone()).with_bridge(bridge.clone());
    let resolved_scope = check_governing_coherence(&g, &scope_bridged, &empty_meta);
    assert!(resolved_scope.is_coherent());
    assert_eq!(resolved_scope.aligned_nodes, vec![iso_flatness]);
    assert_eq!(resolved_scope.bridged_nodes.len(), 1);
    assert_eq!(
        resolved_scope.bridged_nodes.first().map(|b| b.id),
        Some(asme_position)
    );
    assert_eq!(
        resolved_scope
            .bridged_nodes
            .first()
            .map(|b| b.bridge.note.as_str()),
        Some("MMB position mapped to ISO 1101 envelope equivalence per QA-204")
    );

    let mut node_meta = BTreeMap::new();
    node_meta.insert(
        asme_position,
        OriginMetadata::default().with_bridge(StandardBridgeRecord::new(
            foreign,
            primary,
            "node-level bridge record",
        )),
    );
    let resolved_node = check_governing_coherence(&g, &scope_unbridged, &node_meta);
    assert!(resolved_node.is_coherent());
    assert_eq!(resolved_node.bridged_nodes.len(), 1);
    assert_eq!(
        resolved_node
            .bridged_nodes
            .first()
            .map(|b| b.bridge.note.as_str()),
        Some("node-level bridge record")
    );
}

#[test]
fn detects_tcvn_5575_vs_en_1993_without_bridge() {
    let mut g = ProvenanceGraph::new();
    let tcvn = must_add(
        &mut g,
        Origin::Normative(must_parse("TCVN 5575:2012#7.4.1")),
        &[],
    );
    let en = must_add(
        &mut g,
        Origin::Normative(must_parse("EN 1993-1-1:2005#5.5")),
        &[],
    );
    let scope = GoverningScope::new(StandardId::new("TCVN", "5575").with_edition("2012"));
    let meta = BTreeMap::new();

    let unbridged = check_governing_coherence(&g, &scope, &meta);
    assert_eq!(unbridged.aligned_nodes, vec![tcvn]);
    assert_eq!(unbridged.conflicts.len(), 1);
    assert_eq!(unbridged.conflicts.first().map(|c| c.id), Some(en));

    let unrelated = StandardBridgeRecord::new(
        StandardId::new("ISO", "1101"),
        StandardId::new("ASME", "Y14.5"),
        "unrelated bridge must not clear EN 1993",
    );
    let scope_wrong_bridge = scope.with_bridge(unrelated);
    let still_conflict = check_governing_coherence(&g, &scope_wrong_bridge, &meta);
    assert_eq!(still_conflict.conflicts.len(), 1);
    assert_eq!(still_conflict.bridged_nodes.len(), 0);
}

#[test]
fn parses_multi_citations_and_blake3_pinned_norm_refs() {
    let multi = match parse_multi_norm_refs(&[
        "NASA-STD-5012B:2019#4.2",
        "ASME BPVC VIII-1:2023#UG-27",
    ]) {
        Ok(list) => list,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    assert_eq!(multi.len(), 2);
    assert_eq!(multi.first().map(|r| r.body.as_str()), Some("NASA-STD"));
    assert_eq!(multi.first().map(|r| r.code.as_str()), Some("5012B"));
    assert_eq!(
        multi.first().and_then(|r| r.edition.as_deref()),
        Some("2019")
    );
    assert_eq!(multi.first().and_then(|r| r.clause.as_deref()), Some("4.2"));
    assert_eq!(multi.get(1).map(|r| r.body.as_str()), Some("ASME"));
    assert_eq!(multi.get(1).map(|r| r.code.as_str()), Some("BPVC VIII-1"));
    assert_eq!(
        multi.get(1).and_then(|r| r.edition.as_deref()),
        Some("2023")
    );
    assert_eq!(
        multi.get(1).and_then(|r| r.clause.as_deref()),
        Some("UG-27")
    );

    let seal = blake3::hash(b"NASA-STD-5012B:2019#4.2");
    let seal_hex = seal.to_hex();
    let pinned = match parse_pinned_norm_ref("NASA-STD-5012B:2019#4.2", seal_hex.as_str()) {
        Ok(r) => r,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    assert_eq!(pinned.source_digest, Some(*seal.as_bytes()));
    let std_id = StandardId::from_norm_ref(&pinned);
    assert_eq!(std_id.seal_id, Some(*seal.as_bytes()));

    let upper_pinned = match parse_pinned_norm_ref(
        "NASA-STD-5012B:2019#4.2",
        &seal_hex.as_str().to_ascii_uppercase(),
    ) {
        Ok(r) => r,
        Err(err) => {
            assert_eq!(err.to_string(), "");
            return;
        }
    };
    assert_eq!(upper_pinned.source_digest, Some(*seal.as_bytes()));

    let built = must_parse("ISO 1101")
        .with_edition("2017")
        .with_clause("17.2")
        .with_source_digest(*seal.as_bytes());
    assert_eq!(built.canonical_id(), "ISO 1101:2017#17.2");
    assert_eq!(built.source_digest, Some(*seal.as_bytes()));

    assert!(matches!(
        parse_pinned_norm_ref("ISO 1101:2017", "deadbeef"),
        Err(ProvenanceError::InvalidNormRef { .. })
    ));
    let bad_hex = "z".repeat(64);
    assert!(matches!(
        parse_pinned_norm_ref("ISO 1101:2017", &bad_hex),
        Err(ProvenanceError::InvalidNormRef { .. })
    ));
    assert!(matches!(
        parse_multi_norm_refs(&["ISO 1101:2017", "invalid"]),
        Err(ProvenanceError::InvalidNormRef { .. })
    ));
}

#[test]
fn release_gate_audit_ranks_open_and_expired_assumptions_with_metadata() {
    let mut g = ProvenanceGraph::new();
    let chamber_p = must_add(
        &mut g,
        Origin::Measured {
            reading: "18.4 MPa".to_owned(),
            instrument: Some("kulite-ch-3".to_owned()),
        },
        &[],
    );
    let cdr_high = must_add(
        &mut g,
        Origin::Assumed("film cooling effectiveness = 0.62".to_owned()),
        &[],
    );
    let unset_mid = must_add(
        &mut g,
        Origin::Assumed("injector discharge coeff = 0.71".to_owned()),
        &[],
    );
    let frr_deferred = must_add(
        &mut g,
        Origin::Assumed("plume radiation view factor = 0.14".to_owned()),
        &[],
    );

    let heat_flux = must_add(&mut g, Origin::Derived, &[chamber_p, cdr_high]);
    let wall_temp = must_add(&mut g, Origin::Derived, &[heat_flux, unset_mid]);
    let life_margin = must_add(&mut g, Origin::Derived, &[wall_temp, cdr_high]);
    let _nozzle_check = must_add(&mut g, Origin::Derived, &[life_margin, frr_deferred]);

    let mut meta = BTreeMap::new();
    meta.insert(chamber_p, OriginMetadata::measured(12, 0.008));
    meta.insert(cdr_high, OriginMetadata::assumed("CDR", "propulsion"));
    meta.insert(
        frr_deferred,
        OriginMetadata::assumed("FRR", "thermal-analysis"),
    );

    assert_eq!(meta.get(&chamber_p).and_then(|m| m.sample_count), Some(12));
    assert_eq!(meta.get(&chamber_p).and_then(|m| m.sigma), Some(0.008));

    let audit = release_gate_audit(&g, &meta, "cdr");
    assert!(audit.has_open());
    assert!(!audit.is_clear());
    assert_eq!(audit.gate, "cdr");
    assert_eq!(audit.deferred_assumptions, vec![frr_deferred]);
    assert_eq!(audit.open_assumptions.len(), 2);

    let first = audit.open_assumptions.first();
    let second = audit.open_assumptions.get(1);
    assert_eq!(first.map(|f| f.id), Some(cdr_high));
    assert_eq!(first.map(|f| f.status), Some(GateStatus::DueAtGate));
    assert_eq!(first.and_then(|f| f.owner.as_deref()), Some("propulsion"));
    assert_eq!(first.and_then(|f| f.until_gate.as_deref()), Some("CDR"));
    assert_eq!(first.map(|f| f.downstream_count), Some(4));

    assert_eq!(second.map(|f| f.id), Some(unset_mid));
    assert_eq!(second.map(|f| f.status), Some(GateStatus::Unset));
    assert_eq!(second.and_then(|f| f.owner.as_deref()), None);
    assert_eq!(second.map(|f| f.downstream_count), Some(3));

    let pdr_audit = release_gate_audit(&g, &meta, "PDR");
    assert_eq!(pdr_audit.open_assumptions.len(), 1);
    assert_eq!(
        pdr_audit.open_assumptions.first().map(|f| f.id),
        Some(unset_mid)
    );
    assert_eq!(pdr_audit.deferred_assumptions.len(), 2);
}
