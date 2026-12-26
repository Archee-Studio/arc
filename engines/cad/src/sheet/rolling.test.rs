use super::{Kind, Rolling, Sight, TaperBox, is_own};
use crate::camera::Camera;
use crate::flat::{Ink, Path2};
use crate::sight::Plane;
use arc_solid::{Pose, V3};
use std::f64::consts::TAU;

fn front_sight() -> Option<Sight<'static>> {
    let camera = Camera::named("front")?;
    let plane = Plane {
        at: V3::default(),
        toward: camera.toward,
    };
    Some(Sight {
        bodies: &[],
        keep: &[],
        camera,
        plane: Some(plane),
    })
}

#[test]
fn ball_and_taper_emit_centerlines_on_axial_section() {
    let Some(sight) = front_sight() else {
        return;
    };
    let ball = Rolling {
        path: "b.balls".to_owned(),
        pose: Pose::default(),
        ends: (4.0, 14.0),
        radii: (22.0, 32.0),
        kind: Kind::Ball(None),
        symbol: false,
    };
    let strokes = sight.seen(&[ball]);
    assert_eq!(strokes.len(), 4);
    assert!(strokes.iter().all(|s| s.ink == Ink::Center));
    let mut horiz = 0;
    let mut vert = 0;
    let want = 5.0 * 1.35 * 2.0;
    for stroke in &strokes {
        let Path2::Line(a, b) = stroke.path else {
            panic!("expected line");
        };
        let dx = (b.x - a.x).abs();
        let dy = (b.y - a.y).abs();
        assert!((dx.hypot(dy) - want).abs() < 1e-6);
        if dy < 1e-6 {
            horiz += 1;
        } else if dx < 1e-6 {
            vert += 1;
        }
    }
    assert_eq!((horiz, vert), (2, 2));

    let taper = Rolling {
        path: "b.rollers".to_owned(),
        pose: Pose::default(),
        ends: (2.0, 18.0),
        radii: (22.0, 34.0),
        kind: Kind::Taper(14.0_f64.to_radians(), None),
        symbol: false,
    };
    let t_strokes = sight.seen(&[taper]);
    assert_eq!(t_strokes.len(), 6);
    assert_eq!(t_strokes.iter().filter(|s| s.ink == Ink::Center).count(), 2);
    let thins: Vec<_> = t_strokes.iter().filter(|s| s.ink == Ink::Thin).collect();
    assert_eq!(thins.len(), 4);
    for stroke in thins {
        let Path2::Line(a, b) = stroke.path else {
            panic!("expected line");
        };
        assert!(a.x >= 2.0 - 1e-6 && a.x <= 18.0 + 1e-6);
        assert!(b.x >= 2.0 - 1e-6 && b.x <= 18.0 + 1e-6);
    }
}

#[test]
fn tapered_roller_cage_lines_flip_back_to_back() {
    let Some(sight) = front_sight() else {
        return;
    };
    let normal = Rolling {
        path: "b1.rollers".to_owned(),
        pose: Pose::default(),
        ends: (2.0, 18.0),
        radii: (22.0, 34.0),
        kind: Kind::Taper(14.0_f64.to_radians(), None),
        symbol: false,
    };
    let flipped_pose = Pose {
        at: V3::new(40.0, 0.0, 0.0),
        x: V3::new(-1.0, 0.0, 0.0),
        y: V3::new(0.0, 1.0, 0.0),
        z: V3::new(0.0, 0.0, -1.0),
    };
    let flipped = Rolling {
        path: "b2.rollers".to_owned(),
        pose: flipped_pose,
        ends: (2.0, 18.0),
        radii: (22.0, 34.0),
        kind: Kind::Taper(14.0_f64.to_radians(), None),
        symbol: false,
    };
    let slope_top = |roll: Rolling| -> f64 {
        sight
            .seen(&[roll])
            .into_iter()
            .filter(|s| s.ink == Ink::Center)
            .filter_map(|s| match s.path {
                Path2::Line(a, b) if (a.y + b.y) > 0.0 => Some((b.y - a.y) / (b.x - a.x)),
                _ => None,
            })
            .next()
            .unwrap()
    };
    let s1 = slope_top(normal);
    let s2 = slope_top(flipped);
    assert!((s1 + s2).abs() < 1e-6);
    assert!(
        s1 < -0.1,
        "expected negative slope for upper roller, got {s1}"
    );
    assert!(
        s2 > 0.1,
        "expected positive slope for flipped upper roller, got {s2}"
    );
}

