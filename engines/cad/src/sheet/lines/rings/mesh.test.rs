use std::f64::consts::TAU;

use arc_design::{Node, Quantity, Value};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3, Vertex};

use crate::camera::Camera;
use crate::flat::Ink;
use crate::marks::Frame;
use crate::paper::Item;
use crate::sheet::lines::{Center, Held, draw, rings::emit};
use crate::sight::Plane;

fn wheel_node(name: &str, path: &str, m: f64, z: f64, root_d: f64, tip_d: f64) -> Node {
    Node::told(
        name,
        path.to_owned(),
        vec![
            (
                "cad",
                Value::Record(vec![("kind".to_owned(), Value::Text("toothed".to_owned()))]),
            ),
            ("module", Value::Number(Quantity::length(m))),
            ("teeth", Value::Number(Quantity::plain(z))),
            ("root_d", Value::Number(Quantity::length(root_d))),
            ("tip_d", Value::Number(Quantity::length(tip_d))),
        ],
    )
}

fn cyl(r: f64, width: f64) -> Shape {
    let v = |x: f64, y: f64| Vertex { x, y, bulge: 0.0 };
    Shape::Turn {
        outline: Outline {
            vertices: vec![v(0.0, 0.0), v(width, 0.0), v(width, r), v(0.0, r)],
        },
        sweep: TAU,
    }
}

#[test]
fn mating_toothed_bodies_in_section_emit_iso_2203_mesh_overlay() {
    let mut root = Node::told("asm", "box".to_owned(), vec![]);
    root.nodes
        .push(wheel_node("w1", "box.w1", 4.0, 20.0, 70.0, 88.0));
    root.nodes
        .push(wheel_node("w2", "box.w2", 4.0, 50.0, 190.0, 208.0));
    let bodies = [
        Body {
            path: "box.w1".to_owned(),
            leaves: vec![Leaf::new("box.w1.rim", cyl(44.0, 40.0), Pose::default())],
        },
        Body {
            path: "box.w2".to_owned(),
            leaves: vec![Leaf::new(
                "box.w2.rim",
                cyl(104.0, 40.0),
                Pose::new(V3::new(0.0, 140.0, 0.0), V3::X, V3::Y),
            )],
        },
    ];
    let top = Camera::named("top").unwrap();
    let plane = Plane {
        at: V3::default(),
        toward: top.toward,
    };

    let mut plain = Vec::new();
    emit(&root, &bodies, &top, Held::All, None, &mut plain);
    assert!(
        !plain.iter().any(|c| matches!(c, Center::Symbol(_))),
        "non-section view must not emit mesh overlay"
    );

    let mut cut = Vec::new();
    emit(&root, &bodies, &top, Held::Behind(plane), None, &mut cut);
    let symbols: Vec<&Center> = cut
        .iter()
        .filter(|c| matches!(c, Center::Symbol(_)))
        .collect();
    assert_eq!(symbols.len(), 1);
    let frame = Frame {
        camera: top,
        scale: 1.0,
        turn: 0.0,
    };
    let rendered = draw(&mut symbols.into_iter(), &frame);
    let masks = rendered
        .iter()
        .filter(|item| matches!(item, Item::Shade { gray, .. } if (*gray - 1.0).abs() < 1e-6))
        .count();
    let centers = rendered
        .iter()
        .filter(|item| matches!(item, Item::Stroke(s) if s.ink == Ink::Center))
        .count();
    let outlines = rendered
        .iter()
        .filter(|item| matches!(item, Item::Stroke(s) if s.ink == Ink::Outline))
        .count();
    let hidden = rendered
        .iter()
        .filter(|item| matches!(item, Item::Stroke(s) if s.ink == Ink::Hidden))
        .count();
    assert_eq!(masks, 1);
    assert_eq!(centers, 1);
    assert_eq!(outlines, 3);
    assert_eq!(hidden, 1);
}
