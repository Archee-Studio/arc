use arc_solid::{Body, Leaf, Outline, Pose, Shape};

use super::{
    AP242_SCHEMA, PmiDatum, PmiFinish, PmiFit, PmiModel, PmiTolerance, PmiToleranceKind,
    parse_step_pmi, step_ap242,
};
use crate::{FINE, brep, verify_step_bytes, whole};

fn sample_parts() -> Vec<(String, crate::Brep)> {
    let square = [(0.0, 0.0), (30.0, 0.0), (30.0, 20.0), (0.0, 20.0)];
    let shape = Shape::Extrude {
        outline: Outline::polygon(&square),
        length: 40.0,
    };
    let body = Body {
        path: "collar".to_owned(),
        leaves: vec![Leaf::new("body", shape, Pose::default())],
    };
    let s = whole(&body, FINE).unwrap();
    vec![("collar".to_owned(), brep(&s))]
}

fn sample_pmi() -> PmiModel {
    PmiModel {
        datums: vec![
            PmiDatum {
                label: "A".to_owned(),
                feature_path: "collar.bottom".to_owned(),
                axis: Some([0.0, 0.0, 1.0]),
            },
            PmiDatum {
                label: "B".to_owned(),
                feature_path: "collar.bore".to_owned(),
                axis: Some([1.0, 0.0, 0.0]),
            },
        ],
        tolerances: vec![
            PmiTolerance {
                kind: PmiToleranceKind::Flatness,
                feature_path: "collar.bottom".to_owned(),
                value_mm: 0.02,
                datum_refs: Vec::new(),
                modifier: None,
            },
            PmiTolerance {
                kind: PmiToleranceKind::Perpendicularity,
                feature_path: "collar.bore".to_owned(),
                value_mm: 0.05,
                datum_refs: vec!["A".to_owned()],
                modifier: Some("MMC".to_owned()),
            },
            PmiTolerance {
                kind: PmiToleranceKind::Position,
                feature_path: "collar.mount_hole".to_owned(),
                value_mm: 0.1,
                datum_refs: vec!["A".to_owned(), "B".to_owned()],
                modifier: Some("MMC".to_owned()),
            },
            PmiTolerance {
                kind: PmiToleranceKind::Runout,
                feature_path: "collar.outer".to_owned(),
                value_mm: 0.03,
                datum_refs: vec!["B".to_owned()],
                modifier: None,
            },
        ],
        fits: vec![PmiFit {
            feature_path: "collar.bore.d".to_owned(),
            nominal_mm: 25.0,
            fit_code: "H7".to_owned(),
            lower_mm: 0.0,
            upper_mm: 0.021,
        }],
        finishes: vec![PmiFinish {
            feature_path: "collar.bore".to_owned(),
            ra_um: 0.8,
        }],
    }
}

fn assert_ap242_entities(text: &str) {
    for needle in [
        AP242_SCHEMA,
        "DATUM_FEATURE(",
        "FLATNESS_TOLERANCE(",
        "PERPENDICULARITY_TOLERANCE(",
        "POSITION_TOLERANCE(",
        "CIRCULAR_RUNOUT_TOLERANCE(",
        "DIMENSIONAL_SIZE(",
        "PLUS_MINUS_TOLERANCE(",
        "surface_roughness_ra",
    ] {
        assert!(text.contains(needle), "missing {needle}");
    }
}

#[test]
fn ap242_step_emits_valid_schema_passes_proof_and_roundtrips_pmi() {
    let parts = sample_parts();
    let pmi = sample_pmi();
    let bytes = step_ap242("collar", &parts, &pmi).unwrap();

    let proof = verify_step_bytes(&bytes);
    assert!(proof.passed, "STEP verification failed: {:?}", proof.issues);

    let text = String::from_utf8(bytes).unwrap();
    assert_ap242_entities(&text);

    let parsed = parse_step_pmi(&text);
    assert_eq!(parsed.datums, pmi.datums);
    assert_eq!(parsed.tolerances.len(), pmi.tolerances.len());
    for (got, want) in parsed.tolerances.iter().zip(&pmi.tolerances) {
        assert_eq!(got.kind, want.kind);
        assert_eq!(got.feature_path, want.feature_path);
        assert!((got.value_mm - want.value_mm).abs() < 1e-9);
        assert_eq!(got.datum_refs, want.datum_refs);
        assert_eq!(got.modifier, want.modifier);
    }
    assert_eq!(parsed.fits.len(), 1);
    assert_eq!(parsed.fits[0].fit_code, "H7");
    assert!((parsed.fits[0].nominal_mm - 25.0).abs() < 1e-9);
    assert!((parsed.fits[0].upper_mm - 0.021).abs() < 1e-9);
    assert_eq!(parsed.finishes.len(), 1);
    assert!((parsed.finishes[0].ra_um - 0.8).abs() < 1e-9);
}

#[test]
fn ap242_handles_all_tolerance_kinds_and_empty_pmi() {
    let parts = sample_parts();
    let empty = PmiModel::default();
    let bytes = step_ap242("plain", &parts, &empty).unwrap();
    let proof = verify_step_bytes(&bytes);
    assert!(proof.passed, "{:?}", proof.issues);
    let parsed = parse_step_pmi(&String::from_utf8(bytes).unwrap());
    assert!(parsed.is_empty());

    let all_kinds = PmiModel {
        datums: vec![],
        tolerances: vec![
            PmiTolerance {
                kind: PmiToleranceKind::Concentricity,
                feature_path: "p.c".to_owned(),
                value_mm: 0.015,
                datum_refs: vec!["A".to_owned()],
                modifier: None,
            },
            PmiTolerance {
                kind: PmiToleranceKind::Cylindricity,
                feature_path: "p.cyl".to_owned(),
                value_mm: 0.01,
                datum_refs: vec![],
                modifier: None,
            },
            PmiTolerance {
                kind: PmiToleranceKind::Diameter,
                feature_path: "p.dia".to_owned(),
                value_mm: 0.04,
                datum_refs: vec![],
                modifier: Some("LMC".to_owned()),
            },
        ],
        fits: vec![],
        finishes: vec![],
    };
    let bytes = step_ap242("all_kinds", &parts, &all_kinds).unwrap();
    let proof = verify_step_bytes(&bytes);
    assert!(proof.passed, "{:?}", proof.issues);
    let parsed = parse_step_pmi(&String::from_utf8(bytes).unwrap());
    assert_eq!(parsed.tolerances.len(), 3);
    assert_eq!(parsed.tolerances[0].kind, PmiToleranceKind::Concentricity);
    assert_eq!(parsed.tolerances[0].datum_refs, vec!["A"]);
    assert_eq!(parsed.tolerances[1].kind, PmiToleranceKind::Cylindricity);
    assert_eq!(parsed.tolerances[2].kind, PmiToleranceKind::Diameter);
    assert_eq!(parsed.tolerances[2].modifier.as_deref(), Some("LMC"));
}
