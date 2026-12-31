use std::f64::consts::TAU;

use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape};

use super::{Context, Held, Path2, TurnIndex, walk_circles};
use arc_machine::{Node, Quantity, Value};
use crate::project::view::camera::Camera;
use crate::project::view::lines::{Center, Clip};
use crate::project::view::open::broken;

fn wheel_body(path: &str) -> Body {
    let shape = Shape::Turn {
        outline: Outline::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 25.0), (0.0, 25.0)]),
        sweep: TAU,
    };
    Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(path, shape, Pose::default())],
    }
}

#[test]
fn explicit_circles_skip_nodes_outside_bodies() -> Result<(), String> {
    let camera = Camera::named("right").ok_or_else(|| "missing right camera".to_owned())?;
    let node = Node::told(
        "Gear",
        "asm.wheel".to_owned(),
        vec![(
            "cad",
            Value::Record(vec![(
                "circles".to_owned(),
                Value::List(vec![Value::Number(Quantity::length(40.0))]),
            )]),
        )],
    );
    let other = wheel_body("asm.housing");
    let absent_ctx = Context {
        arcs: false,
        bodies: std::slice::from_ref(&other),
        camera: &camera,
        held: Held::All,
        strokes: None,
        clip: None,
        spots: &[],
        turns: TurnIndex::build(std::slice::from_ref(&other)),
    };
    let mut absent_out = Vec::new();
    walk_circles(
        &node,
        &Pose::default(),
        &absent_ctx,
        &mut Vec::new(),
        &mut absent_out,
    );
    if !absent_out.is_empty() {
        return Err("expected explicit circle for absent body to be skipped".to_owned());
    }

    let own = wheel_body("asm.wheel");
    let present_ctx = Context {
        arcs: false,
        bodies: std::slice::from_ref(&own),
        camera: &camera,
        held: Held::All,
        strokes: None,
        clip: None,
        spots: &[],
        turns: TurnIndex::build(std::slice::from_ref(&own)),
    };
    let mut present_out = Vec::new();
    walk_circles(
        &node,
        &Pose::default(),
        &present_ctx,
        &mut Vec::new(),
        &mut present_out,
    );
    if !present_out
        .iter()
        .any(|item| matches!(item, Center::Path(_)))
    {
        return Err("expected explicit circle for present body to be emitted".to_owned());
    }
    Ok(())
}

#[test]
fn worm_wheel_emits_hidden_root_circle_end_on() -> Result<(), String> {
    let camera = Camera::named("right").ok_or_else(|| "missing right camera".to_owned())?;
    let shape = Shape::Turn {
        outline: Outline::polygon(&[(0.0, 40.0), (20.0, 40.0), (20.0, 110.0), (0.0, 110.0)]),
        sweep: TAU,
    };
    let body = Body {
        path: "asm.wheel".to_owned(),
        leaves: vec![Leaf::new("asm.wheel", shape, Pose::default())],
    };
    let node = Node::told(
        "WheelRim",
        "asm.wheel".to_owned(),
        vec![
            ("pitch_d", Value::Number(Quantity::length(200.0))),
            ("root_d", Value::Number(Quantity::length(180.0))),
            (
                "cad",
                Value::Record(vec![
                    ("kind".to_owned(), Value::Text("worm wheel".to_owned())),
                    (
                        "circles".to_owned(),
                        Value::List(vec![Value::Number(Quantity::length(200.0))]),
                    ),
                ]),
            ),
        ],
    );
    let ctx = Context {
        arcs: false,
        bodies: std::slice::from_ref(&body),
        camera: &camera,
        held: Held::All,
        strokes: None,
        clip: None,
        spots: &[],
        turns: TurnIndex::build(std::slice::from_ref(&body)),
    };
    let mut out = Vec::new();
    walk_circles(&node, &Pose::default(), &ctx, &mut Vec::new(), &mut out);
    let has_pitch = out.iter().any(|item| {
        matches!(
            item,
            Center::Path(Path2::Arc { radius, .. }) if (*radius - 100.0).abs() < 1e-6
        )
    });
    let has_root = out.iter().any(|item| {
        matches!(
            item,
            Center::Hidden(Path2::Arc { radius, .. }) if (*radius - 90.0).abs() < 1e-6
        )
    });
    if !has_pitch || !has_root {
        return Err(format!("expected pitch=100 and hidden root=90, got {out:?}"));
    }

    let toothed = Node::told(
        "SpurGear",
        "asm.wheel".to_owned(),
        vec![
            ("pitch_d", Value::Number(Quantity::length(200.0))),
            ("root_d", Value::Number(Quantity::length(180.0))),
            (
                "cad",
                Value::Record(vec![(
                    "kind".to_owned(),
                    Value::Text("toothed".to_owned()),
                )]),
            ),
        ],
    );
    let mut toothed_out = Vec::new();
    walk_circles(
        &toothed,
        &Pose::default(),
        &ctx,
        &mut Vec::new(),
        &mut toothed_out,
    );
    if toothed_out
        .iter()
        .any(|item| matches!(item, Center::Hidden(_)))
    {
        return Err(format!("unexpected hidden root circle on toothed gear: {toothed_out:?}"));
    }
    Ok(())
}

