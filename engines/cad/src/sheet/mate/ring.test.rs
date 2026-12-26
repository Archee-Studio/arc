use std::f64::consts::TAU;

use arc_design::{Node, Value};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3, Vertex};

use super::super::fits;
use crate::marks::{Size, Written};

fn ring_node(path: &str, kind: &str) -> Node {
    let mut made = Node::told(
        "revolve",
        path.to_owned(),
        vec![(
            "cad",
            Value::Record(vec![("ring".to_owned(), Value::Text(kind.to_owned()))]),
        )],
    );
    made.name = path.rsplit('.').next().unwrap_or(path).to_owned();
    made
}

fn ring_leaf(path: &str, x0: f64, x1: f64, r0: f64, r1: f64, pose: Pose) -> Leaf {
    let outline = Outline {
        vertices: vec![
            Vertex {
                x: x0,
                y: r0,
                bulge: 0.0,
            },
            Vertex {
                x: x1,
                y: r0,
                bulge: 0.0,
            },
            Vertex {
                x: x1,
                y: r1,
                bulge: 0.0,
            },
            Vertex {
                x: x0,
                y: r1,
                bulge: 0.0,
            },
        ],
    };
    Leaf::new(
        path,
        Shape::Turn {
            outline,
            sweep: TAU,
        },
        pose,
    )
}

#[test]
fn two_axis_offset_assembly_emits_all_bearing_bore_and_od_fits_without_duplicates() {
    let mut root = Node::told("asm", "asm".to_owned(), Vec::new());
    root.name = "asm".to_owned();

    let mut b1 = Node::told("bearing", "asm.b1".to_owned(), Vec::new());
    b1.name = "b1".to_owned();
    b1.nodes.push(ring_node("asm.b1.inner", "inner"));
    b1.nodes.push(ring_node("asm.b1.outer", "outer"));

    let mut b2 = Node::told("bearing", "asm.b2".to_owned(), Vec::new());
    b2.name = "b2".to_owned();
    b2.nodes.push(ring_node("asm.b2.inner", "inner"));
    b2.nodes.push(ring_node("asm.b2.outer", "outer"));

    root.nodes.push(b1);
    root.nodes.push(b2);

    let axis0 = Pose::new(V3::new(0.0, 0.0, 0.0), V3::X, V3::Y);
    let axis1 = Pose::new(V3::new(0.0, 0.0, 120.0), V3::Y, V3::Z);
    let bodies = [
        Body {
            path: "asm.b1".to_owned(),
            leaves: vec![
                ring_leaf("asm.b1.inner#0", 0.0, 27.0, 25.0, 35.0, axis0),
                ring_leaf("asm.b1.outer#0", 0.0, 27.0, 45.0, 55.0, axis0),
            ],
        },
        Body {
            path: "asm.b2".to_owned(),
            leaves: vec![
                ring_leaf("asm.b2.inner#0", 0.0, 29.0, 27.5, 38.0, axis1),
                ring_leaf("asm.b2.outer#0", 0.0, 29.0, 49.0, 60.0, axis1),
            ],
        },
    ];

    let written = Written::new(&root);
    let (found, _) = fits(&root, &bodies, None, &written);
    let got: Vec<&str> = found
        .iter()
        .filter_map(|size| match size {
            Size::Round { label, .. } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(got.len(), 4, "{got:?}");
    assert_eq!(got.iter().filter(|l| **l == "\u{2300}50 k6").count(), 1);
    assert_eq!(got.iter().filter(|l| **l == "\u{2300}110 H7").count(), 1);
    assert_eq!(got.iter().filter(|l| **l == "\u{2300}55 k6").count(), 1);
    assert_eq!(got.iter().filter(|l| **l == "\u{2300}120 H7").count(), 1);
}
