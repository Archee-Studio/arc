use std::collections::BTreeMap;

use super::{
    ExactRat, LEAN4_NAMESPACE, Lean4BoundKind, Lean4BoundSpec, Lean4Status, export_lean4_bounds,
    export_lean4_certificate,
};
use crate::cert::{
    CertificateInput, ClashEntry, MarginEntry, ProofSummary, SCHEMA_VERSION, build_certificate,
};

const DOUBLE_SLASH: &str = concat!("/", "/");

#[test]
fn rational_encoding_round_trips_negative_zero_and_fractions() {
    let cases = [
        0.0_f64, -0.0, 1.0, -42.0, 0.25, -0.05, 315.125, -1.75e-4, 1.5e4,
    ];
    for val in cases {
        let rat = ExactRat::try_from_f64(val).unwrap();
        let rt = rat.to_f64_lossy();
        let expected = if val.abs() <= 0.0 { 0.0 } else { val };
        assert!(
            (rt - expected).abs() <= 1e-15,
            "round-trip mismatch for {val}: got {rt} via {rat:?}"
        );
    }
    let zero = ExactRat::try_from_f64(-0.0).unwrap();
    assert_eq!(zero.numer, 0);
    assert_eq!(zero.denom, 1);

    let frac = ExactRat::try_from_f64(-0.05).unwrap();
    assert_eq!(frac.numer, -5);
    assert_eq!(frac.denom, 100);
    assert_eq!(frac.to_lean4_rat(), "((-5 : Rat) / (100 : Rat))");

    assert!(ExactRat::try_from_f64(f64::NAN).is_none());
    assert!(ExactRat::try_from_f64(f64::INFINITY).is_none());
    assert!(ExactRat::try_from_f64(f64::NEG_INFINITY).is_none());
}

#[test]
fn verified_bounds_emit_zero_sorry_and_valid_namespace() {
    let items = [
        Lean4BoundSpec {
            name: "span.interval".to_owned(),
            kind: Lean4BoundKind::IntervalBound,
            lo: 9.8,
            hi: 10.2,
            target_lo: Some(9.5),
            target_hi: Some(10.5),
            margin: None,
            witness: BTreeMap::new(),
            unit: Some("mm".to_owned()),
            detail: "interval inside envelope".to_owned(),
        },
        Lean4BoundSpec {
            name: "frame.safety".to_owned(),
            kind: Lean4BoundKind::SafetyFactor,
            lo: 0.45,
            hi: 0.9,
            target_lo: Some(0.0),
            target_hi: None,
            margin: Some(0.45),
            witness: BTreeMap::new(),
            unit: None,
            detail: "positive safety margin".to_owned(),
        },
        Lean4BoundSpec {
            name: "stack.width".to_owned(),
            kind: Lean4BoundKind::ToleranceStack,
            lo: 29.7,
            hi: 30.3,
            target_lo: Some(29.5),
            target_hi: Some(30.5),
            margin: None,
            witness: BTreeMap::new(),
            unit: Some("mm".to_owned()),
            detail: "stack within limits".to_owned(),
        },
        Lean4BoundSpec {
            name: "reach.window".to_owned(),
            kind: Lean4BoundKind::KinematicWorkspace,
            lo: -120.0,
            hi: 120.0,
            target_lo: Some(-150.0),
            target_hi: Some(150.0),
            margin: None,
            witness: BTreeMap::new(),
            unit: Some("mm".to_owned()),
            detail: "workspace envelope".to_owned(),
        },
    ];
    let cert = export_lean4_bounds("valid_demo", &items);
    assert_eq!(cert.namespace, LEAN4_NAMESPACE);
    assert_eq!(cert.proved_count, 4);
    assert_eq!(cert.refuted_count, 0);
    assert_eq!(cert.unproved_count, 0);
    assert!(cert.lean_source.contains("namespace ArcheeProof"));
    assert!(cert.lean_source.contains("end ArcheeProof"));
    assert!(cert.lean_source.contains("norm_num"));
    assert!(!cert.lean_source.contains("sorry"));
    assert!(!cert.lean_source.contains(DOUBLE_SLASH));
    assert!(cert.lean_source.contains(&cert.certificate_sha256));
    assert!(cert.markdown_summary.contains("Proved"));
    assert!(cert.typst_summary.contains("#table("));
}

