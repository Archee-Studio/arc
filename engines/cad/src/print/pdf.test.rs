use super::{Mark, Plot, Step, drawn};
use crate::flat::P2;
use crate::print::font::Font;
use std::collections::BTreeMap;

#[test]
fn colored_shade_emits_pdf_rgb_operator_and_plain_emits_gray() {
    let plot = Plot {
        width: 50.0,
        height: 50.0,
        marks: vec![Mark::Shade {
            steps: vec![
                Step::Move(P2::new(5.0, 5.0)),
                Step::Line(P2::new(25.0, 5.0)),
                Step::Line(P2::new(15.0, 25.0)),
                Step::Close,
            ],
            gray: 0.6,
        }],
        ..Plot::default()
    };
    let font = Font::shared().unwrap();
    let colored = String::from_utf8_lossy(
        &drawn(&plot, &[[0.86, 0.72, 0.32]], font, &mut BTreeMap::new()).finish(),
    )
    .into_owned();
    assert!(colored.contains("0.86 0.72 0.32 rg"), "{colored}");
    assert!(colored.contains("0 g"), "{colored}");

    let plain = String::from_utf8_lossy(&drawn(&plot, &[], font, &mut BTreeMap::new()).finish())
        .into_owned();
    assert!(plain.contains("0.6 g"), "{plain}");
    assert!(!plain.contains(" rg"), "{plain}");
}

#[test]
fn coincident_duplicate_lines_emit_single_pdf_stroke_with_highest_priority() {
    let seg = |a: P2, b: P2, width: f64, dash: Vec<f64>| Mark::Line {
        steps: vec![Step::Move(a), Step::Line(b)],
        width,
        dash,
    };
    let plot = Plot {
        width: 50.0,
        height: 50.0,
        marks: vec![
            seg(P2::new(5.0, 5.0), P2::new(45.0, 5.0), 0.25, vec![3.0, 0.75]),
            seg(P2::new(45.0, 5.0), P2::new(5.0, 5.0), 0.5, Vec::new()),
            seg(P2::new(5.0, 5.0), P2::new(45.0, 5.0), 0.25, Vec::new()),
        ],
        ..Plot::default()
    };
    let font = Font::shared().unwrap();
    let stream = String::from_utf8_lossy(&drawn(&plot, &[], font, &mut BTreeMap::new()).finish())
        .into_owned();
    assert_eq!(
        stream.lines().filter(|line| *line == "S").count(),
        1,
        "{stream}"
    );
    assert!(stream.contains("0.5 w"), "{stream}");
    assert!(stream.contains("[] 0 d"), "{stream}");
}

#[test]
fn dim_text_emits_white_mask_rect_before_text_and_frame_text_does_not() {
    use crate::flat::Ink;
    use crate::paper::{Anchor, Words};
    let words = |text: &str, at: P2, turn: f64| Words {
        at,
        text: text.to_owned(),
        height: 3.5,
        turn,
        anchor: Anchor::Middle,
        ink: Ink::Dim,
    };
    let font = Font::shared().unwrap();
    let horiz = Plot {
        width: 80.0,
        height: 80.0,
        marks: vec![Mark::Text(
            words("\u{2300}100 k6", P2::new(40.0, 40.0), 0.0),
            true,
        )],
        ..Plot::default()
    };
    let out = String::from_utf8_lossy(&drawn(&horiz, &[], font, &mut BTreeMap::new()).finish())
        .into_owned();
    let mask_pos = out.find("1 g\n").expect("white fill");
    let fill_pos = out[mask_pos..]
        .find("\nh\nf\n0 g\n")
        .expect("closed rect fill");
    let text_pos = out.find("BT\n").expect("text block");
    assert!(mask_pos + fill_pos < text_pos, "{out}");
    assert!(out.contains("0 Tr\n"), "{out}");
    assert!(!out.contains("1 Tr\n"), "{out}");

    let rot = Plot {
        width: 80.0,
        height: 80.0,
        marks: vec![Mark::Text(
            words(
                "\u{2300}120",
                P2::new(40.0, 40.0),
                std::f64::consts::FRAC_PI_2,
            ),
            true,
        )],
        ..Plot::default()
    };
    let rot_out = String::from_utf8_lossy(&drawn(&rot, &[], font, &mut BTreeMap::new()).finish())
        .into_owned();
    let rmask = rot_out.find("1 g\n").expect("rotated white fill");
    let rtext = rot_out.find("BT\n").expect("rotated text block");
    assert!(rmask < rtext, "{rot_out}");
    assert!(rot_out.contains("0 1 -1 0"), "{rot_out}");

    let plain = Plot {
        width: 80.0,
        height: 80.0,
        marks: vec![Mark::Text(words("TITLE", P2::new(40.0, 40.0), 0.0), false)],
        ..Plot::default()
    };
    let plain_out =
        String::from_utf8_lossy(&drawn(&plain, &[], font, &mut BTreeMap::new()).finish())
            .into_owned();
    assert!(!plain_out.contains("1 g\n"), "{plain_out}");
    assert!(plain_out.contains("BT\n"), "{plain_out}");
}

