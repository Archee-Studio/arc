use std::f64::consts::TAU;

use arc_design::{Design, Library, Node, Piece, Quantity, Value, design};
use arc_solid::{Body, Box3, Outline, Pose, Shape, V3};

use super::{dedup_spans, has_bound, measure};
use crate::marks::measure::{Base, Role, Size};
use crate::paper::Item;
use crate::sheet::compose;

fn outline_value(points: &[(f64, f64)]) -> Value {
    Value::List(
        points
            .iter()
            .map(|&(x, r)| {
                Value::List(vec![
                    Value::Number(Quantity::length(x)),
                    Value::Number(Quantity::length(r)),
                ])
            })
            .collect(),
    )
}

fn pocket_node(name: &str, points: &[(f64, f64)]) -> Node {
    let mut node = Node::told(
        "revolve",
        name.to_owned(),
        vec![("outline", outline_value(points))],
    );
    node.cut = true;
    node.solid = true;
    node.poses.push(Pose::default());
    node.pieces.push(Piece {
        shape: Shape::Turn {
            outline: Outline::polygon(points),
            sweep: TAU,
        },
        pose: Pose::default(),
        cut: true,
        trims: Vec::new(),
    });
    node
}

fn load_gear(text: &str) -> (Design, Vec<Body>) {
    let gear_src = include_str!("../../../../../std/parts/gear.arcl");
    let library = Library::load("test", &|name| {
        if name == "std/gear" || name == "std/gear.arcl" {
            Some(gear_src.to_owned())
        } else {
            Some(text.to_owned())
        }
    })
    .unwrap_or_else(|errs| panic!("load gear failed: {errs:?}"));
    design(&library, None).unwrap_or_else(|errs| panic!("design gear failed: {errs:?}"))
}

#[test]
fn dedup_spans_prefers_toleranced_coaxial_span() {
    assert!(!has_bound("2x 10"));
    assert!(!has_bound("M12-6g"));
    assert!(has_bound("196 ±0.1"));
    let around = Box3 {
        low: V3::new(0.0, 0.0, 0.0),
        high: V3::new(196.0, 10.0, 10.0),
    };
    let mut sizes = vec![
        Size::Span {
            a: V3::new(0.0, 0.0, 85.0),
            b: V3::new(196.0, 0.0, 85.0),
            around,
            label: "196".to_owned(),
            value: 196.0,
            cut: false,
            base: Base {
                role: Role::Own,
                seen: [1, 0, 0, 0, 0, 0],
                ..Base::default()
            },
        },
        Size::Span {
            a: V3::new(0.0, 0.0, 0.0),
            b: V3::new(196.0, 0.0, 0.0),
            around,
            label: "196 ±0.1".to_owned(),
            value: 196.0,
            cut: true,
            base: Base {
                role: Role::Own,
                seen: [0, 1, 0, 0, 0, 0],
                ..Base::default()
            },
        },
    ];
    dedup_spans(&mut sizes);
    assert_eq!(sizes.len(), 1);
    let Size::Span { label, base, .. } = &sizes[0] else {
        panic!("expected span");
    };
    assert_eq!(label, "196 ±0.1");
    assert_eq!(base.seen, [1, 1, 0, 0, 0, 0]);
}

