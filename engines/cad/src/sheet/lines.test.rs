use super::*;

#[test]
fn merges_collinear_centerlines_and_bounds_overshoot() {
    let camera = Camera::named("front").unwrap();
    let frame = Frame {
        camera,
        scale: 1.0,
        turn: 0.0,
    };
    let centers = [
        Center::Path(Path2::Line(P2::new(0.0, 0.0), P2::new(12.0, 0.0))),
        Center::Path(Path2::Line(P2::new(4.0, 0.0), P2::new(24.0, 0.0))),
        Center::Path(Path2::Line(P2::new(25.0, 0.0), P2::new(125.0, 0.0))),
    ];
    let drawn = draw(&mut centers.iter(), &frame);
    let lines: Vec<(P2, P2)> = drawn
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(Stroke {
                ink: Ink::Center,
                path: Path2::Line(a, b),
            }) => Some((*a, *b)),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 1);
    let (a, b) = lines[0];
    let (lo, hi) = (a.x.min(b.x), a.x.max(b.x));
    assert!((lo + 2.0).abs() < 1e-6);
    assert!((hi - 127.0).abs() < 1e-6);
    assert!((overshoot(2.0, 1.0) - 0.7).abs() < 1e-6);
    assert!((overshoot(10.0, 1.0) - 1.5).abs() < 1e-6);
    assert!((overshoot(200.0, 1.0) - 2.0).abs() < 1e-6);
}

#[test]
fn radial_crosshair_aligns_ticks_with_pcd_center() {
    let camera = Camera::named("front").unwrap();
    let frame = Frame {
        camera,
        scale: 1.0,
        turn: 0.0,
    };
    let hub = P2::new(0.0, 0.0);
    let at = P2::new(50.0, 50.0);
    let centers = [Center::Radial(at, hub, 6.0)];
    let drawn = draw(&mut centers.iter(), &frame);
    let segs: Vec<(P2, P2)> = drawn
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(Stroke {
                ink: Ink::Center,
                path: Path2::Line(a, b),
            }) => Some((*a, *b)),
            _ => None,
        })
        .collect();
    assert_eq!(segs.len(), 2, "{segs:?}");
    let radial = hub.way(at);
    for (a, b) in segs {
        let dir = a.way(b);
        let dot = dir.dot(radial).abs();
        assert!(
            dot > 0.999 || dot < 0.001,
            "tick not radial/tangential: {dir:?} vs {radial:?}"
        );
    }
}

#[test]
fn small_cross_mark_uses_tight_overshoot_and_one_line_for_each_axis() {
    let camera = Camera::named("front").unwrap();
    let frame = Frame {
        camera,
        scale: 0.5,
        turn: 0.0,
    };
    let centers = [Center::Cross(P2::new(0.0, 0.0), [8.0; 4])];
    let drawn = draw(&mut centers.iter(), &frame);
    let lines: Vec<(P2, P2)> = drawn
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(Stroke {
                ink: Ink::Center,
                path: Path2::Line(a, b),
            }) => Some((*a, *b)),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 2, "one line for each axis: {lines:?}");
    let max_x = lines
        .iter()
        .flat_map(|(a, b)| [a.x.abs(), b.x.abs()])
        .fold(0.0, f64::max);
    assert!(max_x < 5.5, "crosshair protruded too far: max_x={max_x}");
}

#[test]
fn tiny_circle_crosshair_overshoot_scales_down_at_half_scale() {
    let camera = Camera::named("front").unwrap();
    let frame = Frame {
        camera,
        scale: 0.5,
        turn: 0.0,
    };
    let r = 1.5;
    let centers = [Center::Cross(P2::new(0.0, 0.0), [r; 4])];
    let drawn = draw(&mut centers.iter(), &frame);
    let max_x = drawn
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(Stroke {
                ink: Ink::Center,
                path: Path2::Line(a, b),
            }) => Some(a.x.abs().max(b.x.abs())),
            _ => None,
        })
        .fold(0.0, f64::max);
    let overshoot_paper = max_x - r * frame.scale;
    assert!(
        overshoot_paper <= 0.35,
        "tiny circle overshoot too large: {overshoot_paper}"
    );
}

