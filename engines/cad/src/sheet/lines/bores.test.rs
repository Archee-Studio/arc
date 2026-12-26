use std::f64::consts::{FRAC_PI_4, TAU};

use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

use super::{super::Center, super::clip::Clip, push};
use crate::camera::Camera;
use crate::flat::{Ink, P2, Path2, Stroke};

#[test]
fn oblique_radial_vent_hole_emits_front_entry_crosshair() {
    let camera = Camera::named("front").unwrap();
    let host = Leaf::new(
        "cap.skirt",
        Shape::Turn {
            outline: Outline::polygon(&[(0.0, 12.0), (16.0, 12.0), (16.0, 16.0), (0.0, 16.0)]),
            sweep: TAU,
        },
        Pose::new(V3::default(), V3::Z, V3::X),
    );
    let dir = V3::new(FRAC_PI_4.cos(), -FRAC_PI_4.sin(), 0.0);
    let mut vent = Leaf::new(
        "cap.vent",
        Shape::Turn {
            outline: Outline::polygon(&[(0.0, 0.0), (34.0, 0.0), (34.0, 1.5), (0.0, 1.5)]),
            sweep: TAU,
        },
        Pose::new(V3::new(-17.0 * dir.x, -17.0 * dir.y, 12.0), dir, V3::Z),
    );
    vent.cut = true;
    let body = Body {
        path: "cap".to_owned(),
        leaves: vec![host, vent.clone()],
    };
    let strokes = vec![Stroke {
        ink: Ink::Outline,
        path: Path2::Line(
            P2::new(16.0 * FRAC_PI_4.cos() - 1.0, 12.0),
            P2::new(16.0 * FRAC_PI_4.cos() + 1.0, 12.0),
        ),
    }];
    let mut out = Vec::new();
    push(&body, &vent, &camera, &strokes, &Clip::empty(), &mut out);
    assert_eq!(out.len(), 1);
    let Center::Cross(at, radii) = out[0] else {
        panic!("expected cross center, got {:?}", out[0]);
    };
    assert!((at.x - 16.0 * FRAC_PI_4.cos()).abs() < 1e-4);
    assert!((at.y - 12.0).abs() < 1e-4);
    assert!((radii[0] - 1.5).abs() < 1e-6);
}