#[test]
fn symmetric_revolve_pockets_emit_single_draft_angle() {
    let drop = 35.0 * 7.0_f64.to_radians().tan();
    let left = pocket_node(
        "pocket_l",
        &[
            (0.0, 96.0),
            (35.0, 96.0 + drop),
            (35.0, 318.0 - drop),
            (0.0, 318.0),
        ],
    );
    let right = pocket_node(
        "pocket_r",
        &[
            (65.0, 96.0 + drop),
            (100.0, 96.0),
            (100.0, 318.0),
            (65.0, 318.0 - drop),
        ],
    );
    let mut root = Node::told("part", "wheel".to_owned(), Vec::new());
    root.nodes.push(left);
    root.nodes.push(right);

    let (sizes, wrong) = measure(&root, None, None, &[], None);
    assert!(wrong.is_empty(), "{wrong:?}");
    let angles: Vec<&str> = sizes
        .iter()
        .filter_map(|size| match size {
            Size::Angle { label, .. } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(angles, ["7\u{b0}"]);
}

#[test]
fn webbed_std_gear_sheet_has_single_draft_callout_and_even_hole_diameter() {
    let src = "arc 0.1.0\nuse std/gear\n\npart large {\n  cad = { views = [\"front\", \"section\"], language = \"vi\" }\n  wheel = gear { module = 8 mm, teeth = 87, width = 100 mm, bore = 120 mm }\n}\n";
    let (design, bodies) = load_gear(src);
    let (sizes, wrong) = measure(&design.root, None, None, &[], bodies.first());
    assert!(wrong.is_empty(), "{wrong:?}");
    let draft_angles: Vec<&str> = sizes
        .iter()
        .filter_map(|size| match size {
            Size::Angle { label, .. } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        draft_angles,
        ["7\u{b0}"],
        "expected one 7° draft angle on webbed gear"
    );

    let (sheet, _notes) = compose(&design, &bodies, &Vec::new);
    fn collect_labels(items: &[Item], drafts: &mut Vec<String>, holes: &mut Vec<String>) {
        for item in items {
            match item {
                Item::Angle(angle) if angle.label.contains('7') => {
                    drafts.push(angle.label.clone());
                }
                Item::Radius(radius) if radius.label.contains("4x") => {
                    holes.push(radius.label.clone());
                }
                Item::Dim(dim) if dim.label.contains("4x") => {
                    holes.push(dim.label.clone());
                }
                Item::Words(words)
                    if words.text.contains("99,9") || words.text.contains("99.9") =>
                {
                    panic!("unrounded lightening-hole diameter leaked: {}", words.text);
                }
                Item::Sign(sign) => collect_labels(&sign.parts, drafts, holes),
                _ => {}
            }
        }
    }
    let mut sheet_drafts = Vec::new();
    let mut hole_labels = Vec::new();
    collect_labels(&sheet.items, &mut sheet_drafts, &mut hole_labels);
    assert_eq!(
        sheet_drafts.len(),
        1,
        "expected exactly one 7° draft angle label on sheet, got {sheet_drafts:?}"
    );
    assert!(
        hole_labels.iter().any(|text| text.contains("104")),
        "expected rounded even lightening-hole diameter 104 in {hole_labels:?}"
    );
    assert!(
        !hole_labels
            .iter()
            .any(|text| text.contains("99,9") || text.contains("99.9")),
        "unexpected unrounded lightening-hole label: {hole_labels:?}"
    );
}

#[test]
fn parent_bore_fit_inherits_only_for_matching_diameter() {
    let bore_ring = |id: &str, d: f64| {
        let r = d / 2.0;
        let outer = r + 10.0;
        let pts = [(0.0, r), (20.0, r), (20.0, outer), (0.0, outer)];
        let mut node = Node::told(
            "revolve",
            id.to_owned(),
            vec![("outline", outline_value(&pts))],
        );
        node.solid = true;
        node.poses.push(Pose::default());
        node.pieces.push(Piece {
            shape: Shape::Turn {
                outline: Outline::polygon(&pts),
                sweep: TAU,
            },
            pose: Pose::default(),
            cut: false,
            trims: Vec::new(),
        });
        node
    };
    let mut parent = Node::told(
        "part",
        "hub".to_owned(),
        vec![(
            "bore",
            Value::Number(Quantity {
                fit: Some("H7".to_owned()),
                ..Quantity::length(50.0)
            }),
        )],
    );
    parent.nodes.push(bore_ring("same", 50.0));
    parent.nodes.push(bore_ring("other", 20.0));

    let (sizes, wrong) = measure(&parent, None, None, &[], None);
    assert!(wrong.is_empty(), "{wrong:?}");
    let same_label = sizes
        .iter()
        .find_map(|s| match s {
            Size::Round {
                value, label, hole, ..
            } if *hole && (*value - 50.0).abs() < 1e-3 => Some(label.as_str()),
            _ => None,
        })
        .expect("matching 50 mm bore dimension");
    assert!(
        same_label.contains("H7"),
        "expected matching 50 mm bore to inherit H7, got {same_label}"
    );
    let other_label = sizes
        .iter()
        .find_map(|s| match s {
            Size::Round {
                value, label, hole, ..
            } if *hole && (*value - 20.0).abs() < 1e-3 => Some(label.as_str()),
            _ => None,
        })
        .expect("mismatched 20 mm bore dimension");
    assert!(
        !other_label.contains("H7"),
        "mismatched 20 mm bore must not inherit parent H7, got {other_label}"
    );
}

#[test]
fn outer_seat_fit_inherits_only_for_matching_diameter_and_marks_own() {
    let seat = |id: &str, d: f64| {
        let mut node = Node::told(
            "cylinder",
            id.to_owned(),
            vec![
                ("d", Value::Number(Quantity::length(d))),
                ("length", Value::Number(Quantity::length(30.0))),
            ],
        );
        node.solid = true;
        node.poses.push(Pose::default());
        node.pieces.push(Piece {
            shape: Shape::Turn {
                outline: Outline::polygon(&[
                    (0.0, 0.0),
                    (30.0, 0.0),
                    (30.0, d / 2.0),
                    (0.0, d / 2.0),
                ]),
                sweep: TAU,
            },
            pose: Pose::default(),
            cut: false,
            trims: Vec::new(),
        });
        node
    };
    let mut parent = Node::told(
        "part",
        "journal".to_owned(),
        vec![
            ("d", Value::Number(Quantity::length(55.0))),
            ("pin_fit", Value::Text("k6".to_owned())),
        ],
    );
    parent.nodes.push(seat("bearing_seat", 55.0));
    parent.nodes.push(seat("shoulder", 40.0));

    let (sizes, wrong) = measure(&parent, None, None, &[], None);
    assert!(wrong.is_empty(), "{wrong:?}");
    let (seat_label, seat_own) = sizes
        .iter()
        .find_map(|s| match s {
            Size::Round {
                value, label, own, ..
            } if (*value - 55.0).abs() < 1e-3 => Some((label.as_str(), *own)),
            _ => None,
        })
        .expect("matching 55 mm seat dimension");
    assert!(
        seat_label.contains("k6"),
        "expected matching 55 mm seat to inherit k6, got {seat_label}"
    );
    assert!(seat_own, "fitted seat diameter must be marked own=true");
    let shoulder_label = sizes
        .iter()
        .find_map(|s| match s {
            Size::Round { value, label, .. } if (*value - 40.0).abs() < 1e-3 => {
                Some(label.as_str())
            }
            _ => None,
        })
        .expect("mismatched 40 mm shoulder dimension");
    assert!(
        !shoulder_label.contains("k6"),
        "mismatched 40 mm shoulder must not inherit parent k6, got {shoulder_label}"
    );
}
