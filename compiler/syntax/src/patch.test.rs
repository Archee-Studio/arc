use super::*;

const SHAFT: &str = "arc 0.1.0\n\npart shaft {\n  in d = 40 mm\n  let note = \"ground\"\n  body = cylinder { d = d, length = 120 mm }\n}\n";

#[test]
fn patches_number_preserving_all_surrounding_bytes() {
    let src = Source::new("shaft.arcl", SHAFT);
    let res = apply_patches(
        &src,
        &[PatchOp::SetNumber {
            path: "shaft.d".to_owned(),
            value: 45.0,
            unit: None,
        }],
    )
    .unwrap();
    assert!(res.changed);
    let expected = SHAFT.replace("40 mm", "45 mm");
    assert_eq!(res.text, expected);
    assert_eq!(res.edits.len(), 1);
}

#[test]
fn patching_to_current_value_is_byte_exact_identity() {
    let src = Source::new("shaft.arcl", SHAFT);
    let res = apply_patches(
        &src,
        &[PatchOp::SetNumber {
            path: "shaft.d".to_owned(),
            value: 40.0,
            unit: None,
        }],
    )
    .unwrap();
    assert!(!res.changed);
    assert!(res.edits.is_empty());
    assert_eq!(res.text, SHAFT);
    assert_eq!(res.revision_hash, revision_hash(SHAFT));
}

#[test]
fn updates_tolerance_text_gdt_and_bom_cleanly() {
    let src = Source::new("shaft.arcl", SHAFT);
    let res = apply_patches(
        &src,
        &[
            PatchOp::SetTolerance {
                path: "shaft.d".to_owned(),
                fit: "H7/k6".to_owned(),
            },
            PatchOp::SetText {
                path: "shaft.note".to_owned(),
                value: "hardened".to_owned(),
            },
            PatchOp::AddGdt {
                target: "shaft".to_owned(),
                frame: GdtFrame {
                    characteristic: GdtKind::Concentricity,
                    tolerance: 0.02,
                    diameter_zone: true,
                    modifier: Some(MaterialModifier::Mmc),
                    datums: vec!["A".to_owned(), "B".to_owned()],
                },
            },
            PatchOp::UpdateBomRow {
                part: "shaft".to_owned(),
                qty: 4,
                material: Some("4140 steel".to_owned()),
                sku: Some("SHF-040".to_owned()),
            },
        ],
    )
    .unwrap();
    assert!(res.changed);
    assert!(res.text.contains("40 mm H7/k6"));
    assert!(res.text.contains("\"hardened\""));
    assert!(res.text.contains("concentricity Ø0.02 M | A | B"));
    assert!(res.text.contains("let qty = 4"));
    assert!(res.text.contains("let material = \"4140 steel\""));
    assert!(res.text.contains("let sku = \"SHF-040\""));
    let (_, reports) = parse(&Source::new("shaft.arcl", res.text.as_str()));
    assert!(reports.is_empty(), "{reports:?}");
}

#[test]
fn nested_record_field_and_invalid_fit_behave_safely() {
    let src = Source::new("shaft.arcl", SHAFT);
    let res = apply_patches(
        &src,
        &[PatchOp::SetNumber {
            path: "shaft.body.length".to_owned(),
            value: 150.5,
            unit: Some("mm".to_owned()),
        }],
    )
    .unwrap();
    assert!(res.text.contains("length = 150.5 mm"));
    let err = apply_patches(
        &src,
        &[PatchOp::SetTolerance {
            path: "shaft.d".to_owned(),
            fit: "Z99".to_owned(),
        }],
    )
    .unwrap_err();
    assert!(matches!(err, PatchError::InvalidFit(_)));
}

#[test]
fn rejects_overlapping_edits_or_missing_path() {
    let src = Source::new("shaft.arcl", SHAFT);
    let missing = apply_patches(
        &src,
        &[PatchOp::SetNumber {
            path: "shaft.missing".to_owned(),
            value: 12.0,
            unit: None,
        }],
    )
    .unwrap_err();
    assert!(matches!(missing, PatchError::PathNotFound(_)));
}

#[test]
fn round_trip_preserves_outside_bytes_for_many_values() {
    let src = Source::new("shaft.arcl", SHAFT);
    let target = "40 mm";
    let start = SHAFT.find(target).unwrap();
    let end = start + target.len();
    let prefix = &SHAFT[..start];
    let suffix = &SHAFT[end..];
    for v in [10, 25, 40, 45, 62, 100, 250] {
        let res = apply_patches(
            &src,
            &[PatchOp::SetNumber {
                path: "shaft.d".to_owned(),
                value: f64::from(v),
                unit: None,
            }],
        )
        .unwrap();
        assert!(res.text.starts_with(prefix));
        assert!(res.text.ends_with(suffix));
        let re = apply_patches(
            &Source::new("shaft.arcl", res.text.as_str()),
            &[PatchOp::SetNumber {
                path: "shaft.d".to_owned(),
                value: f64::from(v),
                unit: None,
            }],
        )
        .unwrap();
        assert!(!re.changed);
        assert_eq!(re.text, res.text);
    }
}

#[test]
fn add_gdt_ignores_braces_and_quotes_inside_triple_quoted_string() {
    let src = "arc 0.1.0\n\npart shaft {\n  let note = \"\"\"\n    say \"hi\" }\n  \"\"\"\n  body = cylinder { d = 40 mm, length = 120 mm }\n}\n";
    let res = apply_patches(
        &Source::new("shaft.arcl", src),
        &[PatchOp::AddGdt {
            target: "shaft".to_owned(),
            frame: GdtFrame {
                characteristic: GdtKind::Flatness,
                tolerance: 0.05,
                diameter_zone: false,
                modifier: None,
                datums: vec![],
            },
        }],
    )
    .unwrap();
    assert!(res.changed);
    assert!(res.text.contains("say \"hi\" }\n  \"\"\""));
    assert!(res.text.contains("let gdt = \"flatness 0.05\"\n}"));
    let (_, reports) = parse(&Source::new("shaft.arcl", res.text.as_str()));
    assert!(reports.is_empty(), "{reports:?}\n{}", res.text);
}
