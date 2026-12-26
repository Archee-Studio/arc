use arc_design::Quantity;
use arc_solid::{Outline, Vertex};

use super::*;
use crate::sight::Plane;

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

#[test]
fn resolves_rotated_subpart_gear_axis() {
    let crown_pose = Pose::new(V3::new(100.0, -10.0, 5.0), V3::Y, -V3::X);
    let rim = turn_body("box.gear", "box.gear.rim", crown_pose, 40.0, 20.0);
    let mut crown = turn_body("box.gear", "box.gear.crown", crown_pose, 55.0, 20.0);
    crown.leaves.extend(rim.leaves);
    let bodies = [crown];
    let mut root = Node::told("asm", "box".to_owned(), vec![]);
    let gear = Node::told("gear", "box.gear".to_owned(), vec![]);
    root.nodes.push(gear);
    let index = TurnIndex::build(&bodies);
    let resolved = index
        .resolve(&root.nodes[0], &Pose::default(), None, None)
        .unwrap();
    assert!((resolved.axis.dot(V3::Y) - 1.0).abs() < 1e-9);
    assert!((resolved.radius - 55.0).abs() < 1e-9);
}

#[test]
fn side_view_pitch_lines_bind_to_matching_radius_leaf() {
    let cad = Value::Record(vec![(
        "circles".to_owned(),
        Value::List(vec![Value::Number(Quantity::length(400.0))]),
    )]);
    let wheel = Node::told("wheel", "box.wheel".to_owned(), vec![("cad", cad)]);
    let mut root = Node::told("asm", "box".to_owned(), vec![]);
    root.nodes.push(wheel);

    let blank_leaf = Leaf::new("box.wheel.blank", cyl(187.5, 196.0), Pose::default());
    let crown_leaf = Leaf::new(
        "box.wheel.crown",
        cyl(210.0, 100.0),
        Pose::new(V3::new(96.0, 0.0, 0.0), V3::X, V3::Y),
    );
    let bodies = [Body {
        path: "box.wheel".to_owned(),
        leaves: vec![blank_leaf, crown_leaf],
    }];

    let index = TurnIndex::build(&bodies);
    let box_all = Some(Box3 {
        low: V3::new(0.0, -210.0, -210.0),
        high: V3::new(196.0, 210.0, 210.0),
    });
    let matched = index
        .resolve(&root.nodes[0], &Pose::default(), box_all, Some(200.0))
        .unwrap();
    assert!((matched.ends.0.x - 96.0).abs() < 1e-9);
    assert!((matched.ends.1.x - 196.0).abs() < 1e-9);

    let fallback = index
        .resolve(&root.nodes[0], &Pose::default(), box_all, Some(50.0))
        .unwrap();
    assert!((fallback.radius - 210.0).abs() < 1e-9);

    let top = Camera::named("top").unwrap();
    let mut side = Vec::new();
    emit(&root, &bodies, &top, Held::All, None, &mut side);
    let spans: Vec<(f64, f64)> = side
        .iter()
        .filter_map(|c| match c {
            Center::Path(Path2::Line(a, b)) => Some((a.x.min(b.x), a.x.max(b.x))),
            _ => None,
        })
        .collect();
    assert_eq!(spans.len(), 2);
    for (x0, x1) in spans {
        assert!((x0 - 96.0).abs() < 1e-6, "got {x0}..{x1}");
        assert!((x1 - 196.0).abs() < 1e-6, "got {x0}..{x1}");
    }
}

#[test]
fn emits_unoccluded_gear_circles_behind_cut_and_skips_cleared_side_lines() {
    let cad = Value::Record(vec![
        (
            "circles".to_owned(),
            Value::List(vec![Value::Number(Quantity::length(100.0))]),
        ),
        ("kind".to_owned(), Value::Text("toothed".to_owned())),
    ]);
    let gear = Node::told("gear", "box.gear".to_owned(), vec![("cad", cad)]);
    let mut root = Node::told("asm", "box".to_owned(), vec![]);
    root.nodes.push(gear);

    let crown_pose = Pose::new(V3::new(10.0, -10.0, 0.0), V3::Y, -V3::X);
    let gear_body = turn_body("box.gear", "box.gear.crown", crown_pose, 55.0, 20.0);
    let housing_body = turn_body(
        "box.housing",
        "box.housing.wall",
        Pose::default(),
        90.0,
        80.0,
    );
    let bodies = [gear_body, housing_body];

    let front = Camera::named("front").unwrap();
    let behind = Held::Behind(Plane {
        at: V3::new(0.0, -50.0, 0.0),
        toward: front.toward,
    });
    let mut end_on = Vec::new();
    emit(&root, &bodies, &front, behind, None, &mut end_on);
    let radii: Vec<f64> = end_on
        .iter()
        .filter_map(|c| match c {
            Center::Path(Path2::Arc { radius, .. }) => Some(*radius),
            _ => None,
        })
        .collect();
    assert_eq!(radii.len(), 1, "{radii:?}");
    assert!((radii[0] - 50.0).abs() < 1e-6, "{radii:?}");

    let cut_away = Held::Behind(Plane {
        at: V3::new(0.0, 50.0, 0.0),
        toward: front.toward,
    });
    let mut gone = Vec::new();
    emit(&root, &bodies, &front, cut_away, None, &mut gone);
    assert!(gone.is_empty());

    let top = Camera::named("top").unwrap();
    let mut side = Vec::new();
    emit(&root, &bodies, &top, Held::All, None, &mut side);
    let line_count = side
        .iter()
        .filter(|c| matches!(c, Center::Path(Path2::Line(..))))
        .count();
    assert_eq!(line_count, 2);

    let cleared = Held::Behind(Plane {
        at: V3::new(0.0, 0.0, -500.0),
        toward: top.toward,
    });
    let mut cleared_out = Vec::new();
    emit(&root, &bodies, &top, cleared, None, &mut cleared_out);
    assert!(cleared_out.is_empty());
}

