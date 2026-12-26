use std::collections::BTreeMap;
use std::process::Command;

use super::eco::{
    BomChangeKind, BomLine, CheckOutcome, ParamValue, RevisionSnapshot, build_eco,
    render_eco_markdown, render_eco_typst,
};
use super::equality::{FormulaClaim, prove_dossier_equality};
use super::provenance::{FactOrigin, FactRecord, ProvenanceIssueKind, build_provenance_ledger};
use super::trace::{CheckBinding, SpecNeed, prove_spec_traceability};

fn claim(key: &str, claimed: f64, unit: &str, location: &str) -> FormulaClaim {
    FormulaClaim {
        key: key.to_owned(),
        claimed,
        unit: unit.to_owned(),
        location: location.to_owned(),
    }
}

fn live_map(pairs: &[(&str, f64)]) -> BTreeMap<String, f64> {
    pairs.iter().map(|&(k, v)| (k.to_owned(), v)).collect()
}

#[test]
fn equality_passes_within_tolerance_and_exact_zero() {
    let entries = vec![
        claim("shaft.diameter", 40.002, "mm", "sec 2.1"),
        claim("gear.torque", 250.0, "N*m", "sec 3.2"),
        claim("housing.offset", 0.0, "mm", "sec 4.0"),
    ];
    let live = live_map(&[
        ("shaft.diameter", 40.0),
        ("gear.torque", 250.1),
        ("housing.offset", 0.0),
    ]);
    let report = prove_dossier_equality(&entries, &live, 0.001);
    assert!(report.passed);
    assert_eq!(report.total_claims, 3);
    assert_eq!(report.matched, 3);
    assert!(report.mismatches.is_empty());
}

#[test]
fn equality_catches_stale_missing_and_non_finite_claims() {
    let entries = vec![
        claim("shaft.diameter", 42.0, "mm", "sec 2.1"),
        claim("gear.ratio", 3.5, "-", "sec 3.1"),
        claim("housing.offset", 0.5, "mm", "sec 4.0"),
        claim("bearing.life", f64::NAN, "h", "sec 5.0"),
        claim("key.width", 12.0, "mm", "sec 6.0"),
    ];
    let live = live_map(&[
        ("shaft.diameter", 40.0),
        ("housing.offset", 0.0),
        ("bearing.life", 12000.0),
        ("key.width", f64::INFINITY),
    ]);
    let report = prove_dossier_equality(&entries, &live, 0.01);
    assert!(!report.passed);
    assert_eq!(report.matched, 0);
    assert_eq!(report.mismatches.len(), 5);

    let shaft = report.mismatches.first();
    assert_eq!(shaft.map(|m| m.key.as_str()), Some("shaft.diameter"));
    assert_eq!(shaft.and_then(|m| m.live), Some(40.0));
    assert!(shaft.is_some_and(|m| (m.rel_err - 0.05).abs() < 1e-12));

    let keys: Vec<&str> = report.mismatches.iter().map(|m| m.key.as_str()).collect();
    assert_eq!(
        keys,
        vec![
            "shaft.diameter",
            "gear.ratio",
            "housing.offset",
            "bearing.life",
            "key.width"
        ]
    );
    assert_eq!(report.mismatches.get(1).and_then(|m| m.live), None);
    assert!(
        report
            .mismatches
            .iter()
            .skip(1)
            .all(|m| m.rel_err.is_infinite())
    );
}

#[test]
fn equality_rejects_negative_or_nan_tolerance() {
    let entries = vec![claim("shaft.d", 20.0, "mm", "sec 1")];
    let live = live_map(&[("shaft.d", 20.0)]);
    let neg = prove_dossier_equality(&entries, &live, -0.01);
    assert!(!neg.passed);
    assert_eq!(neg.mismatches.len(), 1);
    let nan = prove_dossier_equality(&[], &live, f64::NAN);
    assert!(!nan.passed);
}

#[test]
fn equality_exact_zero_tolerance_checks_identity() {
    let entries = vec![claim("mass.total", 10.0, "kg", "sec 1")];
    let ok = prove_dossier_equality(&entries, &live_map(&[("mass.total", 10.0)]), 0.0);
    assert!(ok.passed);
    let bad = prove_dossier_equality(&entries, &live_map(&[("mass.total", 10.0001)]), 0.0);
    assert!(!bad.passed);
}

fn need(id: &str, statement: &str, section: &str) -> SpecNeed {
    SpecNeed {
        id: id.to_owned(),
        statement: statement.to_owned(),
        section: section.to_owned(),
    }
}

