use std::f64::consts::TAU;

use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

use super::Clip;
use crate::camera::Camera;
use crate::flat::{P2, Path2};
use crate::section::Loop;
use crate::sight::Plane;

fn rect_loop(x0: f64, y0: f64, x1: f64, y1: f64) -> Loop {
    vec![
        (P2::new(x0, y0), 0.0),
        (P2::new(x1, y0), 0.0),
        (P2::new(x1, y1), 0.0),
        (P2::new(x0, y1), 0.0),
    ]
}

#[test]
fn unsectioned_bolt_clips_perpendicular_background_line_and_keeps_coaxial_axis() {
    let camera = Camera::named("left").unwrap();
    let bolt = Body {
        path: "asm.bolt".to_owned(),
        leaves: vec![Leaf::new(
            "asm.bolt.shank",
            Shape::Turn {
                outline: Outline::polygon(&[(0.0, 0.0), (60.0, 0.0), (60.0, 8.0), (0.0, 8.0)]),
                sweep: TAU,
            },
            Pose::new(V3::new(-260.0, 0.0, -30.0), V3::Z, V3::X),
        )],
    };
    let flange = vec![
        rect_loop(-30.0, -20.0, -9.0, 20.0),
        rect_loop(9.0, -20.0, 30.0, 20.0),
    ];
    let plane = Plane {
        at: V3::new(-260.0, 0.0, 0.0),
        toward: camera.toward,
    };
    let clip = Clip::build(
        &[bolt],
        &[true],
        &[(1, flange)],
        (Some(plane), &[]),
        &camera,
    );
    let spans = clip
        .clip_line(P2::new(-12.0, 0.0), P2::new(12.0, 0.0), 0.0)
        .expect("expected perpendicular background seam centerline to clip");
    assert_eq!(spans.len(), 2, "{spans:?}");
    assert!((spans[0].0.x + 9.0).abs() < 1e-4, "{spans:?}");
    assert!((spans[0].1.x + 8.0).abs() < 1e-4, "{spans:?}");
    assert!((spans[1].0.x - 8.0).abs() < 1e-4, "{spans:?}");
    assert!((spans[1].1.x - 9.0).abs() < 1e-4, "{spans:?}");
    assert!(
        clip.clip_line(P2::new(0.0, -40.0), P2::new(0.0, 40.0), 0.0)
            .is_none(),
        "bolt's own coaxial centerline must remain intact"
    );
}

#[test]
fn hatched_section_wall_clips_background_center_arc_and_preserves_coplanar_arc() {
    let camera = Camera::named("front").unwrap();
    let wall = vec![rect_loop(10.0, -40.0, 40.0, 40.0)];
    let plane = Plane {
        at: V3::new(0.0, -60.0, 0.0),
        toward: camera.toward,
    };
    let clip = Clip::build(&[], &[], &[(0, wall)], (Some(plane), &[]), &camera);
    let arc = Path2::Arc {
        center: P2::new(0.0, 0.0),
        radius: 30.0,
        from: 0.0,
        sweep: TAU,
    };
    let behind = clip.clip_path(&arc, 0.0);
    assert!(
        behind.iter().all(|part| {
            !(10.5..=39.5).contains(&part.at(0.5).x) || !(-39.5..=39.5).contains(&part.at(0.5).y)
        }),
        "expected arc behind hatched wall to be clipped: {behind:?}"
    );
    let total_behind: f64 = behind.iter().map(Path2::length).sum();
    assert!(total_behind < arc.length() - 10.0, "{total_behind}");
    let coplanar = clip.clip_path(&arc, 60.0);
    assert_eq!(coplanar.len(), 1, "{coplanar:?}");
    assert!((coplanar[0].length() - arc.length()).abs() < 1e-6);
}

#[test]
fn hole_inside_hatched_wall_stays_unoccluded() {
    let camera = Camera::named("front").unwrap();
    let outer = rect_loop(-30.0, -30.0, 30.0, 30.0);
    let hole = rect_loop(-15.0, -15.0, 15.0, 15.0);
    let plane = Plane {
        at: V3::new(0.0, -60.0, 0.0),
        toward: camera.toward,
    };
    let clip = Clip::build(
        &[],
        &[],
        &[(0, vec![outer, hole])],
        (Some(plane), &[]),
        &camera,
    );
    let inner_arc = Path2::Arc {
        center: P2::new(0.0, 0.0),
        radius: 10.0,
        from: 0.0,
        sweep: TAU,
    };
    let out = clip.clip_path(&inner_arc, 0.0);
    assert_eq!(out.len(), 1, "{out:?}");
    assert!((out[0].length() - inner_arc.length()).abs() < 1e-6);
}
