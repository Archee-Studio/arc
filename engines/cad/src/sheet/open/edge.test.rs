use std::f64::consts::TAU;

use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

use super::{AMP_PAPER_MAX, shape, wave_edge};
use crate::camera::Camera;
use crate::flat::{P2, Path2};

fn cylinder_body(path: &str, r: f64, len: f64, pose: Pose) -> Body {
    let outline = Outline::polygon(&[
        (-len / 2.0, 0.0),
        (len / 2.0, 0.0),
        (len / 2.0, r),
        (-len / 2.0, r),
    ]);
    Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(
            path,
            Shape::Turn {
                outline,
                sweep: TAU,
            },
            pose,
        )],
    }
}

fn max_off(path: &Path2, a: P2, b: P2) -> f64 {
    let dir = a.way(b);
    let left = dir.left();
    match path {
        Path2::Poly(pts) => pts
            .iter()
            .map(|p| P2::new(p.x - a.x, p.y - a.y).dot(left).abs())
            .fold(0.0, f64::max),
        _ => 0.0,
    }
}

fn max_turn_angle(pts: &[P2]) -> f64 {
    pts.windows(3)
        .map(|triple| match triple {
            [p0, p1, p2] => p0
                .way(*p1)
                .dot(p1.way(*p2))
                .clamp(-1.0, 1.0)
                .acos()
                .to_degrees(),
            _ => 0.0,
        })
        .fold(0.0, f64::max)
}

#[test]
fn half_section_keeps_symmetry_axis_straight_and_omits_break_line() {
    let body = cylinder_body("cap", 20.0, 50.0, Pose::new(V3::default(), V3::Z, V3::X));
    let camera = Camera::named("front").unwrap();
    let corners = [
        P2::new(0.0, -30.0),
        P2::new(25.0, -30.0),
        P2::new(25.0, 30.0),
        P2::new(0.0, 30.0),
    ];
    let solid = |p: P2| p.x.abs() <= 20.0 && p.y.abs() <= 25.0;
    let shaped = shape(&corners, "cap", &[body], &camera, &solid, 1.0);
    assert!(shaped.breaks.is_empty(), "{:?}", shaped.breaks);
    assert_eq!(shaped.ring, corners);
}

#[test]
fn end_view_half_section_keeps_diametral_axis_straight() {
    let body = cylinder_body("gear", 30.0, 20.0, Pose::new(V3::default(), V3::Y, V3::X));
    let camera = Camera::named("front").unwrap();
    let corners = [
        P2::new(-35.0, 0.0),
        P2::new(35.0, 0.0),
        P2::new(35.0, 35.0),
        P2::new(-35.0, 35.0),
    ];
    let solid = |p: P2| p.to(P2::default()) <= 30.0;
    let shaped = shape(&corners, "gear", &[body], &camera, &solid, 1.0);
    assert!(shaped.breaks.is_empty(), "{:?}", shaped.breaks);
    assert_eq!(shaped.ring, corners);
}

#[test]
fn partial_break_keeps_axis_straight_and_waves_interior_cut() {
    let body = cylinder_body("cap", 20.0, 50.0, Pose::new(V3::default(), V3::Z, V3::X));
    let camera = Camera::named("front").unwrap();
    let corners = [
        P2::new(0.0, -30.0),
        P2::new(25.0, -30.0),
        P2::new(25.0, 5.0),
        P2::new(0.0, 5.0),
    ];
    let solid = |p: P2| p.x.abs() <= 20.0 && p.y.abs() <= 25.0;
    let shaped = shape(&corners, "cap", &[body], &camera, &solid, 1.0);
    assert_eq!(shaped.breaks.len(), 1);
    let wave = max_off(&shaped.breaks[0], P2::new(25.0, 5.0), P2::new(0.0, 5.0));
    assert!(wave > 0.2, "expected wavy interior break edge, got {wave}");
    let Path2::Poly(pts) = &shaped.breaks[0] else {
        panic!("expected poly");
    };
    let start = pts.first().copied().unwrap();
    let end = pts.last().copied().unwrap();
    assert!(
        (start.x - 20.0).abs() < 0.01 && (start.y - 5.0).abs() < 0.01,
        "break start did not snap to solid boundary: {start:?}"
    );
    assert!(
        end.x.abs() < 0.01 && (end.y - 5.0).abs() < 0.01,
        "break end missed axis: {end:?}"
    );
    let axis_pts: Vec<P2> = shaped
        .ring
        .iter()
        .copied()
        .filter(|p| p.x.abs() < 1e-9)
        .collect();
    assert!(axis_pts.contains(&P2::new(0.0, 5.0)));
    assert!(axis_pts.contains(&P2::new(0.0, -30.0)));
}