fn pass_binding(check_id: &str, need_id: &str) -> CheckBinding {
    CheckBinding {
        check_id: check_id.to_owned(),
        need_id: need_id.to_owned(),
        passed: true,
        detail: String::new(),
    }
}

fn fail_binding(check_id: &str, need_id: &str) -> CheckBinding {
    CheckBinding {
        check_id: check_id.to_owned(),
        need_id: need_id.to_owned(),
        passed: false,
        detail: String::new(),
    }
}

#[test]
fn trace_passes_with_full_coverage_and_all_checks_passing() {
    let needs = vec![
        need("REQ-1", "Transmit 5 kW continuously", "sec 1"),
        need("REQ-2", "Bearing life >= 20000 h", "sec 2"),
    ];
    let checks = vec![
        pass_binding("CHK-1A", "REQ-1"),
        pass_binding("CHK-1B", "REQ-1"),
        pass_binding("CHK-2A", "REQ-2"),
    ];
    let report = prove_spec_traceability(&needs, &checks);
    assert!(report.passed);
    assert_eq!(report.total_needs, 2);
    assert_eq!(report.covered_needs, 2);
    assert_eq!(report.passing_needs, 2);
    assert!((report.coverage_pct - 100.0).abs() < 1e-12);
    assert!(report.orphaned_needs.is_empty());
    assert!(report.broken_needs.is_empty());
    assert!(report.dangling_checks.is_empty());
    assert_eq!(
        report.matrix.first().map(|row| row.check_ids.as_slice()),
        Some(["CHK-1A".to_owned(), "CHK-1B".to_owned()].as_slice())
    );
}

#[test]
fn trace_flags_orphaned_broken_and_dangling_entries() {
    let needs = vec![
        need("REQ-1", "Torque capacity", "sec 1"),
        need("REQ-2", "Thermal limit", "sec 2"),
        need("REQ-3", "Noise limit", "sec 3"),
    ];
    let checks = vec![
        pass_binding("CHK-1", "REQ-1"),
        pass_binding("CHK-2A", "REQ-2"),
        fail_binding("CHK-2B", "REQ-2"),
        pass_binding("CHK-X", "REQ-999"),
    ];
    let report = prove_spec_traceability(&needs, &checks);
    assert!(!report.passed);
    assert_eq!(report.total_needs, 3);
    assert_eq!(report.covered_needs, 2);
    assert_eq!(report.passing_needs, 1);
    assert!((report.coverage_pct - (200.0 / 3.0)).abs() < 1e-9);
    assert_eq!(report.orphaned_needs, vec!["REQ-3"]);
    assert_eq!(report.broken_needs, vec!["REQ-2"]);
    assert_eq!(report.dangling_checks, vec!["CHK-X"]);
}

#[test]
fn trace_empty_needs_is_vacuously_complete() {
    let report = prove_spec_traceability(&[], &[]);
    assert!(report.passed);
    assert!((report.coverage_pct - 100.0).abs() < 1e-12);
}

fn fact(key: &str, value: &str, unit: &str, origin: FactOrigin, section: &str) -> FactRecord {
    FactRecord {
        key: key.to_owned(),
        value: value.to_owned(),
        unit: unit.to_owned(),
        origin,
        section: section.to_owned(),
    }
}

#[test]
fn provenance_passes_when_all_origins_are_documented() {
    let facts = vec![
        fact("input.power", "5.5", "kW", FactOrigin::Given, "sec 1"),
        fact(
            "mat.yield",
            "355",
            "MPa",
            FactOrigin::CatalogSource("EN 10025-2".to_owned()),
            "sec 1",
        ),
        fact("shaft.runout", "0.02", "mm", FactOrigin::Measured, "sec 2"),
        fact(
            "env.temp",
            "40",
            "C",
            FactOrigin::Assumed("indoor industrial enclosure ambient".to_owned()),
            "sec 1",
        ),
        fact("torque", "36.5", "N*m", FactOrigin::Derived, "sec 2"),
    ];
    let ledger = build_provenance_ledger(&facts);
    assert!(ledger.passed);
    assert_eq!(ledger.total_facts, 5);
    assert_eq!(ledger.tagged_facts, 5);
    assert_eq!(ledger.given_count, 1);
    assert_eq!(ledger.catalog_count, 1);
    assert_eq!(ledger.measured_count, 1);
    assert_eq!(ledger.assumed_count, 1);
    assert_eq!(ledger.derived_count, 1);
    assert_eq!(ledger.untagged_count, 0);
    assert!((ledger.provenance_coverage_pct - 100.0).abs() < 1e-12);
    assert!(ledger.issues.is_empty());
}

