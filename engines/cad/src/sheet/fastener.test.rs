use std::f64::consts::TAU;
use std::sync::Arc;

use arc_design::{Node, Piece};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3, Vertex};

use super::crown::{MID_RADIUS_FACTOR, align_view, bevel_top, dip, free_end};
use super::{End, Hex, Sight, read};
use crate::camera::Camera;
use crate::flat::{Ink, P2, Path2, Stroke};

fn hex_outline(across: f64) -> Outline {
    let a = across / 2.0;
    let c = a / 30.0_f64.to_radians().cos();
    Outline {
        vertices: vec![
            Vertex {
                x: c,
                y: 0.0,
                bulge: 0.0,
            },
            Vertex {
                x: c / 2.0,
                y: a,
                bulge: 0.0,
            },
            Vertex {
                x: -c / 2.0,
                y: a,
                bulge: 0.0,
            },
            Vertex {
                x: -c,
                y: 0.0,
                bulge: 0.0,
            },
            Vertex {
                x: -c / 2.0,
                y: -a,
                bulge: 0.0,
            },
            Vertex {
                x: c / 2.0,
                y: -a,
                bulge: 0.0,
            },
        ],
    }
}

#[derive(Clone, Copy)]
enum Ends {
    Single,
    Both,
}

fn hex_prism(across: f64, pose: Pose, ends: Ends) -> Hex {
    let corners = hex_outline(across).edges().map(|e| e.a).collect();
    Hex {
        path: "bolt.head".to_owned(),
        pose,
        length: 10.0,
        across,
        corners,
        both: matches!(ends, Ends::Both),
        both_explicit: true,
        hinted: true,
    }
}

fn assert_tangent_crowns(strokes: &[Stroke], x_edge: f64, y_limit: f64) {
    for stroke in strokes {
        assert_eq!(stroke.ink, Ink::Outline);
        let Path2::Arc {
            center,
            radius,
            sweep,
            ..
        } = stroke.path
        else {
            panic!("expected crown arc stroke, got {:?}", stroke.path);
        };
        assert!(radius.is_finite() && radius > 0.0);
        assert!(sweep.is_finite() && sweep > 0.0 && sweep < std::f64::consts::PI);
        let crest = stroke.path.at(0.5);
        assert!((crest.x - x_edge).abs() < 1e-6);
        assert!((center.y - crest.y).abs() < 1e-6);
        assert!(((center.x - x_edge).abs() - radius).abs() < 1e-6);
        let a = stroke.path.at(0.0);
        let b = stroke.path.at(1.0);
        assert!(a.y.abs() <= y_limit + 0.01 && b.y.abs() <= y_limit + 0.01);
        assert!((a.x - b.x).abs() < 1e-6);
    }
}

fn assert_thirty_deg_bevels(bevels: &[&Stroke], x_edge: f64, x_seam: f64, max_c: f64) {
    assert_eq!(bevels.len(), 2);
    let expected_dip = (x_seam - x_edge).abs();
    let expected_run = expected_dip * 3.0_f64.sqrt();
    for stroke in bevels {
        assert_eq!(stroke.ink, Ink::Outline);
        let Path2::Line(a, b) = stroke.path else {
            panic!("expected bevel line");
        };
        assert!((a.x - x_edge).abs() < 1e-6);
        assert!((b.x - x_seam).abs() < 1e-6);
        assert!((b.y.abs() - max_c).abs() < 1e-6);
        let run = (b.y.abs() - a.y.abs()).abs();
        assert!((run - expected_run).abs() < 1e-5, "{run} vs {expected_run}");
    }
}

