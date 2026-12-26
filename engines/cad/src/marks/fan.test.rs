use arc_solid::V3;

use super::seat;
use crate::camera::Camera;
use crate::flat::P2;
use crate::marks::{Frame, Size};
use crate::paper::Item;

#[test]
fn shallow_angle_clears_corner_and_nearby_fillet() {
    let front = Camera::named("front").unwrap();
    let frame = Frame {
        camera: front,
        scale: 1.0,
        turn: 0.0,
    };
    let rad = 7.0_f64.to_radians();
    let size = Size::Angle {
        center: V3::new(0.0, 0.0, 0.0),
        arms: (V3::new(1.0, 0.0, 0.0), V3::new(rad.cos(), 0.0, rad.sin())),
        starts: (0.0, 0.0),
        label: "7\u{b0}".to_owned(),
    };
    let taken = [P2::new(16.0, 1.0)];
    let Some(Item::Angle(angle)) = seat(&frame, &size, &taken) else {
        panic!("expected angle item");
    };
    assert!(angle.r >= 12.0);
    assert!((angle.r - 16.0).abs() > 1.0);
}
