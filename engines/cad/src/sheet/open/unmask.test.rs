use std::f64::consts::TAU;

use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

use super::{arc_dist, path_near, seg_dist, unmask};
use crate::camera::Camera;
use crate::flat::{Box2, Ink, P2, Path2, Stroke};
use crate::sheet::open::{Made, Piece, mend};
use crate::sight::Plane;

#[test]
fn path_distance_matches_line_and_arc_geometry() {
    assert!(
        (seg_dist(P2::new(5.0, 3.0), P2::new(0.0, 0.0), P2::new(10.0, 0.0)) - 3.0).abs() < 1e-9
    );
    assert!(arc_dist(P2::new(0.0, 10.0), P2::default(), 10.0, 0.0, TAU / 2.0) < 1e-9);
    assert!(
        (arc_dist(P2::new(0.0, -10.0), P2::default(), 10.0, 0.0, TAU / 2.0)
            - 10.0 * 2.0_f64.sqrt())
        .abs()
            < 1e-9
    );
    assert!(path_near(
        &Path2::Line(P2::new(0.0, 0.0), P2::new(10.0, 0.0)),
        P2::new(5.0, 0.01),
        0.02
    ));
}

#[test]
fn unmask_subtracts_right_half_hatch_and_adds_wavy_break_and_exterior() {
    let outline = Outline::polygon(&[(-15.0, 10.0), (15.0, 10.0), (15.0, 40.0), (-15.0, 40.0)]);
    let wheel = Body {
        path: "wheel".to_owned(),
        leaves: vec![Leaf::new(
            "wheel.body",
            Shape::Turn {
                outline,
                sweep: TAU,
            },
            Pose::default(),
        )],
    };
    let camera = Camera::named("front").unwrap();
    let plane = Plane {
        at: V3::default(),
        toward: camera.toward,
    };
    let corners = vec![
        P2::new(0.0, -45.0),
        P2::new(20.0, -45.0),
        P2::new(20.0, 45.0),
        P2::new(0.0, 45.0),
    ];
    let reach = Box2::around(corners.iter().copied());
    let piece = Piece::with_corners(
        Some(plane),
        corners.clone(),
        corners,
        reach,
        camera,
        Vec::new(),
        "wheel".to_owned(),
    );
    let full_hatch = vec![
        (P2::new(-15.0, 10.0), 0.0),
        (P2::new(15.0, 10.0), 0.0),
        (P2::new(15.0, 40.0), 0.0),
        (P2::new(-15.0, 40.0), 0.0),
    ];
    let plain = Made {
        strokes: vec![Stroke {
            ink: Ink::Outline,
            path: Path2::Line(P2::new(-15.0, 40.0), P2::new(15.0, 40.0)),
        }],
        cut: vec![(0, vec![full_hatch])],
        traces: Vec::new(),
        tips: Vec::new(),
    };
    let exterior = Made {
        strokes: vec![
            Stroke {
                ink: Ink::Outline,
                path: Path2::Line(P2::new(-15.0, 40.0), P2::new(15.0, 40.0)),
            },
            Stroke {
                ink: Ink::Thin,
                path: Path2::Line(P2::new(-15.0, 20.0), P2::new(15.0, 25.0)),
            },
        ],
        cut: Vec::new(),
        traces: Vec::new(),
        tips: Vec::new(),
    };
    let out = unmask(
        plain,
        &piece,
        (&[wheel], &[true]),
        (&camera, plane),
        &exterior,
        1.0,
    );
    assert_eq!(out.cut.len(), 1);
    let max_hatch_x = out.cut[0]
        .1
        .iter()
        .flatten()
        .map(|(p, _)| p.x)
        .fold(f64::MIN, f64::max);
    assert!(
        max_hatch_x < 2.0,
        "hatch leaked past break line: {max_hatch_x}"
    );
    let thin_count = out.strokes.iter().filter(|s| s.ink == Ink::Thin).count();
    assert!(
        thin_count >= 2,
        "expected slant + wavy break line, got {thin_count}"
    );
    let has_wave = out.strokes.iter().any(|s| {
        s.ink == Ink::Thin
            && matches!(&s.path, Path2::Poly(pts) if pts.iter().any(|p| p.x.abs() > 0.2))
    });
    assert!(has_wave, "expected wavy freehand break curve");
}

