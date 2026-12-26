use std::f64::consts::FRAC_PI_4;

use super::{HALO, Knockout, knockout, text_box};
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::paper::{Anchor, Item, Sign, TABLE, TITLE, Tag, Words};

fn label(text: &str, at: P2, turn: f64) -> Words {
    Words {
        at,
        text: text.to_owned(),
        height: 3.5,
        turn,
        anchor: Anchor::Middle,
        ink: Ink::Dim,
    }
}

fn line_stroke(a: P2, b: P2, ink: Ink) -> Item {
    Item::Stroke(Stroke {
        ink,
        path: Path2::Line(a, b),
    })
}

fn strokes_of(items: &[Item], ink: Ink) -> Vec<(P2, P2)> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(Stroke {
                ink: own,
                path: Path2::Line(a, b),
            }) if *own == ink => Some((*a, *b)),
            _ => None,
        })
        .collect()
}

#[test]
fn hatch_and_center_break_with_halo_while_outline_stays_intact() {
    let words = label("4x R8", P2::new(50.0, 50.0), 0.0);
    let boxed = text_box(&words);
    let hatch_a = P2::new(30.0, 30.0);
    let hatch_b = P2::new(72.0, 72.0);
    let center_a = P2::new(20.0, 51.5);
    let center_b = P2::new(80.0, 51.5);
    let outline_a = P2::new(20.0, 51.5);
    let outline_b = P2::new(80.0, 51.5);
    let mut items = vec![
        line_stroke(hatch_a, hatch_b, Ink::Hatch),
        line_stroke(center_a, center_b, Ink::Center),
        line_stroke(outline_a, outline_b, Ink::Outline),
        line_stroke(outline_a, outline_b, Ink::Thin),
        line_stroke(outline_a, outline_b, Ink::Dim),
        line_stroke(outline_a, outline_b, Ink::Hidden),
        Item::Words(words),
    ];
    knockout(&mut items);
    let hatches = strokes_of(&items, Ink::Hatch);
    let centers = strokes_of(&items, Ink::Center);
    assert_eq!(hatches.len(), 2, "{hatches:?}");
    assert_eq!(centers.len(), 2, "{centers:?}");
    for segs in [&hatches, &centers] {
        for &(p, q) in segs {
            assert!(
                boxed.span(p, q, 0.6).is_none(),
                "halo breached by ({p:?}, {q:?})"
            );
        }
    }
    assert!(hatches[0].1.to(hatches[1].0) > 2.0 * HALO);
    for untouched in [Ink::Outline, Ink::Thin, Ink::Dim, Ink::Hidden] {
        assert_eq!(strokes_of(&items, untouched), vec![(outline_a, outline_b)]);
    }
}

#[test]
fn overlapping_boxes_merge_and_drop_short_fragments() {
    let mut items = vec![
        line_stroke(P2::new(0.0, 50.0), P2::new(100.0, 50.0), Ink::Hatch),
        Item::Words(label("60", P2::new(40.0, 48.5), 0.0)),
        Item::Words(label("60", P2::new(46.0, 48.5), 0.0)),
    ];
    knockout(&mut items);
    assert_eq!(strokes_of(&items, Ink::Hatch).len(), 2);

    let tiny_items = vec![
        line_stroke(P2::new(49.0, 50.0), P2::new(51.0, 50.0), Ink::Hatch),
        Item::Words(label("60", P2::new(50.0, 48.5), 0.0)),
    ];
    let field = Knockout::from_items(&tiny_items);
    let clipped = field.clip_line(P2::new(49.0, 50.0), P2::new(51.0, 50.0));
    assert_eq!(clipped, Some(Vec::new()));
}

#[test]
fn rotated_text_and_frame_signs_behave_accurately() {
    let words = label("40 k6", P2::new(50.0, 50.0), FRAC_PI_4);
    let boxed = text_box(&words);
    let mut items = vec![
        line_stroke(P2::new(30.0, 30.0), P2::new(70.0, 70.0), Ink::Hatch),
        Item::Words(words),
    ];
    knockout(&mut items);
    let hatches = strokes_of(&items, Ink::Hatch);
    assert_eq!(hatches.len(), 2, "{hatches:?}");
    for &(p, q) in &hatches {
        assert!(boxed.span(p, q, 0.6).is_none());
    }

    let make_sign = |name: &'static str| {
        Item::Sign(Box::new(Sign {
            name,
            at: P2::new(50.0, 50.0),
            turn: 0.0,
            parts: Vec::new(),
            tags: vec![Tag {
                name: "CELL",
                words: label("TITLE", P2::new(0.0, 0.0), 0.0),
            }],
            leads: Vec::new(),
            code: None,
            grid: None,
            layer: None,
        }))
    };
    for name in [TITLE, TABLE] {
        let mut framed = vec![
            line_stroke(P2::new(20.0, 51.0), P2::new(80.0, 51.0), Ink::Hatch),
            make_sign(name),
        ];
        knockout(&mut framed);
        assert_eq!(strokes_of(&framed, Ink::Hatch).len(), 1);
    }
}

#[test]
fn hatch_polygon_carves_interior_text_hole_without_corrupting_outside_text() {
    use crate::paper::Hatch;

    let outer = vec![
        (P2::new(0.0, 0.0), 0.0),
        (P2::new(100.0, 0.0), 0.0),
        (P2::new(100.0, 60.0), 0.0),
        (P2::new(0.0, 60.0), 0.0),
    ];
    let mut items = vec![
        Item::Hatch(Hatch {
            loops: vec![outer],
            turn: FRAC_PI_4,
            gap: 2.5,
            cross: false,
            phase: 0.0,
            origin: P2::default(),
        }),
        Item::Words(label("50", P2::new(50.0, 30.0), 0.0)),
        Item::Words(label("OUT", P2::new(140.0, 30.0), 0.0)),
        Item::Words(label("EDGE", P2::new(99.0, 30.0), 0.0)),
    ];
    knockout(&mut items);
    let hatch = items
        .iter()
        .find_map(|item| match item {
            Item::Hatch(h) => Some(h),
            _ => None,
        })
        .expect("hatch preserved");
    assert_eq!(
        hatch.loops.len(),
        2,
        "only strictly interior text box should carve a hole loop: {:?}",
        hatch.loops
    );
    assert_eq!(hatch.loops[1].len(), 4);
}