#[test]
fn silhouette_flush_edges_stay_straight_and_omit_break_line() {
    let body = cylinder_body("cap", 20.0, 50.0, Pose::new(V3::default(), V3::Z, V3::X));
    let camera = Camera::named("front").unwrap();
    let corners = [
        P2::new(0.0, -25.0),
        P2::new(20.0, -25.0),
        P2::new(20.0, 25.0),
        P2::new(0.0, 25.0),
    ];
    let solid = |p: P2| p.x.abs() <= 20.0 && p.y.abs() <= 25.0;
    let shaped = shape(&corners, "cap", &[body], &camera, &solid, 1.0);
    assert!(shaped.breaks.is_empty(), "{:?}", shaped.breaks);
    assert_eq!(shaped.ring, corners);
}

#[test]
fn non_revolved_interior_cuts_stay_wavy() {
    let outline = Outline::polygon(&[(-40.0, -30.0), (40.0, -30.0), (40.0, 30.0), (-40.0, 30.0)]);
    let body = Body {
        path: "pot".to_owned(),
        leaves: vec![Leaf::new(
            "pot.body",
            Shape::Extrude {
                outline,
                length: 120.0,
            },
            Pose::shift(V3::new(-60.0, 0.0, 0.0)),
        )],
    };
    let camera = Camera::named("left").unwrap();
    let corners = [
        P2::new(-20.0, -40.0),
        P2::new(14.0, -40.0),
        P2::new(2.0, 0.0),
        P2::new(25.0, 40.0),
        P2::new(-20.0, 40.0),
    ];
    let solid = |p: P2| p.x.abs() <= 40.0 && p.y.abs() <= 30.0;
    let shaped = shape(&corners, "pot.hole", &[body], &camera, &solid, 1.0);
    assert_eq!(shaped.breaks.len(), 3, "{:?}", shaped.breaks);
    assert!(
        max_off(
            &shaped.breaks[2],
            P2::new(-20.0, 40.0),
            P2::new(-20.0, -40.0)
        ) > 0.2
    );
}

#[test]
fn sharp_rectangular_break_stays_smooth_and_unbloated() {
    let outline = Outline::polygon(&[(-40.0, -30.0), (40.0, -30.0), (40.0, 30.0), (-40.0, 30.0)]);
    let body = Body {
        path: "rim".to_owned(),
        leaves: vec![Leaf::new(
            "rim.body",
            Shape::Extrude {
                outline,
                length: 40.0,
            },
            Pose::shift(V3::new(-20.0, 0.0, 0.0)),
        )],
    };
    let camera = Camera::named("left").unwrap();
    let corners = [
        P2::new(-14.0, -10.0),
        P2::new(14.0, -10.0),
        P2::new(14.0, 10.0),
        P2::new(-14.0, 10.0),
    ];
    let solid = |p: P2| p.x.abs() <= 40.0 && p.y.abs() <= 30.0;
    let shaped = shape(&corners, "rim", &[body], &camera, &solid, 1.0);
    assert_eq!(shaped.breaks.len(), 4);
    for (i, path) in shaped.breaks.iter().enumerate() {
        let Path2::Poly(pts) = path else {
            panic!("expected poly")
        };
        assert!(
            pts.len() >= 48,
            "expected smooth fine subdivision, got {}",
            pts.len()
        );
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let off = max_off(path, a, b);
        assert!(
            off > 0.2 && off <= AMP_PAPER_MAX + 1e-6,
            "edge {i} bloated: {off}"
        );
    }
}