#[test]
fn taper_fallback_preserves_roller_thickness_across_slopes() {
    let Some(sight) = front_sight() else {
        return;
    };
    let len = 15.0;
    let thick = 7.8;
    for deg in [10.0_f64, 20.0, 30.0] {
        let slope = deg.to_radians();
        let (s, c) = slope.sin_cos();
        let len_x = len * c + thick * s;
        let span_r = len * s + thick * c;
        let roll = Rolling {
            path: "b.rollers".to_owned(),
            pose: Pose::default(),
            ends: (0.0, len_x),
            radii: (20.0, 20.0 + span_r),
            kind: Kind::Taper(slope, None),
            symbol: false,
        };
        let cages: Vec<_> = sight
            .seen(&[roll])
            .into_iter()
            .filter(|st| st.ink == Ink::Thin)
            .filter_map(|st| match st.path {
                Path2::Line(a, b) if a.y > 0.0 && b.y > 0.0 => Some((a, b)),
                _ => None,
            })
            .collect();
        assert_eq!(cages.len(), 2);
        let (a0, b0) = cages[0];
        let (a1, _) = cages[1];
        let dx = b0.x - a0.x;
        let dy = b0.y - a0.y;
        let inv = 1.0 / dx.hypot(dy);
        let perp_gap = ((a1.x - a0.x) * (-dy) + (a1.y - a0.y) * dx).abs() * inv;
        let expected = thick * super::CAGE_RATIO;
        assert!(
            (perp_gap - expected).abs() < 1e-4,
            "slope={deg}: gap={perp_gap} expected={expected}"
        );
    }
}

#[test]
fn perpendicular_taper_keeps_centerline_inside_bearing_width() {
    let Some(sight) = front_sight() else {
        return;
    };
    let slope = 15.0_f64.to_radians();
    let roll = Rolling {
        path: "b.rollers".to_owned(),
        pose: Pose::default(),
        ends: (4.75, 21.3),
        radii: (23.0, 35.0),
        kind: Kind::Taper(
            slope,
            Some(TaperBox {
                x_mid: 13.0,
                r_mid: 29.0,
                length: 15.0,
                thick_l: 7.8,
                thick_s: 7.8,
            }),
        ),
        symbol: false,
    };
    let strokes = sight.seen(&[roll]);
    assert_eq!(strokes.len(), 6);
    for stroke in strokes {
        let Path2::Line(a, b) = stroke.path else {
            panic!("expected line");
        };
        let span = (b.x - a.x).hypot(b.y - a.y);
        if stroke.ink == Ink::Center {
            assert!(a.x > 0.0 && b.x < 22.75);
            assert!((span - 15.0 * 1.12).abs() < 1e-6);
        } else {
            assert!(span < 15.0);
            assert!(a.x > 4.0 && b.x < 22.0);
        }
    }
}

#[test]
fn angular_contact_ball_emits_sloped_contact_line() {
    let Some(sight) = front_sight() else {
        return;
    };
    let angle = 25.0_f64.to_radians();
    let angular = Rolling {
        path: "b.balls".to_owned(),
        pose: Pose::default(),
        ends: (4.0, 14.0),
        radii: (22.0, 32.0),
        kind: Kind::Ball(Some(angle)),
        symbol: false,
    };
    let strokes = sight.seen(&[angular]);
    assert_eq!(strokes.len(), 6);
    assert_eq!(strokes.iter().filter(|s| s.ink == Ink::Center).count(), 4);
    let contact: Vec<_> = strokes.iter().filter(|s| s.ink == Ink::Thin).collect();
    assert_eq!(contact.len(), 2);
    for stroke in contact {
        let Path2::Line(a, b) = stroke.path else {
            panic!("expected line");
        };
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let signed = dx / dy;
        let expected = if a.y > 0.0 { angle.tan() } else { -angle.tan() };
        assert!(
            (signed - expected).abs() < 1e-6,
            "got {signed}, want {expected}"
        );
    }
}