#[test]
fn occluded_outer_rim_does_not_inflate_concentric_cross_radius() {
    use arc_solid::{Pose, Vertex};

    let v = |x: f64, y: f64| Vertex { x, y, bulge: 0.0 };
    let tube = Shape::Turn {
        outline: Outline {
            vertices: vec![v(0.0, 8.1), v(3.5, 8.1), v(3.5, 13.7), v(0.0, 13.7)],
        },
        sweep: std::f64::consts::TAU,
    };
    let body = Body {
        path: "asm.washer".to_owned(),
        leaves: vec![Leaf::new("asm.washer.ring", tube, Pose::default())],
    };
    let camera = Camera::named("right").unwrap();
    let strokes = [Stroke {
        ink: Ink::Outline,
        path: Path2::Arc {
            center: P2::default(),
            radius: 8.1,
            from: 0.0,
            sweep: std::f64::consts::TAU,
        },
    }];
    let root = Node::told("asm", "asm".to_owned(), vec![]);
    let out = centers(&root, &[body], (&camera, &strokes), Held::All);
    assert_eq!(out.len(), 1);
    let Center::Cross(_, arms) = out[0] else {
        panic!("expected Cross center, got {:?}", out[0]);
    };
    for arm in arms {
        assert!(
            (arm - 8.1).abs() < 1e-6,
            "cross leaked hidden outer radius: {arms:?}"
        );
    }
}