#[test]
fn hides_occluded_side_gear_lines_but_keeps_front_pitch_and_exposed_side_lines() {
    let cad = Value::Record(vec![
        (
            "circles".to_owned(),
            Value::List(vec![Value::Number(Quantity::length(100.0))]),
        ),
        ("kind".to_owned(), Value::Text("toothed".to_owned())),
    ]);
    let gear = Node::told("gear", "box.gear".to_owned(), vec![("cad", cad)]);
    let mut root = Node::told("asm", "box".to_owned(), vec![]);
    root.nodes.push(gear);

    let crown_pose = Pose::new(V3::new(0.0, -10.0, 0.0), V3::Y, -V3::X);
    let gear_body = turn_body("box.gear", "box.gear.crown", crown_pose, 55.0, 20.0);
    let housing_body = turn_body(
        "box.housing",
        "box.housing.wall",
        Pose::default(),
        90.0,
        80.0,
    );
    let bodies = [gear_body, housing_body];

    let front = Camera::named("front").unwrap();
    let closed: [Stroke; 0] = [];
    let mut front_out = Vec::new();
    emit(
        &root,
        &bodies,
        &front,
        Held::All,
        Some(&closed),
        &mut front_out,
    );
    let radii: Vec<f64> = front_out
        .iter()
        .filter_map(|c| match c {
            Center::Path(Path2::Arc { radius, .. }) => Some(*radius),
            _ => None,
        })
        .collect();
    assert!(radii.iter().any(|r| (*r - 50.0).abs() < 1e-6));

    let left = Camera::named("left").unwrap();
    let mut hidden_side = Vec::new();
    emit(
        &root,
        &bodies,
        &left,
        Held::All,
        Some(&closed),
        &mut hidden_side,
    );
    assert!(hidden_side.is_empty());

    let visible_edge = [Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(-10.0, 55.0), P2::new(10.0, 55.0)),
    }];
    let mut shown_side = Vec::new();
    emit(
        &root,
        &bodies,
        &left,
        Held::All,
        Some(&visible_edge),
        &mut shown_side,
    );
    assert_eq!(
        shown_side
            .iter()
            .filter(|c| matches!(c, Center::Path(Path2::Line(..))))
            .count(),
        2
    );
}

#[test]
fn throated_wheel_in_assembly_side_view_skips_outer_envelope_center_lines() {
    let cad = Value::Record(vec![
        (
            "circles".to_owned(),
            Value::List(vec![Value::Number(Quantity::length(400.0))]),
        ),
        ("throat".to_owned(), Value::Number(Quantity::length(50.0))),
        ("kind".to_owned(), Value::Text("toothed".to_owned())),
    ]);
    let wheel = Node::told("wheel", "box.wheel".to_owned(), vec![("cad", cad)]);
    let mut root = Node::told("asm", "box".to_owned(), vec![]);
    root.nodes.push(wheel);

    let wheel_body = turn_body("box.wheel", "box.wheel.teeth", Pose::default(), 217.5, 90.0);
    let housing_body = turn_body(
        "box.housing",
        "box.housing.wall",
        Pose::default(),
        260.0,
        120.0,
    );
    let bodies = [wheel_body, housing_body];

    let top = Camera::named("top").unwrap();
    let mut side = Vec::new();
    emit(&root, &bodies, &top, Held::All, None, &mut side);
    let arc_count = side
        .iter()
        .filter(|c| matches!(c, Center::Path(Path2::Arc { radius, .. }) if (*radius - 50.0).abs() < 1e-6))
        .count();
    let lines: Vec<(P2, P2)> = side
        .iter()
        .filter_map(|c| match c {
            Center::Path(Path2::Line(a, b)) => Some((*a, *b)),
            _ => None,
        })
        .collect();
    assert_eq!(arc_count, 2, "{side:?}");
    assert_eq!(lines.len(), 1, "{lines:?}");
    let (a, b) = lines[0];
    assert!(
        (a.x - 45.0).abs() < 1e-6 && (b.x - 45.0).abs() < 1e-6,
        "{lines:?}"
    );

    let right = Camera::named("right").unwrap();
    let mut end_on = Vec::new();
    emit(&root, &bodies, &right, Held::All, None, &mut end_on);
    let radii: Vec<f64> = end_on
        .iter()
        .filter_map(|c| match c {
            Center::Path(Path2::Arc { radius, .. }) => Some(*radius),
            _ => None,
        })
        .collect();
    assert_eq!(radii.len(), 1, "{radii:?}");
    assert!((radii[0] - 200.0).abs() < 1e-6, "{radii:?}");
}
