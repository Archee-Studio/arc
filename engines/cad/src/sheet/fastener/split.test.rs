use std::sync::Arc;

use arc_solid::{Leaf, Outline, Shape, V3, Vertex};

use super::*;
use crate::camera::Camera;

fn washer_body(path: &str, r_in: f64, r_out: f64, thick: f64, pose: Pose) -> (Body, Split) {
    let v = |x: f64, y: f64| Vertex { x, y, bulge: 0.0 };
    let shape = Shape::Turn {
        outline: Outline {
            vertices: vec![v(0.0, r_in), v(thick, r_in), v(thick, r_out), v(0.0, r_out)],
        },
        sweep: TAU,
    };
    let body = Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(format!("{path}.ring"), shape, pose)],
    };
    let split = Split {
        path: format!("{path}.ring"),
        pose,
        ends: (0.0, thick),
        r_out,
    };
    (body, split)
}

#[test]
fn split_washer_emits_parallel_60_deg_slashes_inside_rectangle() {
    let pose = Pose::new(V3::default(), V3::Z, V3::X);
    let (body, split) = washer_body("asm.w", 8.1, 13.7, 3.5, pose);
    let sight = Sight {
        bodies: &[body],
        keep: &[true],
        camera: Camera::named("front").unwrap(),
        plane: None,
    };
    let mut strokes = Vec::new();
    apply(&sight, &[split], &mut strokes, &[]);
    assert_eq!(strokes.len(), 2);
    let mut mids = Vec::new();
    for stroke in &strokes {
        let Path2::Line(a, b) = stroke.path else {
            panic!("expected line");
        };
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let angle = dy.atan2(dx).to_degrees();
        assert!(
            (angle - 60.0).abs() < 1e-4,
            "expected 60 deg slash pair, got {angle}"
        );
        assert!((a.y - 0.0).abs() < 1e-6);
        assert!((b.y - 3.5).abs() < 1e-6);
        assert!(a.x.abs() < 13.7 && b.x.abs() < 13.7);
        mids.push(f64::midpoint(a.x, b.x));
    }
    assert!(
        mids.iter().all(|x| *x < 0.0),
        "expected slightly left of center: {mids:?}"
    );
    assert!((mids[1] - mids[0]).abs() > 1.0);
}

#[test]
fn split_washer_strips_oblique_cut_stubs_and_keeps_outline() {
    let pose = Pose::new(V3::default(), V3::Z, V3::X);
    let (body, split) = washer_body("asm.w", 8.1, 13.7, 3.5, pose);
    let owner: Arc<str> = "asm.w".into();
    let top_edge = Path2::Line(P2::new(-13.7, 3.5), P2::new(13.7, 3.5));
    let stub_a = Path2::Line(P2::new(-9.5, 1.3), P2::new(-9.8, 0.8));
    let stub_b = Path2::Line(P2::new(-9.8, 2.2), P2::new(-9.5, 2.7));
    let mut strokes = vec![
        Stroke {
            ink: Ink::Outline,
            path: top_edge.clone(),
        },
        Stroke {
            ink: Ink::Outline,
            path: stub_a.clone(),
        },
        Stroke {
            ink: Ink::Outline,
            path: stub_b.clone(),
        },
    ];
    let traces = vec![
        (Arc::clone(&owner), top_edge),
        (Arc::clone(&owner), stub_a),
        (Arc::clone(&owner), stub_b),
    ];
    let sight = Sight {
        bodies: &[body],
        keep: &[true],
        camera: Camera::named("front").unwrap(),
        plane: None,
    };
    apply(&sight, &[split], &mut strokes, &traces);
    assert_eq!(
        strokes.len(),
        3,
        "expected top edge + 2 canonical slashes: {strokes:?}"
    );
    assert!(
        strokes
            .iter()
            .any(|s| same_line(&s.path, P2::new(-13.7, 3.5), P2::new(13.7, 3.5)))
    );
    assert!(
        !strokes
            .iter()
            .any(|s| same_line(&s.path, P2::new(-9.5, 1.3), P2::new(-9.8, 0.8)))
    );
}

