use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3, Vertex};

use super::{Plane, Scene, listed, see};
use crate::camera::Camera;
use crate::flat::{Ink, P2, Path2, Stroke};

fn top_camera() -> Camera {
    Camera {
        right: V3::X,
        up: V3::Y,
        toward: V3::Z,
    }
}

fn block(path: &str, x: (f64, f64), y: (f64, f64), z: (f64, f64)) -> Leaf {
    let outline = Outline::polygon(&[(y.0, z.0), (y.1, z.0), (y.1, z.1), (y.0, z.1)]);
    let shape = Shape::Extrude {
        outline,
        length: x.1 - x.0,
    };
    Leaf::new(path, shape, Pose::shift(V3::new(x.0, 0.0, 0.0)))
}

fn top_strokes(body: &Body, plane: Option<Plane>) -> Vec<Stroke> {
    see(&Scene {
        bodies: std::slice::from_ref(body),
        whole: &[false],
        camera: top_camera(),
        plane,
        hidden: false,
        bores: false,
        only_cut: false,
        plain: &[],
        rooms: &[],
        ribs: &[],
    })
    .strokes
}

fn has_vertical_line(strokes: &[Stroke], x: f64) -> bool {
    strokes.iter().any(|stroke| {
        stroke.ink == Ink::Outline
            && matches!(
                stroke.path,
                Path2::Line(a, b)
                    if (a.x - x).abs() < 0.05
                        && (b.x - x).abs() < 0.05
                        && (a.y - b.y).abs() > 1.0
            )
    })
}

#[test]
fn rooms_match_exact_dot_and_hash_prefixes() {
    let rooms = vec!["rig.lug".to_owned()];
    assert!(listed(&rooms, "rig.lug"));
    assert!(listed(&rooms, "rig.lug.eye"));
    assert!(listed(&rooms, "rig.lug#1"));
    assert!(listed(&rooms, "rig.lug#2.eye"));
    assert!(!listed(&rooms, "rig.lug2"));
    assert!(!listed(&rooms, "rig.lug_pin"));
}

#[test]
fn flush_blocks_hide_coplanar_seam() {
    let body = Body {
        path: "part".to_owned(),
        leaves: vec![
            block("part.a", (0.0, 10.0), (0.0, 20.0), (-10.0, 0.0)),
            block("part.b", (10.0, 20.0), (0.0, 20.0), (-10.0, 0.0)),
        ],
    };
    let strokes = top_strokes(&body, None);
    assert!(!has_vertical_line(&strokes, 10.0));
    assert!(has_vertical_line(&strokes, 0.0));
    assert!(has_vertical_line(&strokes, 20.0));
}

#[test]
fn stepped_blocks_keep_step_edge() {
    let body = Body {
        path: "part".to_owned(),
        leaves: vec![
            block("part.a", (0.0, 10.0), (0.0, 20.0), (-10.0, 0.0)),
            block("part.b", (10.0, 20.0), (0.0, 20.0), (-10.0, -0.5)),
        ],
    };
    let strokes = top_strokes(&body, None);
    assert!(has_vertical_line(&strokes, 10.0));
    assert!(has_vertical_line(&strokes, 0.0));
    assert!(has_vertical_line(&strokes, 20.0));
}

#[test]
fn hole_in_flush_face_keeps_circle() {
    let hole = Leaf::new(
        "part.hole",
        Shape::Extrude {
            outline: Outline::circle(0.0, 0.0, 3.0),
            length: 10.0,
        },
        Pose::new(V3::new(10.0, 10.0, -10.0), V3::Z, V3::X),
    )
    .hole();
    let body = Body {
        path: "part".to_owned(),
        leaves: vec![
            block("part.a", (0.0, 10.0), (0.0, 20.0), (-10.0, 0.0)),
            block("part.b", (10.0, 20.0), (0.0, 20.0), (-10.0, 0.0)),
            hole,
        ],
    };
    let strokes = top_strokes(&body, None);
    assert!(!has_vertical_line(&strokes, 10.0));
    let has_circle = strokes.iter().any(|stroke| {
        stroke.ink == Ink::Outline
            && matches!(
                stroke.path,
                Path2::Arc { center, radius, .. }
                    if center.to(P2::new(10.0, 10.0)) < 0.05 && (radius - 3.0).abs() < 0.05
            )
    });
    assert!(has_circle);
}

#[test]
fn flush_semicircular_boss_hides_silhouette_on_split_face() {
    let boss = Leaf::new(
        "casing.one",
        Shape::Extrude {
            outline: Outline {
                vertices: vec![
                    Vertex {
                        x: 12.0,
                        y: 0.0,
                        bulge: 0.0,
                    },
                    Vertex {
                        x: -12.0,
                        y: 0.0,
                        bulge: 1.0,
                    },
                ],
            },
            length: 20.0,
        },
        Pose::new(V3::new(0.0, 20.0, 0.0), -V3::Y, V3::X),
    );
    let body = Body {
        path: "casing".to_owned(),
        leaves: vec![
            block("casing.rim", (-30.0, 30.0), (0.0, 20.0), (-8.0, 0.0)),
            boss,
        ],
    };
    let plane = Some(Plane {
        at: V3::default(),
        toward: V3::Z,
    });
    let strokes = top_strokes(&body, plane);
    assert!(!has_vertical_line(&strokes, -12.0));
    assert!(!has_vertical_line(&strokes, 12.0));
    assert!(has_vertical_line(&strokes, -30.0));
    assert!(has_vertical_line(&strokes, 30.0));
}