#[test]
fn counterexample_emits_explicit_witness_theorem() {
    let mut witness = BTreeMap::new();
    witness.insert("x".to_owned(), 2.0);
    let items = [
        Lean4BoundSpec {
            name: "bad.margin".to_owned(),
            kind: Lean4BoundKind::SafetyFactor,
            lo: -0.25,
            hi: 0.5,
            target_lo: Some(0.0),
            target_hi: None,
            margin: Some(-0.25),
            witness,
            unit: None,
            detail: "margin below zero".to_owned(),
        },
        Lean4BoundSpec {
            name: "bad.upper".to_owned(),
            kind: Lean4BoundKind::KinematicWorkspace,
            lo: 10.0,
            hi: 180.5,
            target_lo: Some(0.0),
            target_hi: Some(150.0),
            margin: None,
            witness: BTreeMap::new(),
            unit: Some("mm".to_owned()),
            detail: "upper envelope exceeded".to_owned(),
        },
    ];
    let cert = export_lean4_bounds("refuted_demo", &items);
    assert_eq!(cert.proved_count, 0);
    assert_eq!(cert.refuted_count, 2);
    assert!(
        cert.lean_source
            .contains("axiom bad_margin_counterexample_axiom")
    );
    assert!(cert.lean_source.contains("theorem bad_margin_refuted"));
    assert!(cert.lean_source.contains("theorem bad_upper_refuted"));
    assert!(cert.lean_source.contains("Verdict.refuted"));
    assert!(!cert.lean_source.contains("sorry"));
    assert!(!cert.lean_source.contains(DOUBLE_SLASH));
}

#[test]
fn export_is_deterministic_and_handles_name_collisions() {
    let items = [
        Lean4BoundSpec {
            name: "check-a".to_owned(),
            kind: Lean4BoundKind::IntervalBound,
            lo: 1.0,
            hi: 2.0,
            target_lo: None,
            target_hi: None,
            margin: None,
            witness: BTreeMap::new(),
            unit: None,
            detail: "first".to_owned(),
        },
        Lean4BoundSpec {
            name: "check/a".to_owned(),
            kind: Lean4BoundKind::IntervalBound,
            lo: 3.0,
            hi: 4.0,
            target_lo: None,
            target_hi: None,
            margin: None,
            witness: BTreeMap::new(),
            unit: None,
            detail: "second".to_owned(),
        },
    ];
    let first = export_lean4_bounds("det_demo", &items);
    let second = export_lean4_bounds("det_demo", &items);
    assert_eq!(first, second);
    assert_eq!(first.theorems[0].id, "check_a");
    assert_eq!(first.theorems[1].id, "check_a_2");
}

#[test]
fn verification_certificate_exports_proofs_margins_and_clashes() {
    let verify_cert = build_certificate(CertificateInput {
        model_sha256: "0123456789abcdef0123456789abcdef".to_owned(),
        passed: false,
        checks_total: 3,
        checks_passed: 2,
        clashes: vec![ClashEntry {
            a: "plate_a".to_owned(),
            b: "plate_b".to_owned(),
            at: [1.0, 2.0, 3.0],
            depth_mm: Some(2.5),
            escape: Some("shift plate_a +Z".to_owned()),
        }],
        interval_proofs: vec![
            ProofSummary {
                path: "panel.clearance".to_owned(),
                check: "c >= 0".to_owned(),
                method: "interval_bnb".to_owned(),
                status: "proved".to_owned(),
                boxes_checked: 8,
                min_margin: Some(0.125),
                detail: "proved over 8 box(es)".to_owned(),
            },
            ProofSummary {
                path: "panel.limit".to_owned(),
                check: "x >= 10".to_owned(),
                method: "interval_bnb".to_owned(),
                status: "counterexample".to_owned(),
                boxes_checked: 1,
                min_margin: None,
                detail: "counterexample observed=8.5000 bound=10.0000 at {\"x\": 8.5}".to_owned(),
            },
            ProofSummary {
                path: "panel.singular".to_owned(),
                check: "1 / x > 0".to_owned(),
                method: "interval_bnb".to_owned(),
                status: "undecided".to_owned(),
                boxes_checked: 0,
                min_margin: None,
                detail: "undecided (4 boxes left)".to_owned(),
            },
        ],
        m6_audit: None,
        headroom_top: vec![MarginEntry {
            rank: 1,
            path: "panel.margin".to_owned(),
            detail: "delta >= 0".to_owned(),
            margin_pct: 12.5,
            delta: 1.5,
        }],
    });
    let exported = export_lean4_certificate(&verify_cert);
    assert_eq!(exported.schema_version, SCHEMA_VERSION);
    assert_eq!(exported.certificate_sha256, verify_cert.certificate_sha256);
    assert_eq!(exported.proved_count, 2);
    assert_eq!(exported.refuted_count, 2);
    assert_eq!(exported.unproved_count, 1);
    assert_eq!(exported.theorems[0].status, Lean4Status::Proved);
    assert_eq!(exported.theorems[1].status, Lean4Status::Refuted);
    assert_eq!(exported.theorems[2].status, Lean4Status::Undecided);
    assert!(
        exported
            .lean_source
            .contains(&verify_cert.certificate_sha256)
    );
    assert!(
        exported
            .lean_source
            .contains("certificateVerdict : Verdict := Verdict.refuted")
    );
    assert!(!exported.lean_source.contains("sorry"));
    assert!(!exported.lean_source.contains(DOUBLE_SLASH));
}

#[test]
fn wide_rational_comparison_handles_high_precision_and_negative_values() {
    let a = ExactRat::try_from_f64(-1.000000000001).unwrap();
    let b = ExactRat::try_from_f64(-1.0).unwrap();
    assert!(a.cmp_exact(&b).is_lt());
    assert!(b.cmp_exact(&a).is_gt());
    assert!(a.cmp_exact(&a).is_eq());
}
