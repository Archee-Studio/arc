use super::{Trace, side_index, trace, traces};
use crate::kind::{edge, face};
use crate::model::Node;
use crate::value::{Quantity, Value};

fn length(value: f64) -> Value {
    Value::Number(Quantity::length(value))
}

fn spot(x: f64, y: f64) -> Value {
    Value::List(vec![length(x), length(y)])
}

fn item(fields: &[(&str, Value)]) -> Value {
    let fields = fields.iter().cloned();
    Value::Record(
        fields
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
    )
}

#[test]
fn a_named_piece_and_the_curve_after_it_are_found() {
    let items = [
        item(&[
            ("at", spot(0.0, 0.0)),
            ("r", length(20.0)),
            ("name", Value::Text("ear".to_owned())),
        ]),
        item(&[
            ("at", spot(100.0, 0.0)),
            ("r", length(20.0)),
            ("fillet", length(60.0)),
        ]),
    ];
    assert_eq!(traces(&items), ["ear", "disc2"]);
    let disc = |x: f64| Trace::Disc {
        at: (x, 0.0),
        r: 20.0,
    };
    assert_eq!(trace(&items, "ear"), Some(disc(0.0)));
    assert_eq!(trace(&items, "disc2"), Some(disc(100.0)));
    assert_eq!(trace(&items, "eat"), None);
    let Some(Trace::Line(a, b)) = trace(&items, "ear.side") else {
        panic!("no side");
    };
    assert!(a.0.hypot(a.1 + 20.0) < 1e-9 && (b.0 - 100.0).hypot(b.1 + 20.0) < 1e-9);
    let Some(Trace::Disc { at, r }) = trace(&items, "disc2.fillet") else {
        panic!("no fillet");
    };
    assert!((r - 60.0).abs() < 1e-9 && (at.0 - 50.0).abs() < 1e-9);
    assert!((at.1 - 3900.0_f64.sqrt()).abs() < 1e-9);
}

#[test]
fn a_rounded_corner_has_its_centre_inside() {
    let corner = Value::List(vec![length(40.0), length(0.0), length(5.0)]);
    let items = [spot(0.0, 0.0), corner, spot(40.0, 30.0), spot(0.0, 30.0)];
    let Some(Trace::Disc { at, r }) = trace(&items, "corner2.round") else {
        panic!("no round");
    };
    assert!((r - 5.0).abs() < 1e-9 && (at.0 - 35.0).hypot(at.1 - 5.0) < 1e-9);
    let side = Trace::Line((40.0, 0.0), (40.0, 30.0));
    assert_eq!(trace(&items, "side2"), Some(side));
}

#[test]
fn named_outline_sides_resolve_for_edges_and_faces() {
    let items = [
        spot(0.0, 0.0),
        item(&[
            ("at", spot(40.0, 0.0)),
            ("name", Value::Text("flank".to_owned())),
        ]),
        item(&[
            ("at", spot(40.0, 30.0)),
            ("name", Value::Text("roof".to_owned())),
        ]),
        spot(0.0, 30.0),
    ];
    assert_eq!(side_index(&items, "flank"), Some(1));
    assert_eq!(side_index(&items, "roof.side"), Some(2));
    assert_eq!(side_index(&items, "flank.fillet"), None);
    assert_eq!(edge(&items, "flank"), Some(((40.0, 0.0), (40.0, 30.0))));
    assert_eq!(edge(&items, "side2"), edge(&items, "flank"));
    let node = Node::told(
        "extrude",
        "body".to_owned(),
        vec![
            ("length", length(20.0)),
            ("outline", Value::List(items.to_vec())),
        ],
    );
    assert_eq!(face(&node, "flank"), face(&node, "side2"));
    assert!(face(&node, "missing").is_none());
    let shifted = [
        spot(0.0, 0.0),
        spot(20.0, -5.0),
        item(&[
            ("at", spot(40.0, 0.0)),
            ("name", Value::Text("flank".to_owned())),
        ]),
        item(&[
            ("at", spot(40.0, 30.0)),
            ("name", Value::Text("roof".to_owned())),
        ]),
        spot(0.0, 30.0),
    ];
    let moved = Node::told(
        "extrude",
        "body".to_owned(),
        vec![
            ("length", length(20.0)),
            ("outline", Value::List(shifted.to_vec())),
        ],
    );
    assert_eq!(face(&moved, "flank"), face(&node, "flank"));
    assert_ne!(face(&moved, "side2"), face(&node, "side2"));
    let dup = [
        item(&[
            ("at", spot(0.0, 0.0)),
            ("name", Value::Text("flank".to_owned())),
        ]),
        item(&[
            ("at", spot(40.0, 0.0)),
            ("name", Value::Text("flank".to_owned())),
        ]),
        spot(40.0, 30.0),
    ];
    assert_eq!(side_index(&dup, "flank#2"), Some(1));
    assert_eq!(edge(&dup, "flank#2"), Some(((40.0, 0.0), (40.0, 30.0))));
    assert_eq!(trace(&items, "flank"), Some(Trace::Spot((40.0, 0.0))));
}
