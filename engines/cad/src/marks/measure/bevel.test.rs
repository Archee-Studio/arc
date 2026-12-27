use std::f64::consts::TAU;

use arc_design::{Node, Piece, Quantity, Value};
use arc_solid::{Box3, Outline, Pose, Shape, V3};

use super::{Seat, Tape};
use crate::marks::measure::{Size, measure};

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

fn flywheel(points: &[(f64, f64)], short_style: Option<&str>) -> Node {
    let mut facts = vec![("outline", outline_value(points))];
    if let Some(style) = short_style {
        facts.push((
            "cad",
            Value::Record(vec![(
                "style".to_owned(),
                Value::Record(vec![("chamfer".to_owned(), Value::Text(style.to_owned()))]),
            )]),
        ));
    }
    let mut node = Node::told("revolve", "flywheel".to_owned(), facts);
    node.pieces.push(Piece {
        shape: Shape::Turn {
            outline: Outline::polygon(points),
            sweep: TAU,
        },
        pose: Pose::default(),
        cut: false,
        trims: Vec::new(),
    });
    node
}

#[test]
fn tapered_cast_flywheel_emits_draft_grouped_chamfers_and_hub_boss() {
    let hub_drop = 20.0 * 5.0_f64.to_radians().tan();
    let rim_drop = 22.0 * 5.0_f64.to_radians().tan();
    let pts = [
        (0.0, 30.0),
        (120.0, 30.0),
        (120.0, 83.0),
        (118.0, 85.0),
        (98.0, 85.0 + hub_drop),
        (98.0, 155.0 - rim_drop),
        (120.0, 155.0),
        (120.0, 180.0),
        (0.0, 180.0),
        (0.0, 155.0),
        (22.0, 155.0 - rim_drop),
        (22.0, 85.0 + hub_drop),
        (2.0, 85.0),
        (0.0, 83.0),
    ];
    let root = flywheel(&pts, None);
    let (sizes, wrong) = measure(&root, None, None, &[], None);
    assert!(wrong.is_empty(), "{wrong:?}");

    let angles: Vec<&str> = sizes
        .iter()
        .filter_map(|size| match size {
            Size::Angle { label, .. } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(angles, ["5\u{b0}"]);

    let notes: Vec<(&str, usize)> = sizes
        .iter()
        .filter_map(|size| match size {
            Size::Note { label, twins, .. } => Some((label.as_str(), twins.len())),
            _ => None,
        })
        .collect();
    assert_eq!(notes, [("2x 2 x 45\u{b0}", 1)]);

    let rounds: Vec<&str> = sizes
        .iter()
        .filter_map(|size| match size {
            Size::Round { label, .. } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(rounds.len(), 4, "{rounds:?}");
    for wanted in ["\u{2300}60", "\u{2300}170", "\u{2300}310", "\u{2300}360"] {
        assert!(rounds.contains(&wanted), "{wanted} missing in {rounds:?}");
    }
}

#[test]
fn four_symmetric_chamfers_group_into_one_callout() {
    let hub_drop = 20.0 * 5.0_f64.to_radians().tan();
    let rim_drop = 22.0 * 5.0_f64.to_radians().tan();
    let pts = [
        (0.0, 32.0),
        (2.0, 30.0),
        (118.0, 30.0),
        (120.0, 32.0),
        (120.0, 83.0),
        (118.0, 85.0),
        (98.0, 85.0 + hub_drop),
        (98.0, 155.0 - rim_drop),
        (120.0, 155.0),
        (120.0, 180.0),
        (0.0, 180.0),
        (0.0, 155.0),
        (22.0, 155.0 - rim_drop),
        (22.0, 85.0 + hub_drop),
        (2.0, 85.0),
        (0.0, 83.0),
    ];
    let (sizes, _) = measure(&flywheel(&pts, None), None, None, &[], None);
    let notes: Vec<(&str, usize)> = sizes
        .iter()
        .filter_map(|size| match size {
            Size::Note { label, twins, .. } => Some((label.as_str(), twins.len())),
            _ => None,
        })
        .collect();
    assert_eq!(notes, [("4x 2 x 45\u{b0}", 3)]);

    let (short_sizes, _) = measure(&flywheel(&pts, Some("C")), None, None, &[], None);
    let short_notes: Vec<(&str, usize)> = short_sizes
        .iter()
        .filter_map(|size| match size {
            Size::Note { label, twins, .. } => Some((label.as_str(), twins.len())),
            _ => None,
        })
        .collect();
    assert_eq!(short_notes, [("4x C2", 3)]);
}

#[test]
fn duplicate_chamfer_midpoint_is_not_double_counted() {
    let node = Node::told("revolve", "hub".to_owned(), Vec::new());
    let seat = Seat {
        node: &node,
        pose: Pose::default(),
        around: Box3 {
            low: V3::default(),
            high: V3::new(120.0, 0.0, 85.0),
        },
        twins: &[],
    };
    let mut tape = Tape::default();
    tape.even(&seat, 2.0, V3::new(1.0, 0.0, 84.0));
    tape.even(&seat, 2.0, V3::new(1.0, 0.0, 84.0));
    tape.even(&seat, 2.0, V3::new(119.0, 0.0, 84.0));
    assert_eq!(tape.notes.len(), 1);
    assert_eq!(tape.notes[0].count, 2);
    assert_eq!(tape.notes[0].twins.len(), 1);
}