#[test]
fn lip_seal_draws_diagonal_cross_and_spring_inside_pockets() {
    let Some(sight) = front_sight() else {
        return;
    };
    let seal = Rolling {
        path: "s".to_owned(),
        pose: Pose::default(),
        ends: (0.0, 10.0),
        radii: (20.0, 30.0),
        kind: Kind::Seal,
        symbol: false,
    };
    let strokes = sight.seen(&[seal]);
    assert_eq!(strokes.len(), 6);
    assert!(strokes.iter().all(|s| s.ink == Ink::Thin));
    let lines = strokes.iter().filter(|s| matches!(s.path, Path2::Line(..)));
    let arcs = strokes
        .iter()
        .filter(|s| matches!(s.path, Path2::Arc { .. }));
    assert_eq!(lines.count(), 4);
    assert_eq!(arcs.count(), 2);
    for stroke in &strokes {
        match stroke.path {
            Path2::Line(a, b) => {
                assert!(a.x > 0.0 && a.x < 10.0 && b.x > 0.0 && b.x < 10.0);
                assert!(a.y.abs() > 20.0 && a.y.abs() < 30.0);
                assert!(b.y.abs() > 20.0 && b.y.abs() < 30.0);
            }
            Path2::Arc {
                center,
                radius,
                sweep,
                ..
            } => {
                assert!((sweep - TAU).abs() < 1e-6);
                assert!(radius > 0.0);
                assert!(center.x - radius > 0.0 && center.x + radius < 10.0);
                assert!(center.y.abs() - radius > 20.0 && center.y.abs() + radius < 30.0);
            }
            _ => panic!("unexpected path"),
        }
    }
    assert!(is_own("press.seal.ring#0", "press.seal"));
    assert!(!is_own("press.seal_cap#0", "press.seal"));
}

#[test]
fn trapezoid_taper_converges_cage_lines_toward_apex() {
    use arc_design::{Node, Piece, Quantity, Value};
    use arc_solid::{Outline, Shape, Vertex};

    let Some(sight) = front_sight() else {
        return;
    };
    let slope = 20.0_f64.to_radians();
    let (s, c) = slope.sin_cos();
    let (x_mid, r_mid) = (13.0, 29.0);
    let half_l = 7.5;
    let h_mid = 3.8;
    let tan_b = h_mid * s / r_mid;
    let h_l = h_mid + half_l * tan_b;
    let h_s = h_mid - half_l * tan_b;
    let pl = (x_mid - half_l * c, r_mid + half_l * s);
    let ps = (x_mid + half_l * c, r_mid - half_l * s);
    let v0 = Vertex {
        x: pl.0 - h_l * s,
        y: pl.1 - h_l * c,
        bulge: 0.0,
    };
    let v1 = Vertex {
        x: ps.0 - h_s * s,
        y: ps.1 - h_s * c,
        bulge: 0.0,
    };
    let v2 = Vertex {
        x: ps.0 + h_s * s,
        y: ps.1 + h_s * c,
        bulge: 0.0,
    };
    let v3 = Vertex {
        x: pl.0 + h_l * s,
        y: pl.1 + h_l * c,
        bulge: 0.0,
    };
    let outline = Outline {
        vertices: vec![v0, v1, v2, v3],
    };
    let cad = Value::Record(vec![
        ("rolling".to_owned(), Value::Text("taper".to_owned())),
        ("slope".to_owned(), Value::Number(Quantity::turn(slope))),
    ]);
    let mut node = Node::told("revolve", "b.rollers".to_owned(), vec![("cad", cad)]);
    node.pieces.push(Piece {
        shape: Shape::Turn {
            outline,
            sweep: TAU,
        },
        pose: Pose::default(),
        cut: false,
        trims: Vec::new(),
    });
    let tbox = super::taper_box(&node, slope).expect("trapezoid accepted");
    assert!(tbox.thick_l > tbox.thick_s + 0.5);
    let roll = Rolling {
        path: "b.rollers".to_owned(),
        pose: Pose::default(),
        ends: (v0.x, v2.x),
        radii: (v1.y, v3.y),
        kind: Kind::Taper(slope, Some(tbox)),
        symbol: false,
    };
    let strokes = sight.seen(&[roll]);
    assert_eq!(strokes.len(), 6);
    let upper_cages: Vec<_> = strokes
        .iter()
        .filter(|st| st.ink == Ink::Thin)
        .filter_map(|st| match st.path {
            Path2::Line(a, b) if a.y > 0.0 && b.y > 0.0 => Some((a, b)),
            _ => None,
        })
        .collect();
    assert_eq!(upper_cages.len(), 2);
    let gap_large = upper_cages[0].0.to(upper_cages[1].0);
    let gap_small = upper_cages[0].1.to(upper_cages[1].1);
    assert!(gap_large > gap_small + 0.4);
}