#[test]
fn vertical_flange_breakout_curves_organically_and_stays_watertight() {
    let outline = Outline::polygon(&[(-40.0, -20.0), (40.0, -20.0), (40.0, 20.0), (-40.0, 20.0)]);
    let body = Body {
        path: "flange".to_owned(),
        leaves: vec![Leaf::new(
            "flange.body",
            Shape::Extrude {
                outline,
                length: 40.0,
            },
            Pose::shift(V3::new(-20.0, 0.0, 0.0)),
        )],
    };
    let camera = Camera::named("left").unwrap();
    let corners = [
        P2::new(-10.0, -20.0),
        P2::new(10.0, -20.0),
        P2::new(10.0, 20.0),
        P2::new(-10.0, 20.0),
    ];
    let solid = |p: P2| p.x.abs() <= 40.0 && p.y.abs() <= 20.0;
    let shaped = shape(&corners, "flange", &[body], &camera, &solid, 1.0);
    assert_eq!(shaped.breaks.len(), 2);
    let pairs = [
        (corners[1], corners[2], &shaped.breaks[0]),
        (corners[3], corners[0], &shaped.breaks[1]),
    ];
    for (a, b, path) in pairs {
        let Path2::Poly(pts) = path else {
            panic!("expected poly")
        };
        assert_eq!(pts.first(), Some(&a));
        assert_eq!(pts.last(), Some(&b));
        let off = max_off(path, a, b);
        assert!(
            (0.8..=4.0).contains(&off),
            "expected 40 mm break amplitude in [0.8, 4.0], got {off}"
        );
        let left = a.way(b).left();
        let signed: Vec<f64> = pts
            .iter()
            .map(|p| P2::new(p.x - a.x, p.y - a.y).dot(left))
            .collect();
        let high = signed.iter().copied().fold(0.0_f64, f64::max);
        let low = signed.iter().copied().fold(0.0_f64, f64::min);
        assert!(
            high > 0.5 && low < -0.5,
            "expected S-curve lobes, got ({low}, {high})"
        );
        let turn = max_turn_angle(pts);
        assert!(
            turn < 6.0,
            "expected smooth curve without kinks, got {turn} deg"
        );
    }
    let Path2::Poly(right_pts) = &shaped.breaks[0] else {
        panic!("expected poly")
    };
    let Path2::Poly(left_pts) = &shaped.breaks[1] else {
        panic!("expected poly")
    };
    let hi_idx = right_pts.len() * 2 / 3;
    let lo_idx = right_pts.len() / 3;
    let last = left_pts.len() - 1;
    let right_hi = right_pts[hi_idx].x - 10.0;
    let left_hi = left_pts[last - hi_idx].x + 10.0;
    let right_lo = right_pts[lo_idx].x - 10.0;
    let left_lo = left_pts[last - lo_idx].x + 10.0;
    assert!(
        right_hi * left_hi < 0.0 && right_lo * left_lo < 0.0,
        "expected opposing flange breaks to flare/taper organically, got hi=({left_hi}, {right_hi}) lo=({left_lo}, {right_lo})"
    );
}