#[test]
fn side_view_throat_emits_concave_center_arcs_and_keeps_plain_lines_without_throat() {
    use arc_design::{Quantity, Value};
    use arc_solid::{Pose, Vertex};

    let make_wheel = |throat: Option<f64>| {
        let mut fields = vec![(
            "circles".to_owned(),
            Value::List(vec![Value::Number(Quantity::length(400.0))]),
        )];
        if let Some(t) = throat {
            fields.push(("throat".to_owned(), Value::Number(Quantity::length(t))));
        }
        let wheel = Node::told(
            "wheel",
            "box.wheel".to_owned(),
            vec![("cad", Value::Record(fields))],
        );
        let mut root = Node::told("asm", "box".to_owned(), vec![]);
        root.nodes.push(wheel);
        root
    };
    let v = |x: f64, y: f64| Vertex { x, y, bulge: 0.0 };
    let crown = Shape::Turn {
        outline: Outline {
            vertices: vec![v(10.0, 0.0), v(70.0, 0.0), v(70.0, 210.0), v(10.0, 210.0)],
        },
        sweep: std::f64::consts::TAU,
    };
    let bodies = [Body {
        path: "box.wheel".to_owned(),
        leaves: vec![Leaf::new("box.wheel.crown", crown, Pose::default())],
    }];
    let camera = Camera::named("top").unwrap();
    let frame = Frame {
        camera,
        scale: 1.0,
        turn: 0.0,
    };

    let with_throat = make_wheel(Some(50.0));
    let mut arc_centers = Vec::new();
    rings::emit(
        &with_throat,
        &bodies,
        &camera,
        Held::All,
        None,
        &mut arc_centers,
    );
    let drawn_arcs = draw(&mut arc_centers.iter(), &frame);
    let arcs: Vec<Path2> = drawn_arcs
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(Stroke {
                ink: Ink::Center,
                path: path @ Path2::Arc { .. },
            }) => Some(path.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(arcs.len(), 2, "{drawn_arcs:?}");
    let mut mids_y = Vec::new();
    for arc in &arcs {
        let Path2::Arc { radius, .. } = arc else {
            panic!("expected arc");
        };
        assert!((*radius - 50.0).abs() < 1e-6);
        let mid = arc.at(0.5);
        assert!((mid.x - 40.0).abs() < 1e-6, "mid={mid:?}");
        assert!((mid.y.abs() - 200.0).abs() < 1e-6, "mid={mid:?}");
        let start = arc.at(0.0);
        let end = arc.at(1.0);
        assert!((start.y.abs() - 210.0).abs() < 1e-6, "start={start:?}");
        assert!((end.y.abs() - 210.0).abs() < 1e-6, "end={end:?}");
        assert!((start.x - 10.0).abs() < 1e-6 || (start.x - 70.0).abs() < 1e-6);
        assert!((end.x - 10.0).abs() < 1e-6 || (end.x - 70.0).abs() < 1e-6);
        mids_y.push(mid.y);
    }
    mids_y.sort_by(f64::total_cmp);
    assert!((mids_y[0] + 200.0).abs() < 1e-6);
    assert!((mids_y[1] - 200.0).abs() < 1e-6);
    let midplane_lines: Vec<(P2, P2)> = drawn_arcs
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(Stroke {
                ink: Ink::Center,
                path: Path2::Line(a, b),
            }) => Some((*a, *b)),
            _ => None,
        })
        .collect();
    assert_eq!(midplane_lines.len(), 1, "{midplane_lines:?}");
    let (ma, mb) = midplane_lines[0];
    assert!(
        (ma.x - 40.0).abs() < 1e-6 && (mb.x - 40.0).abs() < 1e-6,
        "{midplane_lines:?}"
    );
    assert!((ma.y.min(mb.y) + 212.0).abs() < 1e-6, "{midplane_lines:?}");
    assert!((ma.y.max(mb.y) - 212.0).abs() < 1e-6, "{midplane_lines:?}");

    let without_throat = make_wheel(None);
    let mut line_centers = Vec::new();
    rings::emit(
        &without_throat,
        &bodies,
        &camera,
        Held::All,
        None,
        &mut line_centers,
    );
    let drawn_lines = draw(&mut line_centers.iter(), &frame);
    let line_count = drawn_lines
        .iter()
        .filter(|item| {
            matches!(
                item,
                Item::Stroke(Stroke {
                    ink: Ink::Center,
                    path: Path2::Line(..),
                })
            )
        })
        .count();
    assert_eq!(line_count, 2, "{drawn_lines:?}");
    assert!(drawn_lines.iter().all(|item| !matches!(
        item,
        Item::Stroke(Stroke {
            path: Path2::Arc { .. },
            ..
        })
    )));

    let wide = Shape::Turn {
        outline: Outline {
            vertices: vec![v(0.0, 0.0), v(120.0, 0.0), v(120.0, 210.0), v(0.0, 210.0)],
        },
        sweep: std::f64::consts::TAU,
    };
    let wide_bodies = [Body {
        path: "box.wheel".to_owned(),
        leaves: vec![Leaf::new("box.wheel.crown", wide, Pose::default())],
    }];
    let mut clamped = Vec::new();
    rings::emit(
        &with_throat,
        &wide_bodies,
        &camera,
        Held::All,
        None,
        &mut clamped,
    );
    let clamped_arcs: Vec<&Center> = clamped
        .iter()
        .filter(|c| matches!(c, Center::Path(Path2::Arc { .. })))
        .collect();
    let clamped_axes: Vec<&Center> = clamped
        .iter()
        .filter(|c| matches!(c, Center::Path(Path2::Line(..))))
        .collect();
    assert_eq!(clamped_arcs.len(), 2, "{clamped:?}");
    assert_eq!(clamped_axes.len(), 1, "{clamped:?}");
    for c in clamped_arcs {
        let Center::Path(Path2::Arc {
            center,
            radius,
            from,
            sweep,
        }) = c
        else {
            panic!("expected arc: {c:?}");
        };
        assert!(center.x.is_finite() && center.y.is_finite());
        assert!((*radius - 50.0).abs() < 1e-6);
        assert!(from.is_finite() && sweep.is_finite() && *sweep > 0.0);
    }
}

