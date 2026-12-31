use std::f64::consts::TAU;

use arc_kernel::solid::{Box3, Outline, Pose, Shape, V3};

use super::{
    CutSpec, Mark, camera_for, clip_centers, clip_strokes, host, host_index, parse, round_plane,
};
use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::layout::sheet::View;
use arc_machine::{Node, Piece as LowerPiece, Quantity, Value};
use crate::project::view::camera::Camera;
use crate::project::view::lines::Center;

fn empty_view(name: &str, camera: Camera, cell: (i32, i32)) -> View {
    View {
        name: name.to_owned(),
        camera,
        strokes: Vec::new(),
        shades: Vec::new(),
        cut: Vec::new(),
        centers: Vec::new(),
        sizes: Vec::new(),
        title: None,
        cell,
        planes: Vec::new(),
        at: None,
        scale: None,
        fold: None,
        tips: Vec::new(),
        traces: Vec::new(),
        owners: Vec::new(),
        axes: Vec::new(),
        faced: Vec::new(),
        marks: Vec::new(),
        sketch: None,
        note: None,
    }
}

fn turn_node(name: &str, path: &str, pose: Pose, span: (f64, f64), r: f64) -> Node {
    let mut node = Node::told(name, path.to_owned(), Vec::new());
    node.name = name.to_owned();
    node.poses = vec![pose];
    node.pieces = vec![LowerPiece {
        shape: Shape::Turn {
            outline: Outline::polygon(&[(span.0, 0.0), (span.1, 0.0), (span.1, r), (span.0, r)]),
            sweep: TAU,
        },
        pose: Pose::default(),
        cut: false,
        trims: Vec::new(),
    }];
    node
}

#[test]
fn parses_lengths_and_of_around_records() -> Result<(), String> {
    let value = Value::List(vec![
        Value::Number(Quantity::length(40.0)),
        Value::Record(vec![
            ("of".to_owned(), Value::Text("support".to_owned())),
            ("around".to_owned(), Value::Text("centre".to_owned())),
        ]),
        Value::Record(vec![("of".to_owned(), Value::Text("sleeve".to_owned()))]),
    ]);
    let (specs, wrong) = parse(Some(&value));
    if !wrong.is_empty() {
        return Err(format!("unexpected parse errors: {wrong:?}"));
    }
    let expected = vec![
        CutSpec::At(40.0),
        CutSpec::Of {
            of: "support".to_owned(),
            around: Some("centre".to_owned()),
            scale: None,
        },
        CutSpec::Of {
            of: "sleeve".to_owned(),
            around: None,
            scale: None,
        },
    ];
    if specs != expected {
        return Err(format!("unexpected specs: {specs:?}"));
    }
    let bad = Value::Record(vec![("around".to_owned(), Value::Text("x".to_owned()))]);
    let (bad_specs, bad_wrong) = parse(Some(&bad));
    if !bad_specs.is_empty() || bad_wrong.len() != 1 {
        return Err("expected missing `of` to report an error".to_owned());
    }
    Ok(())
}

#[test]
fn round_plane_and_camera_find_middle_of_coaxial_part() -> Result<(), String> {
    let mut root = Node::told("asm", "asm".to_owned(), Vec::new());
    let pose = Pose::new(V3::new(10.0, 20.0, 0.0), V3::Y, V3::X);
    root.nodes.push(turn_node(
        "support",
        "asm.support",
        pose,
        (0.0, 80.0),
        30.0,
    ));
    let (at, axis) = round_plane(&root, "support")?;
    if (at.x - 10.0).abs() > 1e-6 || (at.y - 60.0).abs() > 1e-6 || at.z.abs() > 1e-6 {
        return Err(format!("unexpected plane midpoint: {at:?}"));
    }
    let camera = camera_for(axis, "support")?;
    if (camera.along(at) - 60.0).abs() > 1e-6 {
        return Err(format!("unexpected camera.along: {}", camera.along(at)));
    }
    Ok(())
}

#[test]
fn host_places_round_section_trace_on_perpendicular_view() -> Result<(), String> {
    let front = Camera::named("front").ok_or_else(|| "missing front camera".to_owned())?;
    let top = Camera::named("top").ok_or_else(|| "missing top camera".to_owned())?;
    let left = Camera::named("left").ok_or_else(|| "missing left camera".to_owned())?;
    let mut views = vec![
        empty_view("front", front, (0, 0)),
        empty_view("top", top, (1, 0)),
        empty_view("section A", left, (0, 2)),
    ];
    if host_index(&views, V3::X) != Some(1) {
        return Err("expected `top` to outrank `front` as host".to_owned());
    }
    let reach = Box3 {
        low: V3::new(-50.0, -50.0, -50.0),
        high: V3::new(50.0, 50.0, 50.0),
    };
    host(
        &mut views,
        vec![Mark {
            trace: Center::Trace {
                at: V3::new(15.0, 0.0, 0.0),
                look: V3::X,
                reach,
                mark: 'A',
            },
            look: Some(V3::X),
        }],
    );
    let top_has_trace = views
        .get(1)
        .is_some_and(|view| view.centers.iter().any(Center::trace));
    if !top_has_trace {
        return Err("expected trace on perpendicular `top` view".to_owned());
    }
    Ok(())
}

#[test]
fn clip_helpers_trim_strokes_and_crosses_to_section_bounds() -> Result<(), String> {
    let bounds = Box2 {
        low: P2::new(-10.0, -10.0),
        high: P2::new(10.0, 10.0),
    };
    let strokes = vec![Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(-30.0, 0.0), P2::new(30.0, 0.0)),
    }];
    let clipped = clip_strokes(strokes, bounds);
    let Some(Stroke {
        path: Path2::Line(a, b),
        ..
    }) = clipped.first()
    else {
        return Err("expected one clipped stroke".to_owned());
    };
    if a.x < -10.01 || b.x > 10.01 {
        return Err(format!("stroke escaped bounds: {a:?}..{b:?}"));
    }
    let centers = vec![
        Center::Cross(P2::new(4.0, 0.0), [20.0, 20.0, 20.0, 20.0]),
        Center::Cross(P2::new(50.0, 0.0), [5.0, 5.0, 5.0, 5.0]),
    ];
    let kept = clip_centers(centers, bounds);
    match kept.as_slice() {
        [Center::Cross(_, arms)] => {
            if *arms != [6.0, 10.0, 14.0, 10.0] {
                return Err(format!("unexpected clamped arms: {arms:?}"));
            }
        }
        _ => return Err("expected only in-bounds cross to remain".to_owned()),
    }
    Ok(())
}

#[test]
fn a_section_looks_at_the_side_with_more_of_the_part() -> Result<(), String> {
    let front = Camera::named("front").ok_or_else(|| "missing front camera".to_owned())?;
    let looks = |low: f64, high: f64| {
        let mut job = super::Job {
            index: 0,
            camera: front,
            plane: crate::project::view::sight::Plane { at: V3::default(), toward: front.toward },
            round: true,
            keep_tips: false,
            around: None,
            scale: None,
        };
        let bounds = Box3 { low: V3::new(-9.0, low, -9.0), high: V3::new(9.0, high, 9.0) };
        job.look_at_more(&bounds);
        -job.camera.toward.y
    };
    if looks(-10.0, 40.0) < 0.0 || looks(-10.0, 10.0) < 0.0 || looks(-40.0, 10.0) > 0.0 {
        return Err("the section looks away from the larger rest".to_owned());
    }
    Ok(())
}
