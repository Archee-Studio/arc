use super::{Axis, Clash, ESCAPE_MARGIN_MM, Escape, Page, Plate, Rule, SLACK, clashes, open};
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::paper::{Anchor, Item, Sheet, Words};
use arc_solid::{Body, Box3, Leaf, Outline, Pose, Shape, V3, Vertex};

fn box3(min: (f64, f64, f64), max: (f64, f64, f64)) -> Box3 {
    Box3 {
        low: V3::new(min.0, min.1, min.2),
        high: V3::new(max.0, max.1, max.2),
    }
}

fn solid_box(path: &str, min: (f64, f64, f64), max: (f64, f64, f64)) -> Body {
    let outline = Outline {
        vertices: vec![
            Vertex {
                x: min.1,
                y: min.2,
                bulge: 0.0,
            },
            Vertex {
                x: max.1,
                y: min.2,
                bulge: 0.0,
            },
            Vertex {
                x: max.1,
                y: max.2,
                bulge: 0.0,
            },
            Vertex {
                x: min.1,
                y: max.2,
                bulge: 0.0,
            },
        ],
    };
    let shape = Shape::Extrude {
        outline,
        length: max.0 - min.0,
    };
    let pose = Pose {
        at: V3::new(min.0, 0.0, 0.0),
        ..Pose::default()
    };
    Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(path, shape, pose)],
    }
}

fn words(x: f64, y: f64) -> Words {
    Words {
        at: P2::new(x, y),
        text: "100".to_owned(),
        height: 3.5,
        turn: 0.0,
        anchor: Anchor::Middle,
        ink: Ink::Dim,
    }
}

#[test]
fn a_line_beside_a_text_is_fine_and_one_through_it_is_not() {
    let plate = Plate::new(&words(0.0, 0.0));
    let rule = |y: f64| Rule {
        a: P2::new(-20.0, y),
        b: P2::new(20.0, y),
        ink: Ink::Dim,
    };
    assert!(plate.span(&rule(-1.0), 0.25).is_none());
    assert!(plate.span(&rule(1.5), 0.25).is_some());
    assert!(plate.meets(&Plate::new(&words(7.0, 1.0))));
    assert!(!plate.meets(&Plate::new(&words(9.0, 1.0))));
    let mut page = Page::default();
    page.rules.push(rule(1.5));
    assert!((page.cost(&plate) - 8.0).abs() < 1e-9);
}

#[test]
fn a_centre_line_opens_around_a_text() {
    let line = Path2::Line(P2::new(-20.0, 1.5), P2::new(20.0, 1.5));
    let mut items = vec![
        Item::Stroke(Stroke {
            ink: Ink::Center,
            path: line,
        }),
        Item::Words(words(0.0, 0.0)),
    ];
    open(&mut items);
    assert_eq!(items.len(), 3);
}

#[test]
fn short_crosshair_and_stub_centre_lines_stay_intact() {
    let mut short = vec![
        Item::Stroke(Stroke {
            ink: Ink::Center,
            path: Path2::Line(P2::new(-7.0, 1.5), P2::new(7.0, 1.5)),
        }),
        Item::Words(words(0.0, 0.0)),
    ];
    open(&mut short);
    assert_eq!(short.len(), 2);

    let mut stub = vec![
        Item::Stroke(Stroke {
            ink: Ink::Center,
            path: Path2::Line(P2::new(-15.0, 1.5), P2::new(15.0, 1.5)),
        }),
        Item::Words(words(-9.0, 0.0)),
    ];
    open(&mut stub);
    assert_eq!(stub.len(), 2);
    let Item::Stroke(kept) = &stub[0] else {
        panic!("expected stroke");
    };
    assert!((kept.path.length() - 30.0).abs() < 1e-9);

    let mut pair = vec![
        Item::Stroke(Stroke {
            ink: Ink::Center,
            path: Path2::Line(P2::new(0.0, 0.0), P2::new(140.0, 0.0)),
        }),
        Item::Words(Words {
            at: P2::new(100.0, 0.0),
            text: "40".to_owned(),
            height: 3.5,
            turn: std::f64::consts::FRAC_PI_2,
            anchor: Anchor::Middle,
            ink: Ink::Dim,
        }),
        Item::Words(Words {
            at: P2::new(108.0, 0.0),
            text: "80".to_owned(),
            height: 3.5,
            turn: std::f64::consts::FRAC_PI_2,
            anchor: Anchor::Middle,
            ink: Ink::Dim,
        }),
    ];
    open(&mut pair);
    let strokes: Vec<f64> = pair
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(s) => Some(s.path.length()),
            _ => None,
        })
        .collect();
    assert_eq!(strokes.len(), 2, "{strokes:?}");
    assert!(strokes.iter().all(|len| *len >= 4.0));
}