#[test]
fn short_local_breakout_scales_gently_and_stays_inside_endpoints() {
    for span in [12.0_f64, 20.0, 30.0] {
        let (a, b) = (P2::new(0.0, 0.0), P2::new(span, 0.0));
        let pts = wave_edge(a, b, 1.0, 1.0);
        assert_eq!(pts.first(), Some(&a));
        let max_y = pts.iter().map(|p| p.y.abs()).fold(0.0_f64, f64::max);
        assert!(
            max_y <= span * 0.04 && max_y > 0.05,
            "span {span} wave amplitude out of bounds: {max_y}"
        );
        assert!(pts.iter().all(|p| p.x >= -1e-9 && p.x <= span + 1e-9));
        let near_end = pts.last().copied().unwrap_or(a);
        assert!(
            near_end.y.abs() < 0.05,
            "span {span} did not taper at end: {near_end:?}"
        );
    }
    let body = cylinder_body("cap", 40.0, 80.0, Pose::new(V3::default(), V3::Z, V3::X));
    let camera = Camera::named("front").unwrap();
    let corners = [
        P2::new(-30.0, -35.0),
        P2::new(0.0, -10.0),
        P2::new(10.0, -10.0),
        P2::new(40.0, -35.0),
        P2::new(40.0, 35.0),
        P2::new(-30.0, 35.0),
    ];
    let solid = |p: P2| p.x.abs() <= 45.0 && p.y.abs() <= 45.0;
    let shaped = shape(&corners, "cap", &[body], &camera, &solid, 1.0);
    let short = &shaped.breaks[1];
    let off = max_off(short, corners[1], corners[2]);
    assert!(
        off < 1.2,
        "short smooth span between long neighbors bulged: {off}"
    );
}

#[test]
fn wave_amplitude_caps_in_paper_mm_across_scales() {
    let (a, b) = (P2::new(0.0, 0.0), P2::new(120.0, 0.0));
    for scale in [1.0_f64, 0.5, 0.2] {
        let pts = wave_edge(a, b, 1.0, scale);
        let paper_amp = pts
            .iter()
            .map(|p| p.y.abs() * scale)
            .fold(0.0_f64, f64::max);
        assert!(
            paper_amp > 0.35 && paper_amp <= AMP_PAPER_MAX + 1e-6,
            "scale {scale}: paper amplitude {paper_amp} out of bounds"
        );
    }
    let tiny = wave_edge(P2::new(0.0, 0.0), P2::new(5.0, 0.0), 1.0, 0.2);
    assert_eq!(tiny, vec![P2::new(0.0, 0.0)]);
}

#[test]
fn break_edge_bisects_strictly_onto_solid_boundary_without_overshoot() {
    let outline = Outline::polygon(&[(-30.0, -25.0), (30.0, -25.0), (30.0, 25.0), (-30.0, 25.0)]);
    let body = Body {
        path: "plate".to_owned(),
        leaves: vec![Leaf::new(
            "plate.body",
            Shape::Extrude {
                outline,
                length: 20.0,
            },
            Pose::shift(V3::new(-10.0, 0.0, 0.0)),
        )],
    };
    let camera = Camera::named("left").unwrap();
    let corners = [
        P2::new(-50.0, -5.0),
        P2::new(50.0, -5.0),
        P2::new(50.0, 40.0),
        P2::new(-50.0, 40.0),
    ];
    let solid = |p: P2| p.x.abs() <= 30.0 && p.y.abs() <= 25.0;
    let shaped = shape(&corners, "plate", &[body], &camera, &solid, 1.0);
    assert_eq!(shaped.breaks.len(), 1);
    let Path2::Poly(pts) = &shaped.breaks[0] else {
        panic!("expected poly");
    };
    let start = pts.first().copied().unwrap();
    let end = pts.last().copied().unwrap();
    assert!(
        (start.x + 30.0).abs() < 0.005,
        "left endpoint missed boundary: {start:?}"
    );
    assert!(
        (end.x - 30.0).abs() < 0.005,
        "right endpoint missed boundary: {end:?}"
    );
    assert!(
        pts.iter().all(|p| solid(*p)),
        "break wave overshot outside solid contour"
    );
}
