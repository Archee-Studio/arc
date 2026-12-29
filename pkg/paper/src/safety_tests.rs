use crate::ink::angle::Angle;
use crate::ink::flat::{Ink, P2, Path2, Stroke};
use crate::ink::paper::{Anchor, Hatch, Item, Sheet, Spot, Words};
use crate::write::outfile::{coded, dxf};
use crate::write::print::page::Plot;
use crate::write::svg::svg;

#[test]
fn nan_hatch_gap_falls_back_to_solid_fill() {
    let mut sheet = Sheet::blank(1.0);
    sheet.items.push(Item::Hatch(Hatch {
        loops: vec![vec![
            (P2::new(0.0, 0.0), 0.0),
            (P2::new(10.0, 0.0), 0.0),
            (P2::new(10.0, 10.0), 0.0),
        ]],
        turn: 0.7,
        gap: f64::NAN,
        cross: false,
        phase: 0.0,
        origin: P2::default(),
    }));
    let out = svg(&sheet);
    assert!(out.contains("fill:#000;fill-rule:evenodd"));
    assert!(!out.contains("NaN"));
}

#[test]
fn nan_shade_gray_and_tint_do_not_emit_nan() {
    let mut sheet = Sheet::blank(1.0);
    sheet.look.set_shade_tints(vec![[f32::NAN, 0.5, 0.5]]);
    let tri = vec![P2::new(0.0, 0.0), P2::new(5.0, 0.0), P2::new(5.0, 5.0)];
    sheet.items.push(Item::Shade {
        points: tri.clone(),
        gray: 0.5,
    });
    sheet.items.push(Item::Shade {
        points: tri,
        gray: f64::NAN,
    });
    let out = svg(&sheet);
    assert!(!out.contains("NaN"));
    assert!(!out.contains("nan"));
}

#[test]
fn zero_or_nan_viewport_uses_positive_viewbox() {
    let mut sheet = Sheet::blank(1.0);
    sheet.width = 0.0;
    sheet.height = f64::NAN;
    let out = svg(&sheet);
    assert!(out.contains("viewBox=\"0 0 1.00 1.00\""));
}

#[test]
fn non_finite_stroke_and_text_are_skipped() {
    let mut sheet = Sheet::blank(1.0);
    sheet.items.push(Item::Stroke(Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(f64::NAN, 0.0), P2::new(5.0, 5.0)),
    }));
    sheet.items.push(Item::Words(Words {
        at: P2::new(f64::INFINITY, 1.0),
        text: "bad".to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Left,
        ink: Ink::Text,
    }));
    let out = svg(&sheet);
    assert!(!out.contains("NaN"));
    assert!(!out.contains("inf"));
    assert!(!out.contains("bad"));
}

#[test]
fn svg_strips_xml_illegal_controls_and_skips_bad_fills_and_hatches() {
    let mut sheet = Sheet::blank(1.0);
    sheet.items.push(Item::Words(Words {
        at: P2::new(5.0, 5.0),
        text: "a\x00b\x08c\x0ed<&>".to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Left,
        ink: Ink::Text,
    }));
    sheet.items.push(Item::Fill(Vec::new()));
    sheet.items.push(Item::Fill(vec![
        P2::new(0.0, 0.0),
        P2::new(f64::NAN, 1.0),
    ]));
    sheet.look.set_shade_tints(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]);
    sheet.items.push(Item::Shade {
        points: vec![P2::new(f64::NAN, 0.0), P2::new(1.0, 0.0), P2::new(0.0, 1.0)],
        gray: 0.5,
    });
    sheet.items.push(Item::Shade {
        points: vec![P2::new(0.0, 0.0), P2::new(2.0, 0.0), P2::new(0.0, 2.0)],
        gray: 0.5,
    });
    sheet.items.push(Item::Hatch(Hatch {
        loops: vec![vec![
            (P2::new(0.0, 0.0), 0.0),
            (P2::new(10.0, 0.0), 0.0),
            (P2::new(10.0, 10.0), 0.0),
        ]],
        turn: 0.5,
        gap: 2.0,
        cross: false,
        phase: 0.0,
        origin: P2::new(f64::NAN, 0.0),
    }));
    sheet.items.push(Item::Hatch(Hatch {
        loops: vec![vec![(P2::new(0.0, 0.0), f64::NAN)]],
        turn: 0.5,
        gap: 2.0,
        cross: false,
        phase: 0.0,
        origin: P2::default(),
    }));
    let out = svg(&sheet);
    assert!(out.contains("abcd&lt;&amp;&gt;"));
    assert!(out.contains("rgb(100%,0%,0%)"));
    assert!(!out.contains("NaN"));
    assert!(!out.contains('\x00'));
    assert!(!out.contains('\x08'));
}