#[test]
fn provenance_flags_missing_reason_empty_catalog_and_untagged() {
    let facts = vec![
        fact("load.factor", "1.25", "-", FactOrigin::Untagged, "sec 2"),
        fact(
            "coeff.friction",
            "0.12",
            "-",
            FactOrigin::Assumed("   ".to_owned()),
            "sec 1",
        ),
        fact(
            "bearing.c0",
            "18.6",
            "kN",
            FactOrigin::CatalogSource(String::new()),
            "sec 3",
        ),
        fact("input.speed", "1440", "rpm", FactOrigin::Given, "sec 1"),
    ];
    let ledger = build_provenance_ledger(&facts);
    assert!(!ledger.passed);
    assert_eq!(ledger.total_facts, 4);
    assert_eq!(ledger.tagged_facts, 1);
    assert!((ledger.provenance_coverage_pct - 25.0).abs() < 1e-12);
    let issues: Vec<(&str, ProvenanceIssueKind)> = ledger
        .issues
        .iter()
        .map(|i| (i.key.as_str(), i.kind))
        .collect();
    assert_eq!(
        issues,
        vec![
            (
                "coeff.friction",
                ProvenanceIssueKind::MissingAssumptionReason
            ),
            ("load.factor", ProvenanceIssueKind::UntaggedMagicConstant),
            ("bearing.c0", ProvenanceIssueKind::EmptyCatalogCitation),
        ]
    );
}

fn param(value: f64, unit: &str) -> ParamValue {
    ParamValue {
        value,
        unit: unit.to_owned(),
    }
}

fn bom(part_number: &str, description: &str, qty: u32) -> BomLine {
    BomLine {
        part_number: part_number.to_owned(),
        description: description.to_owned(),
        qty,
    }
}

fn sample_snapshots() -> (RevisionSnapshot, RevisionSnapshot) {
    let mut old = RevisionSnapshot {
        mass_kg: 40.0,
        bom: vec![
            bom("BRG-6208", "Deep groove ball bearing", 2),
            bom("BOLT-M8x25", "Hex bolt M8 x 25", 8),
            bom("SEAL-40x55", "Radial lip seal", 2),
        ],
        ..RevisionSnapshot::default()
    };
    old.params.insert("shaft.d".to_owned(), param(40.0, "mm"));
    old.params
        .insert("gear.module".to_owned(), param(3.0, "mm"));
    old.params
        .insert("legacy.shim".to_owned(), param(0.5, "mm"));
    old.params.insert("unchanged".to_owned(), param(12.0, "mm"));
    old.checks.insert("bending_stress".to_owned(), true);
    old.checks.insert("bearing_life".to_owned(), false);
    old.checks.insert("bolt_shear".to_owned(), true);

    let mut new = RevisionSnapshot {
        mass_kg: 42.0,
        bom: vec![
            bom("BRG-6208", "Deep groove ball bearing", 2),
            bom("BOLT-M8x25", "Hex bolt M8 x 25", 10),
            bom("SHIM-0.2", "Alignment shim 0.2 mm", 4),
        ],
        ..RevisionSnapshot::default()
    };
    new.params.insert("shaft.d".to_owned(), param(44.0, "mm"));
    new.params
        .insert("gear.module".to_owned(), param(3.0, "mm"));
    new.params.insert("wall.min".to_owned(), param(8.0, "mm"));
    new.params.insert("unchanged".to_owned(), param(12.0, "mm"));
    new.checks.insert("bending_stress".to_owned(), false);
    new.checks.insert("bearing_life".to_owned(), true);
    new.checks.insert("bolt_shear".to_owned(), true);
    new.checks.insert("cast_draft".to_owned(), true);
    (old, new)
}

