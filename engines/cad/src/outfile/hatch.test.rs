use std::f64::consts::FRAC_PI_4;

use super::{lined, seeds};
use crate::flat::P2;
use crate::paper::Hatch;

fn ring(low: (f64, f64), high: (f64, f64)) -> Vec<(P2, f64)> {
    let corners = [
        (low.0, low.1),
        (high.0, low.1),
        (high.0, high.1),
        (low.0, high.1),
        (low.0, low.1),
    ];
    corners.map(|(x, y)| (P2::new(x, y), 0.0)).to_vec()
}

#[test]
fn every_island_gets_one_seed_and_no_hole_does() {
    let left = ring((0.0, 0.0), (30.0, 10.0));
    let hole = ring((5.0, 2.0), (25.0, 8.0));
    let right = ring((40.0, 0.0), (60.0, 10.0));
    let made = seeds(&[left, hole, right]);
    assert_eq!(made.len(), 2);
    let (a, b) = (made[0], made[1]);
    assert!(a.x < 30.0 && !(a.x > 5.0 && a.x < 25.0 && a.y > 2.0 && a.y < 8.0));
    assert!(b.x > 40.0 && b.x < 60.0);
}

#[test]
fn lined_hatch_emits_angle_pitch_and_half_phase_shift() {
    let h = Hatch {
        loops: vec![ring((0.0, 0.0), (20.0, 20.0))],
        turn: -FRAC_PI_4,
        gap: 2.0,
        cross: false,
        phase: 0.5,
        origin: P2::default(),
    };
    let fill = lined(&h, 2.0, P2::default());
    let line = &fill.pattern.lines[0];
    assert!((line.angle - (-FRAC_PI_4)).abs() < 1e-9);
    assert!((line.offset.x.hypot(line.offset.y) - 2.0).abs() < 1e-9);
    assert!((line.base_point.x.hypot(line.base_point.y) - 1.0).abs() < 1e-9);
    assert!((fill.pattern_angle - (-2.0 * FRAC_PI_4)).abs() < 1e-9);
    assert!((fill.pattern_scale - (2.0 / 3.175)).abs() < 1e-9);
}
