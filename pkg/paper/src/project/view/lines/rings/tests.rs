use std::f64::consts::TAU;

use arc_kernel::solid::{Body, Leaf, Outline, Pose, Shape};

use super::{Context, Held, TurnIndex, walk_circles};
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