#[test]
fn angular_contact_7216_and_46122_emit_identical_crosshair_and_slope() {
    let Some(sight) = front_sight() else {
        return;
    };
    let angle = 25.0_f64.to_radians();
    let specs = [
        ("b7216.balls", (0.0, 26.0), (40.0, 70.0), 13.0_f64),
        ("b46122.balls", (0.0, 28.0), (55.0, 85.0), 14.0_f64),
    ];
    for (path, ends, radii, half_x) in specs {
        let roll = Rolling {
            path: path.to_owned(),
            pose: Pose::default(),
            ends,
            radii,
            kind: Kind::Ball(Some(angle)),
            symbol: false,
        };
        let strokes = sight.seen(&[roll]);
        assert_eq!(strokes.len(), 6, "{path}");
        let centers: Vec<_> = strokes.iter().filter(|s| s.ink == Ink::Center).collect();
        let thins: Vec<_> = strokes.iter().filter(|s| s.ink == Ink::Thin).collect();
        assert_eq!(centers.len(), 4, "{path}");
        assert_eq!(thins.len(), 2, "{path}");
        let r_mid = f64::midpoint(radii.0, radii.1);
        let x_mid = f64::midpoint(ends.0, ends.1);
        let want_cross = half_x.min(f64::midpoint(-radii.0, radii.1)) * 1.35 * 2.0;
        let (mut horiz, mut vert) = (0, 0);
        for stroke in centers {
            let Path2::Line(a, b) = stroke.path else {
                panic!("expected line");
            };
            assert!((f64::midpoint(a.x, b.x) - x_mid).abs() < 1e-6, "{path}");
            assert!(
                (f64::midpoint(a.y, b.y).abs() - r_mid).abs() < 1e-6,
                "{path}"
            );
            let dx = (b.x - a.x).abs();
            let dy = (b.y - a.y).abs();
            assert!((dx.hypot(dy) - want_cross).abs() < 1e-6, "{path}");
            if dy < 1e-6 {
                horiz += 1;
            } else if dx < 1e-6 {
                vert += 1;
            }
        }
        assert_eq!((horiz, vert), (2, 2), "{path}");
        for stroke in thins {
            let Path2::Line(a, b) = stroke.path else {
                panic!("expected line");
            };
            assert!((f64::midpoint(a.x, b.x) - x_mid).abs() < 1e-6, "{path}");
            assert!(
                (f64::midpoint(a.y, b.y).abs() - r_mid).abs() < 1e-6,
                "{path}"
            );
            let signed = (b.x - a.x) / (b.y - a.y);
            let want = if f64::midpoint(a.y, b.y) > 0.0 {
                angle.tan()
            } else {
                -angle.tan()
            };
            assert!((signed - want).abs() < 1e-6, "{path}: {signed} vs {want}");
        }
    }
}