#[test]
fn eco_computes_exact_semantic_delta_and_flags_regression() {
    let (old, new) = sample_snapshots();
    let eco = build_eco("Rev A", "Rev B", &old, &new);

    assert_eq!(eco.rev_from, "Rev A");
    assert_eq!(eco.rev_to, "Rev B");
    assert!((eco.mass_delta_kg - 2.0).abs() < 1e-12);
    assert!((eco.mass_delta_pct.unwrap_or(0.0) - 5.0).abs() < 1e-12);
    assert!(eco.has_regression);

    let param_keys: Vec<&str> = eco.param_changes.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(param_keys, vec!["legacy.shim", "shaft.d", "wall.min"]);
    assert_eq!(eco.param_changes.first().and_then(|p| p.new), None);
    assert!(
        eco.param_changes
            .get(1)
            .and_then(|p| p.delta_pct)
            .is_some_and(|pct| (pct - 10.0).abs() < 1e-12)
    );
    assert_eq!(eco.param_changes.get(2).and_then(|p| p.old), None);

    let bom_summary: Vec<(&str, BomChangeKind, Option<u32>, Option<u32>)> = eco
        .bom_changes
        .iter()
        .map(|b| (b.part_number.as_str(), b.kind, b.old_qty, b.new_qty))
        .collect();
    assert_eq!(
        bom_summary,
        vec![
            ("BOLT-M8x25", BomChangeKind::QtyChanged, Some(8), Some(10)),
            ("SEAL-40x55", BomChangeKind::Removed, Some(2), None),
            ("SHIM-0.2", BomChangeKind::Added, None, Some(4)),
        ]
    );

    let check_summary: Vec<(&str, CheckOutcome)> = eco
        .check_changes
        .iter()
        .map(|c| (c.check_id.as_str(), c.outcome))
        .collect();
    assert_eq!(
        check_summary,
        vec![
            ("bearing_life", CheckOutcome::NewlyPassing),
            ("bending_stress", CheckOutcome::Regression),
            ("cast_draft", CheckOutcome::AddedPassing),
        ]
    );
}

#[test]
fn eco_identical_snapshots_report_no_changes_or_regression() {
    let (old, _) = sample_snapshots();
    let eco = build_eco("Rev A", "Rev A", &old, &old);
    assert!(!eco.has_regression);
    assert!(eco.param_changes.is_empty());
    assert!(eco.bom_changes.is_empty());
    assert!(eco.check_changes.is_empty());
    assert!((eco.mass_delta_kg).abs() < 1e-12);
    assert!((eco.mass_delta_pct.unwrap_or(1.0)).abs() < 1e-12);

    let md = render_eco_markdown(&eco);
    assert!(md.contains("No parameter changes."));
    assert!(md.contains("No BOM changes."));
    assert!(md.contains("No verification check changes."));
    assert!(!md.contains("Regression!"));
}

#[test]
fn eco_handles_unit_change_and_special_chars_in_renderers() {
    let mut old = RevisionSnapshot {
        mass_kg: 0.0,
        bom: vec![bom("PART_#1", "Bracket [left] *A* | B", 1)],
        ..RevisionSnapshot::default()
    };
    old.params.insert("len_1".to_owned(), param(1.0, "m"));
    old.checks.insert("chk_#1<x>".to_owned(), true);

    let mut new = RevisionSnapshot {
        mass_kg: 5.0,
        bom: vec![bom("PART_#1", "Bracket [left] *A* | B", 2)],
        ..RevisionSnapshot::default()
    };
    new.params.insert("len_1".to_owned(), param(1000.0, "mm"));
    new.checks.insert("chk_#1<x>".to_owned(), false);

    let eco = build_eco("R0", "R1", &old, &new);
    assert_eq!(eco.mass_delta_pct, None);
    let len_change = eco.param_changes.first();
    assert_eq!(len_change.and_then(|p| p.delta_pct), None);
    assert_eq!(len_change.map(|p| p.unit.as_str()), Some("m -> mm"));
    assert!(eco.has_regression);

    let md = render_eco_markdown(&eco);
    assert!(md.contains("Regression!"));
    assert!(md.contains("Bracket [left] *A* \\| B"));

    let typ = render_eco_typst(&eco);
    assert!(typ.contains("Regression!"));
    assert!(!typ.contains("rgb("));
    assert!(!typ.contains("fill: red"));
    assert!(!typ.contains("fill: green"));
    assert!(!typ.contains("fill: blue"));

    let lower = format!("{md}\n{typ}").to_lowercase();
    for forbidden in ["university", "professor"] {
        assert!(!lower.contains(forbidden));
    }

    if let Ok(status) = Command::new("typst").arg("--version").output()
        && status.status.success()
    {
        let dir = std::env::temp_dir().join(format!("arc-dossier-eco-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let typ_path = dir.join("eco.typ");
        let pdf_path = dir.join("eco.pdf");
        assert!(std::fs::write(&typ_path, &typ).is_ok());
        let out = Command::new("typst")
            .args(["compile"])
            .arg(&typ_path)
            .arg(&pdf_path)
            .output();
        let cleaned = std::fs::remove_dir_all(&dir);
        assert!(
            matches!(out, Ok(ref res) if res.status.success()),
            "typst compile failed: {out:?}"
        );
        assert!(cleaned.is_ok(), "failed removing temp dir: {cleaned:?}");
    }
}