#[test]
fn split_washer_strips_curved_poly_and_arc_cut_stubs_and_keeps_face_edge() {
    let pose = Pose::new(V3::default(), V3::Z, V3::X);
    let (body, split) = washer_body("asm.w", 8.1, 13.7, 3.5, pose);
    let owner: Arc<str> = "asm.w".into();
    let compound = Path2::Poly(vec![
        P2::new(-9.7, 1.0),
        P2::new(-9.0, 2.0),
        P2::new(-8.1, 3.5),
        P2::new(-4.5, 3.5),
    ]);
    let pure_curve = Path2::Poly(vec![
        P2::new(-11.2, 0.0),
        P2::new(-10.1, 1.8),
        P2::new(-8.9, 3.5),
    ]);
    let arc_stub = Path2::Arc {
        center: P2::new(-6.0, 1.8),
        radius: 1.4,
        from: 0.2,
        sweep: 1.4,
    };
    let mut strokes = vec![
        Stroke {
            ink: Ink::Outline,
            path: compound.clone(),
        },
        Stroke {
            ink: Ink::Outline,
            path: pure_curve.clone(),
        },
        Stroke {
            ink: Ink::Outline,
            path: arc_stub.clone(),
        },
    ];
    let traces = vec![
        (Arc::clone(&owner), compound),
        (Arc::clone(&owner), pure_curve),
        (Arc::clone(&owner), arc_stub),
    ];
    let sight = Sight {
        bodies: &[body],
        keep: &[true],
        camera: Camera::named("front").unwrap(),
        plane: None,
    };
    apply(&sight, &[split], &mut strokes, &traces);
    assert_eq!(
        strokes.len(),
        3,
        "expected face edge + 2 slashes: {strokes:?}"
    );
    assert!(
        strokes
            .iter()
            .any(|s| same_line(&s.path, P2::new(-8.1, 3.5), P2::new(-4.5, 3.5)))
    );
    let slashes = strokes
        .iter()
        .filter(|s| matches!(s.path, Path2::Line(a, b) if (a.y - b.y).abs() > 1.0))
        .count();
    assert_eq!(slashes, 2);
}

#[test]
fn split_washer_horizontal_and_duplicate_emit_single_parallel_pair() {
    let pose = Pose::new(V3::default(), V3::X, V3::Y);
    let (body, split) = washer_body("asm.w", 8.1, 13.7, 3.5, pose);
    let dup = Split {
        path: "asm.w.ring".into(),
        pose: Pose::new(V3::new(0.0, 20.0, 0.0), V3::X, V3::Y),
        ends: (0.0, 3.5),
        r_out: 13.7,
    };
    let sight = Sight {
        bodies: &[body],
        keep: &[true],
        camera: Camera::named("front").unwrap(),
        plane: None,
    };
    let mut strokes = Vec::new();
    apply(&sight, &[split, dup], &mut strokes, &[]);
    assert_eq!(strokes.len(), 2);
    for stroke in &strokes {
        let Path2::Line(a, b) = stroke.path else {
            panic!("expected line");
        };
        let angle = (b.y - a.y).atan2(b.x - a.x).to_degrees();
        assert!(
            (angle - 30.0).abs() < 1e-4,
            "expected 60 deg from face (30 deg): {angle}"
        );
        assert!((a.x - 0.0).abs() < 1e-6 && (b.x - 3.5).abs() < 1e-6);
    }
    let plane = Some(crate::sight::Plane {
        at: V3::default(),
        toward: Camera::named("front").unwrap().toward,
    });
    let (b2, s2) = washer_body(
        "asm.w2",
        8.1,
        13.7,
        3.5,
        Pose::new(V3::new(0.0, 5.0, 0.0), V3::Z, V3::X),
    );
    let breakout = Sight {
        bodies: &[b2],
        keep: &[true],
        camera: Camera::named("front").unwrap(),
        plane,
    };
    let mut out = Vec::new();
    apply(&breakout, &[s2], &mut out, &[]);
    assert_eq!(out.len(), 2);
}

#[test]
fn split_washer_back_occluded_does_not_suppress_front_pair() {
    let camera = Camera::named("front").unwrap();
    let toward = camera.toward;
    let (back_body, back_split) = washer_body(
        "asm.back",
        8.1,
        13.7,
        3.5,
        Pose::new(toward * -40.0, V3::Z, V3::X),
    );
    let (front_body, front_split) = washer_body(
        "asm.front",
        8.1,
        13.7,
        3.5,
        Pose::new(toward * 40.0, V3::Z, V3::X),
    );
    let wall_outline = Outline {
        vertices: vec![
            Vertex {
                x: -30.0,
                y: -30.0,
                bulge: 0.0,
            },
            Vertex {
                x: 30.0,
                y: -30.0,
                bulge: 0.0,
            },
            Vertex {
                x: 30.0,
                y: 30.0,
                bulge: 0.0,
            },
            Vertex {
                x: -30.0,
                y: 30.0,
                bulge: 0.0,
            },
        ],
    };
    let wall_pose = Pose::new(V3::default(), toward, camera.right);
    let wall = Body {
        path: "asm.wall".to_owned(),
        leaves: vec![Leaf::new(
            "asm.wall.plate".to_owned(),
            Shape::Extrude {
                outline: wall_outline,
                length: 5.0,
            },
            wall_pose,
        )],
    };
    let sight = Sight {
        bodies: &[back_body, wall, front_body],
        keep: &[true, true, true],
        camera,
        plane: None,
    };
    let mut strokes = Vec::new();
    apply(&sight, &[back_split, front_split], &mut strokes, &[]);
    assert_eq!(
        strokes.len(),
        2,
        "expected front washer 60 deg pair: {strokes:?}"
    );
    for stroke in &strokes {
        let Path2::Line(a, b) = stroke.path else {
            panic!("expected line");
        };
        let angle = (b.y - a.y).atan2(b.x - a.x).to_degrees();
        assert!(
            (angle - 60.0).abs() < 1e-4,
            "expected 60 deg slash, got {angle}"
        );
    }
}