#[test]
fn indexed_clashes_match_brute_force_with_borders() {
    let seg = |a: (f64, f64), b: (f64, f64), ink| {
        Item::Stroke(Stroke {
            ink,
            path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
        })
    };
    let mut sheet = Sheet::blank(1.0);
    sheet.frame = vec![
        seg((0.0, 0.0), (1189.0, 0.0), Ink::Frame),
        seg((1189.0, 0.0), (1189.0, 841.0), Ink::Frame),
        seg((1189.0, 841.0), (0.0, 841.0), Ink::Frame),
        seg((0.0, 841.0), (0.0, 0.0), Ink::Frame),
    ];
    for i in 0..100_u32 {
        let (x, y) = (
            40.0 + f64::from(i % 10) * 100.0,
            20.0 + f64::from(i / 10) * 80.0,
        );
        sheet.items.push(match i {
            0 => Item::Words(words(200.0, -1.5)),
            1 => Item::Words(words(202.0, -1.0)),
            _ if i % 4 == 0 => seg((x - 10.0, y + 1.5), (x + 10.0, y + 1.5), Ink::Dim),
            _ => Item::Words(words(x, y)),
        });
    }
    sheet.items.push(seg((190.0, 0.5), (210.0, 0.5), Ink::Dim));
    let mut page = Page::default();
    sheet
        .frame
        .iter()
        .chain(&sheet.items)
        .for_each(|i| page.add(i));
    page.plates
        .retain(|p| p.text.chars().any(char::is_alphanumeric));
    let brute: usize = page
        .plates
        .iter()
        .enumerate()
        .map(|(i, p)| {
            page.plates
                .iter()
                .skip(i + 1)
                .filter(|o| p.meets(o))
                .count()
                + usize::from(page.rules.iter().any(|r| p.span(r, SLACK).is_some()))
        })
        .sum();
    assert!(brute >= 3);
    assert_eq!(clashes(&sheet).len(), brute);
}

#[test]
fn escape_picks_minimum_axis_and_clears_all_six_directions() {
    let base = box3((0.0, 0.0, 0.0), (10.0, 10.0, 10.0));
    let cases = [
        (box3((7.0, 0.0, 0.0), (17.0, 10.0, 10.0)), Axis::PosX, 3.0),
        (box3((-7.0, 0.0, 0.0), (3.0, 10.0, 10.0)), Axis::NegX, 3.0),
        (box3((0.0, 8.0, 0.0), (10.0, 18.0, 10.0)), Axis::PosY, 2.0),
        (box3((0.0, -8.0, 0.0), (10.0, 2.0, 10.0)), Axis::NegY, 2.0),
        (box3((0.0, 0.0, 6.0), (10.0, 10.0, 16.0)), Axis::PosZ, 4.0),
        (box3((0.0, 0.0, -6.0), (10.0, 10.0, 4.0)), Axis::NegZ, 4.0),
    ];
    for (part_a, expected_axis, expected_depth) in cases {
        let esc = Escape::from_boxes(&part_a, &base).expect("expected overlap");
        assert_eq!(esc.axis, expected_axis);
        assert!((esc.depth_mm - expected_depth).abs() < 1e-9);
        assert!((esc.delta_mm - (expected_depth + ESCAPE_MARGIN_MM)).abs() < 1e-9);
        assert_eq!(esc.axis.to_string(), expected_axis.label());
        assert!(
            (esc.axis.sign() * expected_axis.unit().dot(V3::new(1.0, 1.0, 1.0)) - 1.0).abs() < 1e-9
        );

        let exact = esc.translate_exact(&part_a);
        assert!(Escape::from_boxes(&exact, &base).is_none());

        let cleared = esc.translate(&part_a);
        assert!(Escape::from_boxes(&cleared, &base).is_none());
        assert!(
            cleared
                .overlap(&base, ESCAPE_MARGIN_MM * 0.5 - 1e-6)
                .is_none()
        );
        assert!(
            cleared
                .overlap(&base, ESCAPE_MARGIN_MM * 0.5 + 1e-6)
                .is_some()
        );
    }
}