#[test]
fn end_on_inferred_hex_washer_and_socket_emit_concentric_circles() {
    let down = Pose::new(V3::default(), -V3::Z, V3::X);
    let mut head = Node::told("head", "bolt.head".to_owned(), vec![]);
    head.pieces.push(Piece {
        shape: Shape::Extrude {
            outline: hex_outline(13.0),
            length: 5.3,
        },
        pose: down,
        cut: false,
        trims: Vec::new(),
    });
    let hexes = read(&head);
    assert_eq!(hexes.len(), 1);

    let v = |x: f64, y: f64| Vertex { x, y, bulge: 0.0 };
    let washer_shape = Shape::Turn {
        outline: Outline {
            vertices: vec![v(0.0, 4.2), v(1.6, 4.2), v(1.6, 8.0), v(0.0, 8.0)],
        },
        sweep: TAU,
    };
    let washer = Body {
        path: "bolt.washer".to_owned(),
        leaves: vec![Leaf::new(
            "bolt.washer.ring",
            washer_shape,
            Pose::new(V3::new(0.0, 0.0, -5.3), -V3::Z, V3::X),
        )],
    };
    let cap_shape = Shape::Turn {
        outline: Outline {
            vertices: vec![
                v(0.0, 0.0),
                v(0.0, 6.1),
                v(0.4, 6.5),
                v(8.0, 6.5),
                v(8.0, 0.0),
            ],
        },
        sweep: TAU,
    };
    let socket = Body {
        path: "cap_screw".to_owned(),
        leaves: vec![
            Leaf::new(
                "cap_screw.cap",
                cap_shape,
                Pose::new(V3::new(40.0, 0.0, 0.0), -V3::Z, V3::X),
            ),
            Leaf::new(
                "cap_screw.recess",
                Shape::Extrude {
                    outline: hex_outline(6.0),
                    length: 4.0,
                },
                Pose::new(V3::new(40.0, 0.0, 0.0), -V3::Z, V3::X),
            )
            .hole(),
        ],
    };
    let top = Camera::named("top").unwrap();
    let bodies = [washer, socket];
    let sight = Sight {
        bodies: &bodies,
        keep: &[false, false],
        camera: top,
        plane: None,
    };
    let strokes = sight.seen(&hexes);
    let arcs: Vec<(Ink, f64, f64)> = strokes
        .iter()
        .filter_map(|s| match s.path {
            Path2::Arc { center, radius, .. } => Some((s.ink, center.x, radius)),
            _ => None,
        })
        .collect();
    assert!(
        arcs.iter()
            .any(|(i, x, r)| *i == Ink::Thin && x.abs() < 1e-6 && (*r - 13.0 * 0.485).abs() < 1e-3)
    );
    assert!(
        arcs.iter()
            .any(|(i, x, r)| *i == Ink::Outline && x.abs() < 1e-6 && (*r - 8.0).abs() < 1e-3)
    );
    assert!(arcs.iter().any(|(i, x, r)| *i == Ink::Outline
        && (*x - 40.0).abs() < 1e-6
        && (*r - 6.5).abs() < 1e-3));
    assert!(
        arcs.iter().any(|(i, x, r)| *i == Ink::Thin
            && (*x - 40.0).abs() < 1e-6
            && (*r - 6.1).abs() < 1e-3)
    );
}

