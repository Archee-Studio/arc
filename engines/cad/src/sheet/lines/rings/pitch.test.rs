use std::f64::consts::TAU;

use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3, Vertex};

use super::*;
use crate::camera::Camera;
use crate::flat::Path2;
use crate::sheet::lines::rings::emit;
use crate::sheet::lines::{Center, Held};

fn cyl(r: f64, width: f64) -> Shape {
    let v = |x: f64, y: f64| Vertex { x, y, bulge: 0.0 };
    Shape::Turn {
        outline: Outline {
            vertices: vec![v(0.0, 0.0), v(width, 0.0), v(width, r), v(0.0, r)],
        },
        sweep: TAU,
    }
}

fn turn_body(path: &str, leaf_path: &str, pose: Pose, r_out: f64, width: f64) -> Body {
    Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(leaf_path, cyl(r_out, width), pose)],
    }
}

fn arc_radii(items: &[Center]) -> Vec<f64> {
    items
        .iter()
        .filter_map(|c| match c {
            Center::Path(Path2::Arc { radius, .. }) => Some(*radius),
            _ => None,
        })
        .collect()
}

#[test]
fn auto_emits_helical_pitch_circle_and_bounded_side_lines() {
    let wheel = Node::told(
        "wheel",
        "box.wheel".to_owned(),
        vec![
            (
                "cad",
                Value::Record(vec![("kind".to_owned(), Value::Text("toothed".to_owned()))]),
            ),
            ("module", Value::Number(Quantity::length(4.0))),
            ("teeth", Value::Number(Quantity::plain(25.0))),
            (
                "helix",
                Value::Number(Quantity::turn(20.0_f64.to_radians())),
            ),
            ("root_d", Value::Number(Quantity::length(96.0))),
        ],
    );
    let pitch_d = 4.0 * 25.0 / 20.0_f64.to_radians().cos();
    let pitch_r = pitch_d / 2.0;
    let mut root = Node::told("asm", "box".to_owned(), vec![]);
    root.nodes.push(wheel);

    let blank = Leaf::new("box.wheel.blank", cyl(46.0, 80.0), Pose::default());
    let crown = Leaf::new(
        "box.wheel.crown",
        cyl(pitch_r + 4.0, 40.0),
        Pose::new(V3::new(20.0, 0.0, 0.0), V3::X, V3::Y),
    );
    let bodies = [Body {
        path: "box.wheel".to_owned(),
        leaves: vec![blank, crown],
    }];

    let right = Camera::named("right").unwrap();
    let mut face = Vec::new();
    emit(&root, &bodies, &right, Held::All, None, &mut face);
    let radii = arc_radii(&face);
    assert_eq!(radii.len(), 1);
    assert!((radii[0] - pitch_r).abs() < 1e-6);

    let top = Camera::named("top").unwrap();
    let mut side = Vec::new();
    emit(&root, &bodies, &top, Held::All, None, &mut side);
    let lines: Vec<(f64, f64, f64)> = side
        .iter()
        .filter_map(|c| match c {
            Center::Path(Path2::Line(a, b)) => Some((a.x.min(b.x), a.x.max(b.x), a.y)),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 2);
    for (x0, x1, y) in lines {
        assert!((x0 - 20.0).abs() < 1e-6);
        assert!((x1 - 60.0).abs() < 1e-6);
        assert!((y.abs() - pitch_r).abs() < 1e-6);
    }
}

#[test]
fn skips_duplicate_pitch_within_tolerance_and_rejects_inconsistent_bounds() {
    let near_dup = Node::told(
        "wheel",
        "box.wheel".to_owned(),
        vec![
            (
                "cad",
                Value::Record(vec![
                    ("kind".to_owned(), Value::Text("worm wheel".to_owned())),
                    (
                        "circles".to_owned(),
                        Value::List(vec![Value::Number(Quantity::length(100.3))]),
                    ),
                ]),
            ),
            ("pitch_d", Value::Number(Quantity::length(100.0))),
        ],
    );
    let mut root = Node::told("asm", "box".to_owned(), vec![]);
    root.nodes.push(near_dup);
    let bodies = [turn_body(
        "box.wheel",
        "box.wheel.rim",
        Pose::default(),
        58.0,
        30.0,
    )];

    let right = Camera::named("right").unwrap();
    let mut face = Vec::new();
    emit(&root, &bodies, &right, Held::All, None, &mut face);
    assert_eq!(arc_radii(&face).len(), 1);
    let top = Camera::named("top").unwrap();
    let mut side = Vec::new();
    emit(&root, &bodies, &top, Held::All, None, &mut side);
    assert_eq!(side.len(), 2);

    let explicit_only = Node::told(
        "wheel",
        "box.wheel".to_owned(),
        vec![
            (
                "cad",
                Value::Record(vec![("kind".to_owned(), Value::Text("toothed".to_owned()))]),
            ),
            ("pitch_d", Value::Number(Quantity::length(100.0))),
            ("tip_d", Value::Number(Quantity::length(95.0))),
        ],
    );
    assert!(radius(&explicit_only, 110.0).is_none());

    let bad_root = Node::told(
        "wheel",
        "box.wheel".to_owned(),
        vec![
            ("m", Value::Number(Quantity::length(4.0))),
            ("z", Value::Number(Quantity::plain(25.0))),
            ("root_d", Value::Number(Quantity::length(100.0))),
        ],
    );
    assert!(radius(&bad_root, 110.0).is_none());

    let valid_mz = Node::told(
        "wheel",
        "box.wheel".to_owned(),
        vec![
            ("m", Value::Number(Quantity::length(4.0))),
            ("z", Value::Number(Quantity::plain(25.0))),
            ("beta", Value::Number(Quantity::turn(0.0))),
            ("root_d", Value::Number(Quantity::length(90.0))),
        ],
    );
    assert_eq!(radius(&valid_mz, 108.0), Some(50.0));
    assert!(radius(&valid_mz, 100.0).is_none());
}

#[test]
fn non_toothed_revolved_part_is_unaffected() {
    let plain = Node::told(
        "drum",
        "box.drum".to_owned(),
        vec![
            ("pitch_d", Value::Number(Quantity::length(100.0))),
            ("module", Value::Number(Quantity::length(4.0))),
            ("teeth", Value::Number(Quantity::plain(25.0))),
        ],
    );
    let mut plain_root = Node::told("asm", "box".to_owned(), vec![]);
    plain_root.nodes.push(plain);
    let plain_bodies = [turn_body(
        "box.drum",
        "box.drum.body",
        Pose::default(),
        58.0,
        30.0,
    )];

    let right = Camera::named("right").unwrap();
    let top = Camera::named("top").unwrap();
    let mut out = Vec::new();
    emit(
        &plain_root,
        &plain_bodies,
        &right,
        Held::All,
        None,
        &mut out,
    );
    assert!(out.is_empty());
    emit(&plain_root, &plain_bodies, &top, Held::All, None, &mut out);
    assert!(out.is_empty());
}