#[test]
fn drill_cone_cut_leaf_does_not_emit_axis_and_short_clipped_stubs_drop() {
    use arc_solid::Pose;

    let stock = Leaf::new(
        "block.body",
        Shape::Turn {
            outline: Outline::polygon(&[(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (0.0, 20.0)]),
            sweep: std::f64::consts::TAU,
        },
        Pose::default(),
    );
    let cone_leaf = Leaf::new(
        "block.bore",
        Shape::Turn {
            outline: Outline::polygon(&[(0.0, 0.0), (2.42, 0.0), (2.42, 4.19)]),
            sweep: std::f64::consts::TAU,
        },
        Pose::default(),
    )
    .hole();
    let bore_leaf = Leaf::new(
        "block.bore",
        Shape::Turn {
            outline: Outline::polygon(&[(2.42, 0.0), (30.0, 0.0), (30.0, 4.19), (2.42, 4.19)]),
            sweep: std::f64::consts::TAU,
        },
        Pose::default(),
    )
    .hole();
    let bodies = [Body {
        path: "block".to_owned(),
        leaves: vec![stock, cone_leaf, bore_leaf],
    }];
    let camera = Camera::named("front").unwrap();
    let root = Node::told("asm", "block".to_owned(), vec![]);
    let strokes = [
        Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(2.42, 4.19), P2::new(30.0, 4.19)),
        },
        Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(2.42, -4.19), P2::new(30.0, -4.19)),
        },
    ];
    let emitted = centers(&root, &bodies, (&camera, &strokes), Held::All);
    assert_eq!(emitted.len(), 1, "{emitted:?}");
    let Center::Path(Path2::Line(a, b)) = &emitted[0] else {
        panic!("expected bore centerline: {emitted:?}");
    };
    assert!(
        (a.x.min(b.x) - 2.42).abs() < 1e-6,
        "cone apex leaked: {a:?} {b:?}"
    );
    assert!((a.x.max(b.x) - 30.0).abs() < 1e-6, "{a:?} {b:?}");

    let frame = Frame {
        camera,
        scale: 0.5,
        turn: 0.0,
    };
    let clipped = [
        Center::Path(Path2::Poly(vec![P2::new(0.0, 0.0), P2::new(5.02, 0.0)])),
        Center::Path(Path2::Poly(vec![P2::new(21.0, 0.0), P2::new(64.4, 0.0)])),
        Center::Path(Path2::Line(P2::new(0.0, 20.0), P2::new(5.0, 20.0))),
    ];
    let drawn = draw(&mut clipped.iter(), &frame);
    let kept: Vec<(P2, P2)> = drawn
        .iter()
        .filter_map(|item| match item {
            Item::Stroke(Stroke {
                ink: Ink::Center,
                path: Path2::Line(p, q),
            }) => Some((*p, *q)),
            _ => None,
        })
        .collect();
    assert_eq!(
        kept.len(),
        2,
        "expected short clipped stub dropped: {kept:?}"
    );
    assert!(
        kept.iter()
            .any(|(p, q)| p.y.abs() < 1e-6 && p.to(*q) > 20.0)
    );
    assert!(kept.iter().any(|(p, _q)| (p.y - 10.0).abs() < 1e-6));

    let standalone = [Center::Path(Path2::Poly(vec![
        P2::new(0.0, 40.0),
        P2::new(5.0, 40.0),
    ]))];
    let kept_small: Vec<_> = draw(&mut standalone.iter(), &frame)
        .into_iter()
        .filter(|item| {
            matches!(
                item,
                Item::Stroke(Stroke {
                    ink: Ink::Center,
                    ..
                })
            )
        })
        .collect();
    assert_eq!(
        kept_small.len(),
        1,
        "standalone short hole centerline must not be dropped"
    );
}
