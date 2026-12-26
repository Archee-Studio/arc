use std::f64::consts::TAU;

use arc_design::{Node, Piece, Quantity, Shift, Value};
use arc_solid::{Outline, Pose, Shape, V3};

use super::{collect, covers};
use crate::marks::measure::{Size, measure};

fn point(x: f64, y: f64) -> Value {
    Value::List(vec![
        Value::Number(Quantity::length(x)),
        Value::Number(Quantity::length(y)),
    ])
}

fn wheel_with_at(at: f64, tol: Option<f64>) -> Node {
    let pts = [
        (0.0, 40.0),
        (196.0, 40.0),
        (196.0, 70.0),
        (176.0, 70.0),
        (176.0, 180.0),
        (196.0, 180.0),
        (196.0, 220.0),
        (96.0, 220.0),
        (96.0, 180.0),
        (116.0, 180.0),
        (116.0, 70.0),
        (96.0, 70.0),
        (0.0, 70.0),
    ];
    let mut blank = Node::told(
        "revolve",
        "asm.blank".to_owned(),
        vec![(
            "outline",
            Value::List(pts.iter().map(|(x, y)| point(*x, *y)).collect()),
        )],
    );
    blank.solid = true;
    blank.poses = vec![Pose::default()];
    blank.pieces = vec![Piece {
        shape: Shape::Turn {
            outline: Outline::polygon(&pts),
            sweep: TAU,
        },
        pose: Pose::default(),
        cut: false,
        trims: Vec::new(),
    }];

    let mut facts = vec![
        ("d", Value::Number(Quantity::length(20.0))),
        ("length", Value::Number(Quantity::length(10.0))),
    ];
    if let Some(t) = tol {
        facts.push((
            "cad",
            Value::Record(vec![(
                "tolerances".to_owned(),
                Value::Record(vec![("at".to_owned(), Value::Number(Quantity::length(t)))]),
            )]),
        ));
    }
    let mut marker = Node::told("cylinder", "asm.marker".to_owned(), facts);
    marker.solid = true;
    marker.poses = vec![Pose::new(V3::new(at, 0.0, 0.0), V3::X, V3::Y)];
    marker.pieces = vec![Piece {
        shape: Shape::Turn {
            outline: Outline::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]),
            sweep: TAU,
        },
        pose: Pose::default(),
        cut: false,
        trims: Vec::new(),
    }];
    marker.shifts = vec![Shift {
        name: "at",
        from: V3::new(0.0, 0.0, 0.0),
        to: V3::new(at, 0.0, 0.0),
        size: Quantity::length(at),
        stated: false,
        middle: false,
    }];

    let mut root = Node::told("asm", "asm".to_owned(), vec![]);
    root.poses = vec![Pose::default()];
    root.nodes = vec![blank, marker];
    root
}

#[test]
fn at_dim_suppressed_only_when_covered_by_paired_recess() {
    let redundant = wheel_with_at(116.0, None);
    let chains = collect(&redundant, &None);
    assert_eq!(chains.len(), 1);
    assert!(covers(
        &chains,
        V3::new(0.0, 0.0, 0.0),
        V3::new(116.0, 0.0, 0.0)
    ));
    assert!(!covers(
        &chains,
        V3::new(0.0, 0.0, 0.0),
        V3::new(50.0, 0.0, 0.0)
    ));
    assert!(!covers(
        &chains,
        V3::new(0.0, 500.0, 0.0),
        V3::new(116.0, 500.0, 0.0)
    ));

    let (sizes, wrong) = measure(&redundant, None, None, &[], None);
    assert!(wrong.is_empty(), "{wrong:?}");
    let labels: Vec<&str> = sizes
        .iter()
        .filter_map(|s| match s {
            Size::Span { label, .. } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    assert!(labels.contains(&"196"), "{labels:?}");
    assert!(labels.contains(&"100"), "{labels:?}");
    assert!(labels.contains(&"20"), "{labels:?}");
    assert!(!labels.contains(&"116"), "{labels:?}");

    let distinct = wheel_with_at(50.0, None);
    let (sizes, _) = measure(&distinct, None, None, &[], None);
    assert!(
        sizes
            .iter()
            .any(|s| matches!(s, Size::Span { label, .. } if label == "50"))
    );

    let toleranced = wheel_with_at(116.0, Some(0.1));
    let (sizes, _) = measure(&toleranced, None, None, &[], None);
    assert!(sizes.iter().any(
        |s| matches!(s, Size::Span { label, .. } if label.contains("116") && label.contains('±'))
    ));
}