#[test]
fn worm_wheel_root_circle_clips_to_clip_and_open_window() -> Result<(), String> {
    let camera = Camera::named("front").ok_or_else(|| "missing front camera".to_owned())?;
    let wheel_pose = Pose {
        at: arc_kernel::solid::V3::new(0.0, 0.0, 0.0),
        x: arc_kernel::solid::V3::Y,
        y: arc_kernel::solid::V3::new(-1.0, 0.0, 0.0),
        z: arc_kernel::solid::V3::Z,
    };
    let shape = Shape::Turn {
        outline: Outline::polygon(&[(-10.0, 40.0), (10.0, 40.0), (10.0, 110.0), (-10.0, 110.0)]),
        sweep: TAU,
    };
    let wheel_body = Body {
        path: "asm.wheel".to_owned(),
        leaves: vec![Leaf::new("asm.wheel", shape, wheel_pose)],
    };
    let blocker_shape = Shape::Turn {
        outline: Outline::polygon(&[(-10.0, 0.0), (10.0, 0.0), (10.0, 120.0), (-10.0, 120.0)]),
        sweep: TAU,
    };
    let blocker_pose = Pose {
        at: arc_kernel::solid::V3::new(0.0, -200.0, -80.0),
        x: arc_kernel::solid::V3::X,
        y: arc_kernel::solid::V3::Y,
        z: arc_kernel::solid::V3::Z,
    };
    let blocker_body = Body {
        path: "asm.blocker".to_owned(),
        leaves: vec![Leaf::new("asm.blocker", blocker_shape, blocker_pose)],
    };
    let bodies = vec![wheel_body, blocker_body];
    let clip = Clip::build(
        &bodies,
        &[false, true],
        &[(0, Vec::new())],
        (None, &[]),
        &camera,
    );
    let root_node = Node::told(
        "Asm",
        "asm".to_owned(),
        vec![(
            "cad",
            Value::Record(vec![(
                "open".to_owned(),
                Value::List(vec![Value::Record(vec![
                    ("of".to_owned(), Value::Text("wheel".to_owned())),
                    ("view".to_owned(), Value::Text("front".to_owned())),
                    (
                        "exclude".to_owned(),
                        Value::List(vec![Value::Text("wheel".to_owned())]),
                    ),
                    (
                        "outline".to_owned(),
                        Value::List(vec![
                            Value::List(vec![
                                Value::Number(Quantity::length(-120.0)),
                                Value::Number(Quantity::length(0.0)),
                            ]),
                            Value::List(vec![
                                Value::Number(Quantity::length(120.0)),
                                Value::Number(Quantity::length(0.0)),
                            ]),
                            Value::List(vec![
                                Value::Number(Quantity::length(120.0)),
                                Value::Number(Quantity::length(120.0)),
                            ]),
                            Value::List(vec![
                                Value::Number(Quantity::length(-120.0)),
                                Value::Number(Quantity::length(120.0)),
                            ]),
                        ]),
                    ),
                ])]),
            )]),
        )],
    );
    let mut wheel_node = Node::told(
        "WheelRim",
        "asm.wheel".to_owned(),
        vec![
            ("pitch_d", Value::Number(Quantity::length(200.0))),
            ("root_d", Value::Number(Quantity::length(180.0))),
            (
                "cad",
                Value::Record(vec![
                    ("kind".to_owned(), Value::Text("worm wheel".to_owned())),
                    (
                        "circles".to_owned(),
                        Value::List(vec![Value::Number(Quantity::length(200.0))]),
                    ),
                ]),
            ),
        ],
    );
    wheel_node.name = "wheel".to_owned();
    wheel_node.poses = vec![wheel_pose];
    wheel_node.pieces.push(arc_machine::Piece {
        shape: Shape::Turn {
            outline: Outline::polygon(&[(-10.0, 40.0), (10.0, 40.0), (10.0, 110.0), (-10.0, 110.0)]),
            sweep: TAU,
        },
        pose: Pose::default(),
        cut: false,
        trims: Vec::new(),
    });
    let mut asm = root_node;
    asm.nodes.push(wheel_node);
    let (spots, errs) = broken(&asm);
    if !errs.is_empty() || spots.is_empty() {
        return Err(format!("expected 1 open spot, got {spots:?} errs={errs:?}"));
    }
    let ctx = Context {
        arcs: false,
        bodies: &bodies,
        camera: &camera,
        held: Held::All,
        strokes: None,
        clip: Some(&clip),
        spots: &spots,
        turns: TurnIndex::build(&bodies),
    };
    let mut out = Vec::new();
    walk_circles(&asm, &Pose::default(), &ctx, &mut Vec::new(), &mut out);
    let pitch_full = out.iter().any(|item| {
        matches!(
            item,
            Center::Path(Path2::Arc { radius, sweep, .. })
                if (*radius - 100.0).abs() < 1e-6 && (*sweep - TAU).abs() < 1e-3
        )
    });
    let root_arcs: Vec<f64> = out
        .iter()
        .filter_map(|item| match item {
            Center::Hidden(Path2::Arc { radius, .. }) => Some(*radius),
            Center::Hidden(path) => Some(path.length()),
            _ => None,
        })
        .collect();
    let root_len: f64 = out
        .iter()
        .filter_map(|item| match item {
            Center::Hidden(path) => Some(path.length()),
            _ => None,
        })
        .sum();
    if !pitch_full {
        return Err(format!("expected full pitch circle, got {out:?}"));
    }
    if root_arcs.is_empty() || root_len >= 0.6 * TAU * 90.0 {
        return Err(format!("expected clipped hidden root arc, got len={root_len} in {out:?}"));
    }
    let leaks_below = out.iter().any(|item| match item {
        Center::Hidden(path) => (0..=20).any(|i| path.at(f64::from(i) / 20.0).y < -15.0),
        _ => false,
    });
    if leaks_below {
        return Err(format!("hidden root arc leaked below open window: {out:?}"));
    }
    Ok(())
}