#[test]
fn pdf_emits_iso_boxes_metadata_viewer_prefs_and_ocg_layers() {
    use super::pdf_plot;
    use crate::flat::Ink;
    use crate::paper::{Anchor, Words};
    let plot = Plot {
        width: 210.0,
        height: 297.0,
        title: Some("AB-12 Shaft assembly".to_owned()),
        source: Some("arc-source:00ff:shaft.arcl:shaft;".to_owned()),
        about: vec!["ISO 128".to_owned(), "Rev A".to_owned()],
        marks: vec![
            Mark::Line {
                steps: vec![
                    Step::Move(P2::new(10.0, 10.0)),
                    Step::Line(P2::new(50.0, 10.0)),
                ],
                width: 0.5,
                dash: Vec::new(),
            },
            Mark::Line {
                steps: vec![
                    Step::Move(P2::new(10.0, 20.0)),
                    Step::Line(P2::new(50.0, 20.0)),
                ],
                width: 0.25,
                dash: vec![3.0, 1.0],
            },
            Mark::Text(
                Words {
                    at: P2::new(30.0, 30.0),
                    text: "\u{2300}20 \u{00D8}20".to_owned(),
                    height: 3.5,
                    turn: 0.0,
                    anchor: Anchor::Middle,
                    ink: Ink::Dim,
                },
                true,
            ),
            Mark::Shade {
                steps: vec![
                    Step::Move(P2::new(10.0, 40.0)),
                    Step::Line(P2::new(30.0, 40.0)),
                    Step::Line(P2::new(20.0, 60.0)),
                    Step::Close,
                ],
                gray: 0.75,
            },
        ],
        smooth: false,
    };
    let bytes = pdf_plot(&plot).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/CropBox"), "{text}");
    assert!(text.contains("/TrimBox"), "{text}");
    assert!(text.contains("/Title (AB-12 Shaft assembly)"), "{text}");
    assert!(
        text.contains("/Keywords (arc-source:00ff:shaft.arcl:shaft;)"),
        "{text}"
    );
    assert!(text.contains("/Subject (ISO 128 | Rev A)"), "{text}");
    assert!(
        text.contains("/Producer (Arc PDF Writer (ISO 32000-2))"),
        "{text}"
    );
    assert!(text.contains("/PrintScaling /None"), "{text}");
    assert!(text.contains("/DisplayDocTitle true"), "{text}");
    assert!(text.contains("/Lang (en)"), "{text}");
    assert!(text.contains("/OCProperties"), "{text}");
    assert!(text.contains("/Type /OCG"), "{text}");
    assert!(text.contains("/Name (Geometry)"), "{text}");
    assert!(text.contains("/Name (Hidden and Center)"), "{text}");
    assert!(text.contains("/Name (Annotations)"), "{text}");
    assert!(text.contains("/Name (Shading)"), "{text}");
    assert!(text.contains("/OC /L0 BDC"), "{text}");
    assert!(text.contains("/OC /L1 BDC"), "{text}");
    assert!(text.contains("/OC /L2 BDC"), "{text}");
    assert!(text.contains("/OC /L3 BDC"), "{text}");
    assert!(text.contains("EMC"), "{text}");
    assert!(text.contains("0 j\n4 M\n"), "{text}");
    assert!(text.contains("<2300>"), "{text}");
    assert!(!text.contains("<00D8>"), "{text}");
}

#[test]
fn smooth_plot_uses_round_join_and_dashed_lines_use_miter_join() {
    let font = Font::shared().unwrap();
    let plot = Plot {
        width: 50.0,
        height: 50.0,
        smooth: true,
        marks: vec![
            Mark::Line {
                steps: vec![
                    Step::Move(P2::new(5.0, 5.0)),
                    Step::Line(P2::new(25.0, 5.0)),
                ],
                width: 0.5,
                dash: Vec::new(),
            },
            Mark::Line {
                steps: vec![
                    Step::Move(P2::new(5.0, 15.0)),
                    Step::Line(P2::new(25.0, 15.0)),
                ],
                width: 0.25,
                dash: vec![3.0, 1.0],
            },
        ],
        ..Plot::default()
    };
    let out = String::from_utf8_lossy(&drawn(&plot, &[], font, &mut BTreeMap::new()).finish())
        .into_owned();
    assert!(out.contains("1 j\n"), "{out}");
    assert!(out.contains("0 j\n"), "{out}");
}