#[test]
fn zero_radius_angle_produces_no_parts_and_finite_words() {
    let angle = Angle {
        center: P2::new(1.0, 2.0),
        from: 0.0,
        sweep: 0.5,
        r: 0.0,
        starts: (0.0, 0.0),
        label: "30".to_owned(),
        long: None,
        spot: None,
        layer: None,
    };
    assert!(angle.parts().is_empty());
    let words = angle.words();
    assert!(words.at.x.is_finite() && words.at.y.is_finite());
    assert!(words.turn.is_finite());

    let placed = Angle {
        spot: Some(Box::new(Spot {
            starts: (P2::default(), P2::new(1.0, 0.0)),
            ends: None,
            text: None,
            turn: None,
            out: None,
            past: 1.0,
            height: 3.5,
            arrow: 2.5,
        })),
        ..angle
    };
    assert!(placed.parts().is_empty());
}

#[test]
fn dxf_coded_strips_newlines_and_control_chars() {
    assert_eq!(coded("A\r\n0\r\nEOF\x07\u{b0}"), "A  0  EOF%%d");
    let mut sheet = Sheet::blank(1.0);
    sheet.items.push(Item::Words(Words {
        at: P2::new(1.0, 1.0),
        text: "LINE1\r\n0\r\nEOF".to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Left,
        ink: Ink::Text,
    }));
    sheet.items.push(Item::Stroke(Stroke {
        ink: Ink::Outline,
        path: Path2::Arc {
            center: P2::default(),
            radius: 5.0,
            from: f64::NAN,
            sweep: 1.0,
        },
    }));
    let bytes = dxf(&sheet).unwrap_or_default();
    assert!(!bytes.is_empty());
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("LINE1  0  EOF"));
    assert!(!text.contains("NaN"));
}

#[test]
fn plot_hatch_non_finite_turn_and_png_nan_height_are_safe() {
    let mut sheet = Sheet::blank(1.0);
    sheet.items.push(Item::Hatch(Hatch {
        loops: vec![vec![
            (P2::new(0.0, 0.0), 0.0),
            (P2::new(10.0, 0.0), 0.0),
            (P2::new(10.0, 10.0), 0.0),
        ]],
        turn: f64::NAN,
        gap: 2.0,
        cross: false,
        phase: 0.0,
        origin: P2::default(),
    }));
    let plot = Plot::of(&sheet);
    assert!(!plot.marks.is_empty());

    let nan_h = Plot {
        width: 100.0,
        height: f64::NAN,
        ..Plot::default()
    };
    let bytes = crate::write::print::png::png_plot_colored(&nan_h, &[]);
    assert!(bytes.is_ok());
}

#[test]
fn svg_text_with_control_chars_is_preserved_without_nan_in_stack_label() {
    let mut sheet = Sheet::blank(1.0);
    sheet.items.push(Item::Words(Words {
        at: P2::new(10.0, 10.0),
        text: "10\u{1f}+0.1\u{1f}-0.0".to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Dim,
    }));
    let out = svg(&sheet);
    assert!(out.contains("10"));
    assert!(!out.contains('\u{1f}'));
    assert!(!out.contains("NaN"));
}
