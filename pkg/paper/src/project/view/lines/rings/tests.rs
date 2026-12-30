use std::f64::consts::TAU;

use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape};

use super::{Context, Held, Path2, TurnIndex, walk_circles};
use arc_machine::{Node, Quantity, Value};
use crate::project::view::camera::Camera;
use crate::project::view::lines::Center;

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
