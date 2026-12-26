use std::f64::consts::TAU;

use arc_design::{Node, Piece, Quantity, Value};
use arc_solid::{Outline, Pose, Shape};

use super::diameter_label;
use crate::camera::Camera;
use crate::marks::ask::asked;
use crate::marks::feature::Seen;
use crate::marks::form::Form;
use crate::marks::place::Frame;
use crate::paper::STACK;

fn bore_node(facts: Vec<(&str, Value)>) -> Node {
    let mut node = Node::told("cylinder", "bore_cut".to_owned(), facts);
    node.solid = true;
    node.cut = true;
    node.poses = vec![Pose::default()];
    node.pieces = vec![Piece {
        shape: Shape::Turn {
            outline: Outline::polygon(&[
                (0.0, 0.0),
                (0.0, 62.0),
                (2.0, 60.0),
                (98.0, 60.0),
                (100.0, 62.0),
                (100.0, 0.0),
            ]),
            sweep: TAU,
        },
        pose: Pose::default(),
        cut: true,
        trims: Vec::new(),
    }];
    node
}

fn root_with(child: Node, root_facts: Vec<(&str, Value)>) -> Node {
    let mut root = Node::told("part", "gear".to_owned(), root_facts);
    root.poses = vec![Pose::default()];
    root.nodes = vec![child];
    root
}

#[test]
fn diameter_label_inherits_numeric_and_fit_tolerances() {
    let num_cad = Value::Record(vec![(
        "tolerances".to_owned(),
        Value::Record(vec![(
            "d".to_owned(),
            Value::List(vec![
                Value::Number(Quantity::length(0.03)),
                Value::Number(Quantity::length(0.0)),
            ]),
        )]),
    )]);
    let root = root_with(bore_node(vec![("cad", num_cad)]), Vec::new());
    assert_eq!(
        diameter_label(&root, "", "bore_cut", 120.0, 1).as_deref(),
        Some(format!("\u{2300}120 {STACK}+0.03{STACK}0{STACK}").as_str())
    );
    assert_eq!(
        diameter_label(&root, "", "bore_cut", 120.0, 4).as_deref(),
        Some(format!("4x \u{2300}120 {STACK}+0.03{STACK}0{STACK}").as_str())
    );

    let fit_cad = Value::Record(vec![(
        "tolerances".to_owned(),
        Value::Record(vec![("d".to_owned(), Value::Text("H7".to_owned()))]),
    )]);
    let root_fit = root_with(bore_node(vec![("cad", fit_cad)]), Vec::new());
    assert_eq!(
        diameter_label(&root_fit, "", "bore_cut", 120.0, 1).as_deref(),
        Some(format!("\u{2300}120 H7 {STACK}+0.035{STACK} 0{STACK}").as_str())
    );

    let d_fit = Quantity {
        fit: Some("H7".to_owned()),
        ..Quantity::length(120.0)
    };
    let root_no_limits = root_with(
        bore_node(vec![("d", Value::Number(d_fit.clone()))]),
        Vec::new(),
    );
    assert_eq!(
        diameter_label(&root_no_limits, "", "bore_cut", 120.0, 1),
        None
    );

    let root_limits = root_with(
        bore_node(vec![("d", Value::Number(d_fit))]),
        vec![(
            "cad",
            Value::Record(vec![("limits".to_owned(), Value::Flag(true))]),
        )],
    );
    assert_eq!(
        diameter_label(&root_limits, "", "bore_cut", 120.0, 1).as_deref(),
        Some(format!("\u{2300}120 H7 {STACK}+0.035{STACK} 0{STACK}").as_str())
    );
}

#[test]
fn explicit_ring_diameter_inherits_feature_tolerance_label() {
    let tol_cad = Value::Record(vec![(
        "tolerances".to_owned(),
        Value::Record(vec![(
            "d".to_owned(),
            Value::List(vec![
                Value::Number(Quantity::length(0.03)),
                Value::Number(Quantity::length(0.0)),
            ]),
        )]),
    )]);
    let ask = Value::Record(vec![
        ("diameter".to_owned(), Value::Text("bore_cut".to_owned())),
        ("view".to_owned(), Value::Text("partial right".to_owned())),
        ("side".to_owned(), Value::Text("left".to_owned())),
        ("form".to_owned(), Value::Text("across".to_owned())),
    ]);
    let root = root_with(
        bore_node(vec![("cad", tol_cad)]),
        vec![(
            "cad",
            Value::Record(vec![("dims".to_owned(), Value::List(vec![ask]))]),
        )],
    );
    let form = Form {
        rounds: vec![crate::marks::form::Round {
            at: crate::flat::P2::default(),
            r: 60.0,
            arcs: vec![(0.0, TAU)],
            hollow: true,
            bend: false,
        }],
        ..Form::default()
    };
    let seen = Seen {
        root: &root,
        frame: Frame {
            camera: Camera::named("left").unwrap(),
            scale: 1.0,
            turn: 0.0,
        },
        form: &form,
        home: "",
    };
    let mut wrong = Vec::new();
    let out = asked(&seen, ("partial right", false), 2, &mut wrong);
    assert!(wrong.is_empty(), "unexpected errors: {wrong:?}");
    assert_eq!(out.picks.len(), 1);
    assert_eq!(
        out.picks[0].label.as_deref(),
        Some(format!("\u{2300}120 {STACK}+0.03{STACK}0{STACK}").as_str())
    );
}