#[test]
fn elevation_hex_respects_orientation_and_emits_tangent_crown_arcs() {
    let Some(camera) = Camera::named("front") else {
        return;
    };
    let sight = Sight {
        bodies: &[],
        keep: &[],
        camera,
        plane: None,
    };
    let across = 24.0;
    let d = dip(across, 10.0).unwrap();
    let flat_strokes = sight.seen(&[hex_prism(across, Pose::default(), Ends::Single)]);
    assert_eq!(flat_strokes.len(), 2);
    assert_tangent_crowns(&flat_strokes, 0.0, across / 2.0);
    let seam_a = flat_strokes[0].path.at(0.0);
    let seam_b = flat_strokes[1].path.at(1.0);
    assert!(
        seam_a.to(seam_b) < 1e-6
            || flat_strokes[0]
                .path
                .at(1.0)
                .to(flat_strokes[1].path.at(0.0))
                < 1e-6
    );

    let rot = 30.0_f64.to_radians();
    let turned = Pose::new(V3::default(), V3::X, V3::new(0.0, rot.cos(), rot.sin()));
    let corner_strokes = sight.seen(&[hex_prism(across, turned, Ends::Single)]);
    let arcs: Vec<Stroke> = corner_strokes
        .iter()
        .filter(|s| matches!(s.path, Path2::Arc { .. }))
        .cloned()
        .collect();
    let bevels: Vec<&Stroke> = corner_strokes
        .iter()
        .filter(|s| matches!(s.path, Path2::Line(..)))
        .collect();
    assert_eq!(arcs.len(), 3);
    let max_c = (across / 2.0) / 30.0_f64.to_radians().cos();
    assert_tangent_crowns(&arcs, 0.0, max_c);
    assert_thirty_deg_bevels(&bevels, 0.0, d, max_c);
    let mid_radius = arcs
        .iter()
        .filter_map(|s| match s.path {
            Path2::Arc { radius, .. } => Some(radius),
            _ => None,
        })
        .fold(0.0_f64, f64::max);
    assert!((mid_radius - across * MID_RADIUS_FACTOR).abs() < 1e-4);

    let nut_flat = sight.seen(&[hex_prism(across, Pose::default(), Ends::Both)]);
    assert_eq!(nut_flat.len(), 4);
    assert_tangent_crowns(&nut_flat[..2], 0.0, across / 2.0);
    assert_tangent_crowns(&nut_flat[2..], 10.0, across / 2.0);

    let nut_corner = sight.seen(&[hex_prism(across, turned, Ends::Both)]);
    let nut_arcs: Vec<Stroke> = nut_corner
        .iter()
        .filter(|s| matches!(s.path, Path2::Arc { .. }))
        .cloned()
        .collect();
    let nut_bevels: Vec<&Stroke> = nut_corner
        .iter()
        .filter(|s| matches!(s.path, Path2::Line(..)))
        .collect();
    assert_eq!(nut_arcs.len(), 6);
    assert_eq!(nut_bevels.len(), 4);
    assert_tangent_crowns(&nut_arcs[..3], 0.0, max_c);
    assert_tangent_crowns(&nut_arcs[3..], 10.0, max_c);
    assert_thirty_deg_bevels(&nut_bevels[..2], 0.0, d, max_c);
    assert_thirty_deg_bevels(&nut_bevels[2..], 10.0, 10.0 - d, max_c);
}

#[test]
fn hex_chamfer_clips_square_corners_and_aligns_to_three_faces() {
    let across = 18.0;
    let len = 7.5;
    let d = dip(across, len).unwrap();
    let max_c = (across / 2.0) / 30.0_f64.to_radians().cos();
    let s_top = bevel_top(across, max_c, d).unwrap();

    for (pose, view) in [
        (Pose::default(), "front"),
        (Pose::new(V3::default(), V3::Y, V3::X), "left"),
        (Pose::new(V3::default(), -V3::Z, V3::X), "left"),
    ] {
        let camera = Camera::named(view).unwrap();
        let body = Body {
            path: "asm.bolt".to_owned(),
            leaves: vec![Leaf::new(
                "bolt.head",
                Shape::Extrude {
                    outline: hex_outline(across),
                    length: len,
                },
                pose,
            )],
        };
        let hex = Hex {
            length: len,
            ..hex_prism(across, pose, Ends::Single)
        };
        let (bodies, hexes) = align_view(&[body], &[hex], &camera).unwrap();
        let sight = Sight {
            bodies: &bodies,
            keep: &[true],
            camera,
            plane: None,
        };
        let arcs = sight
            .seen(&hexes)
            .into_iter()
            .filter(|s| matches!(s.path, Path2::Arc { .. }))
            .count();
        assert_eq!(arcs, 3, "expected 3 faces for {view}");
    }

    let rot = 30.0_f64.to_radians();
    let turned = Pose::new(V3::default(), V3::X, V3::new(0.0, rot.cos(), rot.sin()));
    let body = Body {
        path: "asm.bolt".to_owned(),
        leaves: vec![Leaf::new(
            "bolt.head",
            Shape::Extrude {
                outline: hex_outline(across),
                length: len,
            },
            turned,
        )],
    };
    let hex = Hex {
        length: len,
        ..hex_prism(across, turned, Ends::Single)
    };
    let camera = Camera::named("front").unwrap();
    let owner: Arc<str> = "asm.bolt".into();
    let raw_lines = [
        Path2::Line(P2::new(0.0, -max_c), P2::new(0.0, max_c)),
        Path2::Line(P2::new(0.0, -max_c), P2::new(len, -max_c)),
        Path2::Line(P2::new(0.0, max_c), P2::new(len, max_c)),
        Path2::Line(P2::new(0.0, -max_c * 0.5), P2::new(len, -max_c * 0.5)),
        Path2::Line(P2::new(0.0, max_c * 0.5), P2::new(len, max_c * 0.5)),
        Path2::Line(P2::new(len, -max_c), P2::new(len, max_c)),
    ];
    let mut strokes: Vec<Stroke> = raw_lines
        .iter()
        .cloned()
        .map(|path| Stroke {
            ink: Ink::Outline,
            path,
        })
        .collect();
    let traces: Vec<(Arc<str>, Path2)> = raw_lines
        .into_iter()
        .map(|path| (Arc::clone(&owner), path))
        .collect();
    let sight = Sight {
        bodies: &[body],
        keep: &[true],
        camera,
        plane: None,
    };
    sight.apply(&[hex], &mut strokes, &traces);
    for stroke in &strokes {
        if let Path2::Line(a, b) = stroke.path {
            for p in [a, b] {
                assert!(
                    !(p.x.abs() < 1e-4 && p.y.abs() > s_top + 1e-4),
                    "square corner ear leaked at {p:?}"
                );
            }
            if (a.y - b.y).abs() < 1e-4 && a.y.abs() <= max_c + 1e-4 {
                assert!(
                    a.x.min(b.x) >= d - 1e-4,
                    "vertical line entered chamfer zone: {a:?}..{b:?}"
                );
            }
        }
    }
}