#[test]
fn escape_handles_nested_touching_disjoint_and_invalid_boxes() {
    let outer = box3((0.0, 0.0, 0.0), (10.0, 10.0, 10.0));
    let inner = box3((2.0, 3.0, 1.0), (5.0, 8.0, 9.0));
    let esc = Escape::from_boxes(&outer, &inner).expect("nested overlap");
    assert_eq!(esc.axis, Axis::PosX);
    assert!((esc.depth_mm - 5.0).abs() < 1e-9);
    assert!(Escape::from_boxes(&esc.translate_exact(&outer), &inner).is_none());

    let touching = box3((10.0, 0.0, 0.0), (20.0, 10.0, 10.0));
    assert!(Escape::from_boxes(&outer, &touching).is_none());
    let disjoint = box3((12.0, 0.0, 0.0), (20.0, 10.0, 10.0));
    assert!(Escape::from_boxes(&outer, &disjoint).is_none());

    let bad = box3((f64::NAN, 0.0, 0.0), (1.0, 1.0, 1.0));
    assert!(Escape::from_boxes(&bad, &outer).is_none());
    let inverted = box3((5.0, 0.0, 0.0), (1.0, 1.0, 1.0));
    assert!(Escape::from_boxes(&inverted, &outer).is_none());
    assert!(Escape::from_boxes_with_margin(&outer, &inner, -0.1).is_none());
}

#[test]
fn clash_hint_and_bodies_escape_clear_overlap() {
    let part_a = box3((0.0, 0.0, 7.0), (10.0, 10.0, 17.0));
    let part_b = box3((0.0, 0.0, 0.0), (10.0, 10.0, 10.0));
    let clash = Clash::between_boxes("part_a", &part_a, "part_b", &part_b).expect("clash");
    assert_eq!(
        clash.fix_hint(),
        "move part_a by +3.5 mm along +Z (depth 3.0 mm)"
    );
    assert!((clash.at[0] - 5.0).abs() < 1e-9);
    assert!((clash.at[1] - 5.0).abs() < 1e-9);
    assert!((clash.at[2] - 8.5).abs() < 1e-9);

    let no_esc = Clash {
        a: "a".to_owned(),
        b: "b".to_owned(),
        at: [0.0; 3],
        escape: None,
    };
    assert_eq!(no_esc.fix_hint(), "move or resize one");

    let body_a = solid_box("part_a", (0.0, 0.0, 7.0), (10.0, 10.0, 17.0));
    let body_b = solid_box("part_b", (0.0, 0.0, 0.0), (10.0, 10.0, 10.0));
    let body_clash = Clash::from_bodies(&body_a, &body_b).expect("solid clash");
    assert_eq!(body_clash.a, "part_a");
    assert_eq!(body_clash.b, "part_b");
    let esc = body_clash.escape.expect("escape");
    assert_eq!(esc.axis, Axis::PosZ);
    assert!((esc.depth_mm - 3.0).abs() < 1e-9);
    assert_eq!(Escape::from_bodies(&body_a, &body_b), Some(esc));

    let shifted_a = solid_box(
        "part_a",
        (0.0, 0.0, 7.0 + esc.delta_mm),
        (10.0, 10.0, 17.0 + esc.delta_mm),
    );
    assert!(Clash::from_bodies(&shifted_a, &body_b).is_none());
}
