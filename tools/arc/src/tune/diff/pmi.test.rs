use arc_mesh::{
    FINE, PmiDatum, PmiFinish, PmiFit, PmiModel, PmiTolerance, PmiToleranceKind, brep,
    parse_step_pmi, step_ap242, whole,
};
use arc_solid::{Body, Leaf, Outline, Pose, Shape};

use super::{PmiChangeKind, diff_pmi, extract_pmi, render_pmi_json, render_pmi_text};
use crate::folder::find;

fn sample_brep() -> Vec<(String, arc_mesh::Brep)> {
    let sq = [(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)];
    let body = Body {
        path: "hub".to_owned(),
        leaves: vec![Leaf::new(
            "body",
            Shape::Extrude {
                outline: Outline::polygon(&sq),
                length: 30.0,
            },
            Pose::default(),
        )],
    };
    vec![("hub".to_owned(), brep(&whole(&body, FINE).unwrap()))]
}

#[test]
fn diff_pmi_classifies_tightened_loosened_datum_shift_and_finish() {
    let old = PmiModel {
        datums: vec![PmiDatum {
            label: "A".to_owned(),
            feature_path: "hub.base".to_owned(),
            axis: Some([0.0, 0.0, 1.0]),
        }],
        tolerances: vec![
            PmiTolerance {
                kind: PmiToleranceKind::Flatness,
                feature_path: "hub.base".to_owned(),
                value_mm: 0.05,
                datum_refs: vec![],
                modifier: None,
            },
            PmiTolerance {
                kind: PmiToleranceKind::Perpendicularity,
                feature_path: "hub.bore".to_owned(),
                value_mm: 0.02,
                datum_refs: vec!["A".to_owned()],
                modifier: None,
            },
        ],
        fits: vec![PmiFit {
            feature_path: "hub.bore.d".to_owned(),
            nominal_mm: 20.0,
            fit_code: "H7".to_owned(),
            lower_mm: 0.0,
            upper_mm: 0.021,
        }],
        finishes: vec![PmiFinish {
            feature_path: "hub.bore".to_owned(),
            ra_um: 1.6,
        }],
    };
    let new = PmiModel {
        datums: vec![PmiDatum {
            label: "A".to_owned(),
            feature_path: "hub.top".to_owned(),
            axis: Some([0.0, 0.0, 1.0]),
        }],
        tolerances: vec![
            PmiTolerance {
                kind: PmiToleranceKind::Flatness,
                feature_path: "hub.base".to_owned(),
                value_mm: 0.02,
                datum_refs: vec![],
                modifier: None,
            },
            PmiTolerance {
                kind: PmiToleranceKind::Perpendicularity,
                feature_path: "hub.bore".to_owned(),
                value_mm: 0.05,
                datum_refs: vec!["A".to_owned()],
                modifier: None,
            },
        ],
        fits: vec![PmiFit {
            feature_path: "hub.bore.d".to_owned(),
            nominal_mm: 20.0,
            fit_code: "H6".to_owned(),
            lower_mm: 0.0,
            upper_mm: 0.013,
        }],
        finishes: vec![PmiFinish {
            feature_path: "hub.bore".to_owned(),
            ra_um: 0.8,
        }],
    };

    let step_old = String::from_utf8(step_ap242("hub", &sample_brep(), &old).unwrap()).unwrap();
    let step_new = String::from_utf8(step_ap242("hub", &sample_brep(), &new).unwrap()).unwrap();
    let report = diff_pmi(&parse_step_pmi(&step_old), &parse_step_pmi(&step_new));

    assert!(report.breaking);
    assert_eq!(report.datum_shifted, 1);
    assert_eq!(report.tightened, 2);
    assert_eq!(report.loosened, 1);
    assert_eq!(report.finish_changed, 1);
    assert!(
        report
            .changes
            .iter()
            .any(|c| c.kind == PmiChangeKind::Tightened && c.feature_path == "hub.base")
    );
    assert!(
        report
            .changes
            .iter()
            .any(|c| c.kind == PmiChangeKind::DatumShifted && c.category == "datum")
    );

    let text = render_pmi_text(&report);
    assert!(text.contains("BREAKING"), "{text}");
    assert!(text.contains("tightened"), "{text}");
    assert!(text.contains("datum_shifted"), "{text}");
    let json = render_pmi_json(&report).unwrap();
    let val: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(val["breaking"], true);
}

#[test]
fn extracts_pmi_directly_from_evaluated_arcl_design() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sleeve.arcl");
    std::fs::write(
        &path,
        r#"arc 0.1.0

part sleeve {
  in bore_d = 25 mm @ H7
  material = "S235"
  body = tube { d = 40 mm, bore = bore_d, length = 30 mm }
  cad = {
    roughness = "Ra 1.6",
    marks = [
      { face = "body.start", datum = "A" },
      { face = "body.side", tolerance = "perpendicularity", value = 0.03 mm, to = "A", material = "most" },
      { face = "body.side", ra = 0.8 }
    ]
  }
}
"#,
    )
    .unwrap();
    let (design, _) = find::build(path.to_str().unwrap(), None).unwrap();
    let pmi = extract_pmi(&design);

    assert_eq!(pmi.datums.len(), 1);
    assert_eq!(pmi.datums[0].label, "A");
    assert_eq!(pmi.tolerances.len(), 1);
    assert_eq!(pmi.tolerances[0].kind, PmiToleranceKind::Perpendicularity);
    assert!((pmi.tolerances[0].value_mm - 0.03).abs() < 1e-9);
    assert_eq!(pmi.tolerances[0].datum_refs, vec!["A"]);
    assert_eq!(pmi.tolerances[0].modifier.as_deref(), Some("MMC"));
    assert!(
        pmi.fits
            .iter()
            .any(|f| f.fit_code == "H7" && (f.nominal_mm - 25.0).abs() < 1e-6)
    );
    assert!(pmi.finishes.iter().any(|f| (f.ra_um - 0.8).abs() < 1e-6));
    assert!(pmi.finishes.iter().any(|f| (f.ra_um - 1.6).abs() < 1e-6));
}