#[test]
fn mend_keeps_break_curve_across_hollow_cavity_behind_front_wall() {
    let outer = Outline::polygon(&[(-60.0, -40.0), (60.0, -40.0), (60.0, 40.0), (-60.0, 40.0)]);
    let cavity = Outline::polygon(&[(-48.0, -28.0), (48.0, -28.0), (48.0, 28.0), (-48.0, 28.0)]);
    let casing = Body {
        path: "casing".to_owned(),
        leaves: vec![
            Leaf::new(
                "casing.outer",
                Shape::Extrude {
                    outline: outer,
                    length: 100.0,
                },
                Pose::new(V3::new(0.0, -50.0, 0.0), V3::Y, V3::X),
            ),
            Leaf::new(
                "casing.cavity",
                Shape::Extrude {
                    outline: cavity,
                    length: 76.0,
                },
                Pose::new(V3::new(0.0, -38.0, 0.0), V3::Y, V3::X),
            )
            .hole(),
        ],
    };
    assert!(!casing.contains(V3::default()));
    let camera = Camera::named("front").unwrap();
    let plane = Plane {
        at: V3::default(),
        toward: camera.toward,
    };
    let corners = vec![
        P2::new(-75.0, -20.0),
        P2::new(75.0, -20.0),
        P2::new(75.0, 20.0),
        P2::new(-75.0, 20.0),
    ];
    let reach = Box2::around(corners.iter().copied());
    let piece = Piece::with_corners(
        Some(plane),
        corners.clone(),
        corners,
        reach,
        camera,
        Vec::new(),
        "casing".to_owned(),
    );
    let out = mend(
        Made::default(),
        &piece,
        (&[casing], &[true], &[false]),
        (&camera, plane),
        &Made::default(),
        1.0,
    );
    let top_breaks: Vec<&Vec<P2>> = out
        .strokes
        .iter()
        .filter_map(|s| match &s.path {
            Path2::Poly(pts) if s.ink == Ink::Thin && pts.iter().any(|p| p.y > 0.0) => Some(pts),
            _ => None,
        })
        .collect();
    assert_eq!(
        top_breaks.len(),
        1,
        "expected one continuous top break curve: {top_breaks:?}"
    );
    let pts = top_breaks[0];
    let min_x = pts.iter().map(|p| p.x).fold(f64::MAX, f64::min);
    let max_x = pts.iter().map(|p| p.x).fold(f64::MIN, f64::max);
    assert!(
        (-61.0..=-58.0).contains(&min_x),
        "expected break to stop at left silhouette: {min_x}"
    );
    assert!(
        (58.0..=61.0).contains(&max_x),
        "expected break to stop at right silhouette: {max_x}"
    );
    assert!(
        pts.iter().any(|p| p.x.abs() < 5.0),
        "expected break curve to span the hollow cavity center"
    );
    let bottom_breaks: Vec<&Vec<P2>> = out
        .strokes
        .iter()
        .filter_map(|s| match &s.path {
            Path2::Poly(pts) if s.ink == Ink::Thin && pts.iter().any(|p| p.y < 0.0) => Some(pts),
            _ => None,
        })
        .collect();
    assert_eq!(
        bottom_breaks.len(),
        1,
        "expected one continuous bottom break curve"
    );
}