#[test]
fn flanged_plug_chamfers_free_finish_end_and_keeps_flange_face_flat() {
    let across = 24.0;
    let len = 9.0;
    let d = dip(across, len).unwrap();
    let max_c = (across / 2.0) / 30.0_f64.to_radians().cos();
    let s_top = bevel_top(across, max_c, d).unwrap();
    let rot = 30.0_f64.to_radians();
    let head_pose = Pose::new(
        V3::new(4.0, 0.0, 0.0),
        V3::X,
        V3::new(0.0, rot.cos(), rot.sin()),
    );
    let v = |x: f64, y: f64| Vertex { x, y, bulge: 0.0 };
    let flange = Leaf::new(
        "plug.flange",
        Shape::Turn {
            outline: Outline {
                vertices: vec![v(0.0, 0.0), v(4.0, 0.0), v(4.0, 16.0), v(0.0, 16.0)],
            },
            sweep: TAU,
        },
        Pose::default(),
    );
    let head = Leaf::new(
        "plug.head",
        Shape::Extrude {
            outline: hex_outline(across),
            length: len,
        },
        head_pose,
    );
    let plug = Body {
        path: "asm.plug".to_owned(),
        leaves: vec![flange, head],
    };
    let hex = Hex {
        path: "plug.head".to_owned(),
        pose: head_pose,
        length: len,
        across,
        corners: hex_outline(across).edges().map(|e| e.a).collect(),
        both: false,
        both_explicit: true,
        hinted: true,
    };
    assert_eq!(free_end(std::slice::from_ref(&plug), &hex), End::Finish);

    let camera = Camera::named("front").unwrap();
    let owner: Arc<str> = "asm.plug".into();
    let raw_lines = [
        Path2::Line(P2::new(4.0, -max_c), P2::new(4.0, max_c)),
        Path2::Line(P2::new(4.0, -max_c), P2::new(13.0, -max_c)),
        Path2::Line(P2::new(4.0, max_c), P2::new(13.0, max_c)),
        Path2::Line(P2::new(4.0, -max_c * 0.5), P2::new(13.0, -max_c * 0.5)),
        Path2::Line(P2::new(4.0, max_c * 0.5), P2::new(13.0, max_c * 0.5)),
        Path2::Line(P2::new(13.0, -max_c), P2::new(13.0, max_c)),
    ];
    let mut strokes: Vec<Stroke> = raw_lines
        .iter()
        .cloned()
        .map(|path| Stroke {
            ink: Ink::Outline,
            path,
        })
        .collect();
    let traces: Vec<(Arc<str>, Path2)> = raw_lines
        .into_iter()
        .map(|path| (Arc::clone(&owner), path))
        .collect();
    let bodies = [plug];
    let sight = Sight {
        bodies: &bodies,
        keep: &[true],
        camera,
        plane: None,
    };
    sight.apply(std::slice::from_ref(&hex), &mut strokes, &traces);
    let arcs: Vec<Stroke> = strokes
        .iter()
        .filter(|s| matches!(s.path, Path2::Arc { .. }))
        .cloned()
        .collect();
    let bevels: Vec<&Stroke> = strokes
        .iter()
        .filter(|s| {
            matches!(s.path, Path2::Line(a, b) if (a.x - b.x).abs() > 1e-4 && (a.y - b.y).abs() > 1e-4)
        })
        .collect();
    assert_eq!(arcs.len(), 3);
    assert_tangent_crowns(&arcs, 13.0, max_c);
    assert_thirty_deg_bevels(&bevels, 13.0, 13.0 - d, max_c);
    for stroke in &strokes {
        if let Path2::Line(a, b) = stroke.path {
            for p in [a, b] {
                assert!(
                    !((p.x - 13.0).abs() < 1e-4 && p.y.abs() > s_top + 1e-4),
                    "free end corner leaked at {p:?}"
                );
            }
            if (a.y - b.y).abs() < 1e-4 && a.y.abs() <= max_c + 1e-4 {
                assert!(
                    a.x.min(b.x) <= 4.0 + 1e-4,
                    "flange side line was trimmed: {a:?}..{b:?}"
                );
                assert!(
                    a.x.max(b.x) <= 13.0 - d + 1e-4,
                    "free end line entered chamfer zone: {a:?}..{b:?}"
                );
            }
        }
    }
    assert!(strokes.iter().any(|s| matches!(
        s.path,
        Path2::Line(a, b)
            if (a.x - 4.0).abs() < 1e-4
                && (b.x - 4.0).abs() < 1e-4
                && (a.y.abs() - max_c).abs() < 1e-4
                && (b.y.abs() - max_c).abs() < 1e-4
    )));

    let right_sight = Sight {
        bodies: &bodies,
        keep: &[true],
        camera: Camera::named("right").unwrap(),
        plane: None,
    };
    let right_strokes = right_sight.seen(std::slice::from_ref(&hex));
    assert!(right_strokes.iter().any(|s| s.ink == Ink::Thin
        && matches!(s.path, Path2::Arc { radius, .. } if (radius - across * 0.485).abs() < 1e-3)));

    let left_sight = Sight {
        bodies: &bodies,
        keep: &[true],
        camera: Camera::named("left").unwrap(),
        plane: None,
    };
    let left_strokes = left_sight.seen(&[hex]);
    assert!(!left_strokes.iter().any(|s| s.ink == Ink::Thin
        && matches!(s.path, Path2::Arc { radius, .. } if (radius - across * 0.485).abs() < 1e-3)));

    let bolt = Body {
        path: "asm.bolt".to_owned(),
        leaves: vec![
            Leaf::new(
                "bolt.head",
                Shape::Extrude {
                    outline: hex_outline(across),
                    length: len,
                },
                Pose::default(),
            ),
            Leaf::new(
                "bolt.shank",
                Shape::Turn {
                    outline: Outline {
                        vertices: vec![
                            v(len, 0.0),
                            v(len + 30.0, 0.0),
                            v(len + 30.0, 8.0),
                            v(len, 8.0),
                        ],
                    },
                    sweep: TAU,
                },
                Pose::default(),
            ),
        ],
    };
    let bolt_hex = Hex {
        path: "bolt.head".to_owned(),
        pose: Pose::default(),
        length: len,
        across,
        corners: hex_outline(across).edges().map(|e| e.a).collect(),
        both: false,
        both_explicit: true,
        hinted: true,
    };
    assert_eq!(free_end(&[bolt], &bolt_hex), End::Start);
}
