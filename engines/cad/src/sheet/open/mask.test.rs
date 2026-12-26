use std::f64::consts::TAU;

use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

use super::{covers, silhouettes, subtract};
use crate::camera::Camera;
use crate::flat::P2;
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

fn loop_area(ring: &Loop) -> f64 {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|((a, _), (b, _))| a.x.mul_add(b.y, -(a.y * b.x)) * 0.5)
        .sum::<f64>()
        .abs()
}

#[test]
fn taper_pin_silhouette_punches_exact_hole_in_cut_loop() {
    let outline = Outline::polygon(&[(0.0, 0.0), (40.0, 0.0), (40.0, 4.0), (0.0, 4.8)]);
    let pin = Body {
        path: "pin".to_owned(),
        leaves: vec![Leaf::new(
            "pin.body",
            Shape::Turn {
                outline,
                sweep: TAU,
            },
            Pose::new(V3::new(0.0, 0.0, -20.0), V3::Z, V3::X),
        )],
    };
    let camera = Camera::named("front").unwrap();
    let plane = Plane {
        at: V3::default(),
        toward: camera.toward,
    };
    let masks = silhouettes(&[pin], &[true], None, plane, &camera);
    assert_eq!(masks.len(), 1);
    assert!(covers(&masks, P2::new(0.0, 0.0)));
    assert!(!covers(&masks, P2::new(10.0, 0.0)));
    let flange = vec![rect_loop(-20.0, -10.0, 20.0, 10.0)];
    let out = subtract(&flange, &masks);
    let net: f64 = out.iter().map(loop_area).sum();
    let expected_flange = 40.0 * 20.0;
    let expected_pin_band = 20.0 * (4.2 + 4.6);
    assert_eq!(out.len(), 2, "{out:?}");
    assert!(
        (net - (expected_flange - expected_pin_band)).abs() < 1.0,
        "expected split flange around pin, got sum={net}, expected={}",
        expected_flange - expected_pin_band
    );
}

#[test]
fn bolt_inside_housing_loop_creates_inner_hole() {
    let flange = vec![rect_loop(-30.0, -20.0, 30.0, 20.0)];
    let shank = vec![
        P2::new(-5.0, -10.0),
        P2::new(5.0, -10.0),
        P2::new(5.0, 10.0),
        P2::new(-5.0, 10.0),
    ];
    let out = subtract(&flange, &[shank]);
    assert_eq!(out.len(), 2, "{out:?}");
    let mut areas: Vec<f64> = out.iter().map(loop_area).collect();
    areas.sort_by(f64::total_cmp);
    assert!((areas[0] - 200.0).abs() < 0.5, "{areas:?}");
    assert!((areas[1] - 2400.0).abs() < 0.5, "{areas:?}");
}

#[test]
fn exact_fit_hole_and_mask_keep_no_extra_hatch_inside_bolt() {
    let left = rect_loop(-20.0, -10.0, -5.0, 10.0);
    let right = rect_loop(5.0, -10.0, 20.0, 10.0);
    let shank = vec![
        P2::new(-5.0, -10.0),
        P2::new(5.0, -10.0),
        P2::new(5.0, 10.0),
        P2::new(-5.0, 10.0),
    ];
    let out = subtract(&[left, right], &[shank]);
    assert_eq!(out.len(), 2, "{out:?}");
}