#[test]
fn unmask_preserves_excluded_body_arc_overlapping_unmasked_solid() {
    let shaft = Body {
        path: "drive.shaft".to_owned(),
        leaves: vec![Leaf::new(
            "drive.shaft.body",
            Shape::Turn {
                outline: Outline::polygon(&[
                    (-30.0, 0.0),
                    (30.0, 0.0),
                    (30.0, 18.0),
                    (-30.0, 18.0),
                ]),
                sweep: TAU,
            },
            Pose::default(),
        )],
    };
    let ring = Body {
        path: "mid.ring".to_owned(),
        leaves: vec![Leaf::new(
            "mid.ring.rim",
            Shape::Turn {
                outline: Outline::polygon(&[
                    (-10.0, 12.0),
                    (10.0, 12.0),
                    (10.0, 32.0),
                    (-10.0, 32.0),
                ]),
                sweep: TAU,
            },
            Pose::default(),
        )],
    };
    let camera = Camera::named("front").unwrap();
    let plane = Plane {
        at: V3::default(),
        toward: camera.toward,
    };
    let corners = vec![
        P2::new(-25.0, -25.0),
        P2::new(25.0, -25.0),
        P2::new(25.0, 25.0),
        P2::new(-25.0, 25.0),
    ];
    let reach = Box2::around(corners.iter().copied());
    let piece = Piece::with_corners(
        Some(plane),
        corners.clone(),
        corners,
        reach,
        camera,
        vec!["mid.ring".to_owned()],
        "drive.shaft".to_owned(),
    );
    let throat_arc = Path2::Arc {
        center: P2::new(0.0, 0.0),
        radius: 10.0,
        from: 0.0,
        sweep: TAU / 2.0,
    };
    let shaft_line = Path2::Line(P2::new(-20.0, 0.0), P2::new(20.0, 0.0));
    let plain = Made {
        strokes: vec![
            Stroke {
                ink: Ink::Outline,
                path: throat_arc.clone(),
            },
            Stroke {
                ink: Ink::Outline,
                path: shaft_line.clone(),
            },
        ],
        cut: Vec::new(),
        traces: vec![
            ("mid.ring.rim".into(), throat_arc),
            ("drive.shaft.body".into(), shaft_line),
        ],
        tips: Vec::new(),
    };
    let out = unmask(
        plain,
        &piece,
        (&[shaft, ring], &[true, false]),
        (&camera, plane),
        &Made::default(),
        1.0,
    );
    let kept_arc = out.strokes.iter().any(|s| {
        s.ink == Ink::Outline
            && matches!(
                s.path,
                Path2::Arc { center, radius, from, sweep }
                    if center.to(P2::default()) < 1e-6
                        && (radius - 10.0).abs() < 1e-6
                        && from.abs() < 1e-6
                        && (sweep - TAU / 2.0).abs() < 1e-6
            )
    });
    assert!(kept_arc, "excluded arc was clipped: {:?}", out.strokes);
    let shaft_clipped = !out.strokes.iter().any(|s| {
        matches!(s.path, Path2::Line(a, b) if (a.x + 20.0).abs() < 1e-6 && (b.x - 20.0).abs() < 1e-6)
    });
    assert!(
        shaft_clipped,
        "unmasked shaft stroke should still be clipped"
    );
}

#[test]
fn unmask_preserves_excluded_key_seated_in_shaft_pocket() {
    let shaft = Body {
        path: "drive.shaft".to_owned(),
        leaves: vec![Leaf::new(
            "drive.shaft.body",
            Shape::Turn {
                outline: Outline::polygon(&[
                    (-30.0, 0.0),
                    (30.0, 0.0),
                    (30.0, 15.0),
                    (-30.0, 15.0),
                ]),
                sweep: TAU,
            },
            Pose::default(),
        )],
    };
    let key = Body {
        path: "drive.key_in".to_owned(),
        leaves: vec![Leaf::new(
            "drive.key_in.body",
            Shape::Extrude {
                outline: Outline::polygon(&[
                    (-12.0, -4.0),
                    (12.0, -4.0),
                    (12.0, 4.0),
                    (-12.0, 4.0),
                ]),
                length: 7.0,
            },
            Pose::new(V3::new(0.0, 0.0, 11.0), V3::Z, V3::X),
        )],
    };
    let camera = Camera::named("front").unwrap();
    let plane = Plane {
        at: V3::default(),
        toward: camera.toward,
    };
    let corners = vec![
        P2::new(-25.0, -20.0),
        P2::new(25.0, -20.0),
        P2::new(25.0, 20.0),
        P2::new(-25.0, 20.0),
    ];
    let piece = Piece::with_corners(
        Some(plane),
        corners.clone(),
        corners.clone(),
        Box2::around(corners.iter().copied()),
        camera,
        vec!["drive.key_in".to_owned()],
        "drive.shaft".to_owned(),
    );
    let key_bottom = Path2::Line(P2::new(-12.0, 11.0), P2::new(12.0, 11.0));
    let key_side = Path2::Line(P2::new(-12.0, 11.0), P2::new(-12.0, 18.0));
    let shaft_line = Path2::Line(P2::new(-25.0, 0.0), P2::new(25.0, 0.0));
    let plain = Made {
        strokes: vec![
            Stroke {
                ink: Ink::Outline,
                path: key_bottom.clone(),
            },
            Stroke {
                ink: Ink::Outline,
                path: key_side.clone(),
            },
            Stroke {
                ink: Ink::Outline,
                path: shaft_line.clone(),
            },
        ],
        cut: Vec::new(),
        traces: vec![
            ("drive.key_in.body".into(), key_bottom.clone()),
            ("drive.shaft.body".into(), key_bottom.clone()),
            ("drive.key_in.body".into(), key_side.clone()),
            ("drive.shaft.body".into(), shaft_line),
        ],
        tips: Vec::new(),
    };
    let out = unmask(
        plain,
        &piece,
        (&[shaft, key], &[true, false]),
        (&camera, plane),
        &Made::default(),
        1.0,
    );
    assert!(
        out.strokes.iter().any(|s| s.path == key_bottom),
        "excluded key bottom edge was clipped"
    );
    assert!(
        out.strokes.iter().any(|s| s.path == key_side),
        "excluded key side edge was clipped"
    );
    assert!(
        !out.strokes.iter().any(|s| matches!(s.path, Path2::Line(a, b) if (a.x + 25.0).abs() < 1e-6 && (b.x - 25.0).abs() < 1e-6)),
        "unmasked shaft stroke should still be clipped"
    );
}

#[test]
fn an_uncut_part_is_known_only_inside_its_own_patch() {
    let outline = Outline::polygon(&[(-15.0, 10.0), (15.0, 10.0), (15.0, 40.0), (-15.0, 40.0)]);
    let wheel = Body {
        path: "wheel".to_owned(),
        leaves: vec![Leaf::new(
            "wheel.body",
            Shape::Turn {
                outline,
                sweep: TAU,
            },
            Pose::default(),
        )],
    };
    let camera = Camera::named("front").unwrap();
    let plane = Plane {
        at: V3::default(),
        toward: camera.toward,
    };
    let corners = vec![
        P2::new(0.0, -45.0),
        P2::new(20.0, -45.0),
        P2::new(20.0, 45.0),
        P2::new(0.0, 45.0),
    ];
    let reach = Box2::around(corners.iter().copied());
    let piece = Piece::with_corners(
        Some(plane),
        corners.clone(),
        corners,
        reach,
        camera,
        Vec::new(),
        "wheel".to_owned(),
    );
    let long = Path2::Line(P2::new(-40.0, 25.0), P2::new(40.0, 25.0));
    let made = |name: &str| Made {
        strokes: vec![Stroke {
            ink: Ink::Outline,
            path: long.clone(),
        }],
        cut: Vec::new(),
        traces: vec![(name.into(), long.clone())],
        tips: Vec::new(),
    };
    let out = unmask(
        made("inner"),
        &piece,
        (&[wheel], &[true]),
        (&camera, plane),
        &made("wheel"),
        1.0,
    );
    let reach = |name: &str| -> f64 {
        let own = out
            .traces
            .iter()
            .filter(|(owner, _)| owner.as_ref() == name);
        own.map(|(_, path)| path.length()).sum()
    };
    assert!(reach("wheel") > 1.0, "{}", reach("wheel"));
    assert!(reach("wheel") < 79.0, "{}", reach("wheel"));
    assert!((reach("wheel") + reach("inner") - 80.0).abs() < 0.5);
}
