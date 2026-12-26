use std::f64::consts::TAU;

use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3, Vertex};

use super::{Helix, Sight};
use crate::camera::Camera;
use crate::flat::Ink;
use crate::sight::Plane;

fn roller(path: &str, at: V3) -> (Body, Helix) {
    let v = |x: f64, y: f64| Vertex { x, y, bulge: 0.0 };
    let shape = Shape::Turn {
        outline: Outline {
            vertices: vec![v(-20.0, 0.0), v(20.0, 0.0), v(20.0, 10.0), v(-20.0, 10.0)],
        },
        sweep: TAU,
    };
    let pose = Pose::shift(at);
    let body = Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(path, shape, pose)],
    };
    let slant = Helix {
        path: path.to_owned(),
        pose,
        ends: (-20.0, 20.0),
        r: 10.0,
        root_r: 0.0,
        turn: 20.0_f64.to_radians(),
        worm: false,
    };
    (body, slant)
}

#[test]
fn section_plane_clears_slant_on_removed_camera_side_and_keeps_others() {
    let camera = Camera::named("top").unwrap();
    let plane = Plane {
        at: V3::default(),
        toward: camera.toward,
    };
    let (cleared_body, cleared_slant) = roller("gear", V3::new(0.0, 0.0, 250.0));
    let (kept_body, kept_slant) = roller("gear", V3::new(-60.0, 0.0, -50.0));
    let (cross_body, cross_slant) = roller("shaft", V3::new(60.0, 0.0, 0.0));
    let bodies = [cleared_body, kept_body, cross_body];
    let sight = Sight {
        bodies: &bodies,
        keep: &[true, true, true],
        camera,
        plane: Some(plane),
        upper: false,
        scale: 1.0,
    };
    assert!(sight.seen(std::slice::from_ref(&cleared_slant)).is_empty());
    assert!(!sight.seen(std::slice::from_ref(&kept_slant)).is_empty());
    assert!(!sight.seen(&[cross_slant]).is_empty());

    let filtered = Sight {
        bodies: &bodies,
        keep: &[false, true, true],
        camera,
        plane: Some(plane),
        upper: false,
        scale: 1.0,
    };
    assert!(filtered.seen(&[cleared_slant]).is_empty());
    assert!(!filtered.seen(&[kept_slant]).is_empty());
}

#[test]
fn full_band_emits_lean_pair_and_dashed_root_line() {
    let camera = Camera::named("front").unwrap();
    let (body, mut band) = roller("band", V3::default());
    band.worm = true;
    band.root_r = 6.5;
    let bodies = [body];
    let sight = Sight {
        bodies: &bodies,
        keep: &[true],
        camera,
        plane: None,
        upper: false,
        scale: 0.5,
    };
    let strokes = sight.seen(&[band]);
    let thin: Vec<_> = strokes.iter().filter(|s| s.ink == Ink::Thin).collect();
    let hidden: Vec<_> = strokes.iter().filter(|s| s.ink == Ink::Hidden).collect();
    assert_eq!(thin.len(), 3);
    assert_eq!(hidden.len(), 1);
    let mids: Vec<f64> = thin.iter().map(|s| s.path.at(0.5).x).collect();
    assert!((mids[0] + mids[2]).abs() < 1e-6);
    assert!(mids[1].abs() < 1e-6);
    let want_slope = -1.0 / 20.0_f64.to_radians().tan();
    for s in &thin {
        let a = s.path.at(0.0);
        let b = s.path.at(1.0);
        let slope = (b.y - a.y) / (b.x - a.x);
        assert!(
            (slope - want_slope).abs() < 1e-4,
            "slope={slope} want={want_slope}"
        );
    }
    let root = &hidden[0].path;
    assert!((root.at(0.0).y - 6.5).abs() < 1e-6);
    assert!((root.at(1.0).y - 6.5).abs() < 1e-6);
    assert!((root.at(0.0).x - (-20.0)).abs() < 1e-6);
    assert!((root.at(1.0).x - 20.0).abs() < 1e-6);
}

#[test]
fn instance_suffix_matching_suppresses_cut_instance_and_keeps_uncut_flanks() {
    let camera = Camera::named("top").unwrap();
    let plane = Plane {
        at: V3::default(),
        toward: camera.toward,
    };
    let (cut_body, mut cut_slant) = roller("gear#1", V3::new(-60.0, 0.0, 0.0));
    cut_slant.path = "gear".to_owned();
    let (behind_body, mut behind_slant) = roller("gear#2", V3::new(0.0, 0.0, -50.0));
    behind_slant.path = "gear".to_owned();
    let (kept_body, mut kept_slant) = roller("gear#3", V3::new(60.0, 0.0, 0.0));
    kept_slant.path = "gear".to_owned();
    let (cleared_body, mut cleared_slant) = roller("gear#4", V3::new(120.0, 0.0, 250.0));
    cleared_slant.path = "gear".to_owned();

    let bodies = [cut_body, behind_body, kept_body, cleared_body];
    let sight = Sight {
        bodies: &bodies,
        keep: &[false, false, true, false],
        camera,
        plane: Some(plane),
        upper: false,
        scale: 1.0,
    };
    assert!(sight.seen(&[cut_slant]).is_empty());
    assert_eq!(sight.seen(&[behind_slant]).len(), 3);
    assert_eq!(sight.seen(&[kept_slant]).len(), 3);
    assert!(sight.seen(&[cleared_slant]).is_empty());
}

#[test]
fn selected_matches_instanced_parent_and_descendant_leaves_only() {
    let (inst_body, mut crown_slant) = roller("asm.out#1.gear.crown", V3::new(10.0, 0.0, 0.0));
    crown_slant.path = "asm.out.gear.crown".to_owned();
    let (other_body, mut parent_slant) = roller("asm.out#2.gear.crown", V3::new(50.0, 0.0, 0.0));
    parent_slant.path = "asm.out.gear".to_owned();
    let (rim_body, _) = roller("asm.out#1.gear.rim", V3::new(10.0, 0.0, 0.0));
    let (sibling_body, _) = roller("asm.out_2.gear.crown", V3::new(10.0, 0.0, 0.0));
    let bodies = [inst_body, other_body, rim_body, sibling_body];
    assert!(crown_slant.selected(&bodies, &[true, false, false, false]));
    assert!(!crown_slant.selected(&bodies, &[false, true, false, false]));
    assert!(!crown_slant.selected(&bodies, &[false, false, true, false]));
    assert!(!crown_slant.selected(&bodies, &[false, false, false, true]));
    assert!(parent_slant.selected(&bodies, &[false, true, false, false]));
    assert!(!parent_slant.selected(&bodies, &[false, false, false, true]));
}

#[test]
fn vertical_axis_slant_in_section_top_follows_preferred_side() {
    let v = |x: f64, y: f64| Vertex { x, y, bulge: 0.0 };
    let shape = Shape::Turn {
        outline: Outline {
            vertices: vec![v(0.0, 40.0), v(30.0, 40.0), v(30.0, 50.0), v(0.0, 50.0)],
        },
        sweep: TAU,
    };
    let pose = Pose::new(V3::new(100.0, -15.0, 0.0), -V3::Y, V3::X);
    let body = Body {
        path: "wheel".to_owned(),
        leaves: vec![Leaf::new("wheel.rim", shape, pose)],
    };
    let slant = Helix {
        path: "wheel.rim".to_owned(),
        pose,
        ends: (0.0, 30.0),
        r: 50.0,
        root_r: 0.0,
        turn: -16.2_f64.to_radians(),
        worm: false,
    };
    let camera = Camera::named("section_top").unwrap();
    let bodies = [body];
    let sight = Sight {
        bodies: &bodies,
        keep: &[true],
        camera,
        plane: None,
        upper: false,
        scale: 1.0,
    };
    let right = sight.seen_toward(
        std::slice::from_ref(&slant),
        Some(crate::flat::P2::new(125.0, -30.0)),
    );
    assert_eq!(right.len(), 3);
    assert!(right.iter().all(|s| s.path.at(0.5).x > 100.0));
    let left = sight.seen_toward(&[slant], Some(crate::flat::P2::new(75.0, -30.0)));
    assert_eq!(left.len(), 3);
    assert!(left.iter().all(|s| s.path.at(0.5).x < 100.0));
}

#[test]
fn outer_rim_prefer_centers_three_slanted_lines_near_rim() {
    let v = |x: f64, y: f64| Vertex { x, y, bulge: 0.0 };
    let r = 244.5;
    let shape = Shape::Turn {
        outline: Outline {
            vertices: vec![v(0.0, 180.0), v(80.0, 180.0), v(80.0, r), v(0.0, r)],
        },
        sweep: TAU,
    };
    let pose = Pose::new(V3::new(0.0, 40.0, 0.0), -V3::Y, V3::X);
    let body = Body {
        path: "wheel".to_owned(),
        leaves: vec![Leaf::new("wheel.rim", shape, pose)],
    };
    let slant = Helix {
        path: "wheel.rim".to_owned(),
        pose,
        ends: (0.0, 80.0),
        r,
        root_r: 0.0,
        turn: 16.2_f64.to_radians(),
        worm: false,
    };
    let camera = Camera::named("section_top").unwrap();
    let bodies = [body];
    let sight = Sight {
        bodies: &bodies,
        keep: &[true],
        camera,
        plane: None,
        upper: false,
        scale: 0.5,
    };
    let pos = sight.seen_toward(
        std::slice::from_ref(&slant),
        Some(crate::flat::P2::new(0.85 * r, 0.0)),
    );
    assert_eq!(pos.len(), 3);
    assert!(pos.iter().all(|s| {
        let x = s.path.at(0.5).x;
        s.ink == Ink::Thin && x >= 0.75 * r && x <= 0.95 * r
    }));
    let xs: Vec<f64> = pos.iter().map(|s| s.path.at(0.5).x).collect();
    let gap = (xs[1] - xs[0]).abs();
    assert!(
        gap * sight.scale <= super::MAX_PAPER_GAP + 1e-6,
        "paper gap exceeded cap: {}",
        gap * sight.scale
    );
    let neg = sight.seen_toward(
        std::slice::from_ref(&slant),
        Some(crate::flat::P2::new(-0.85 * r, 0.0)),
    );
    assert_eq!(neg.len(), 3);
    assert!(neg.iter().all(|s| {
        let x = s.path.at(0.5).x;
        s.ink == Ink::Thin && x <= -0.75 * r && x >= -0.95 * r
    }));
    let plain = sight.seen_toward(&[slant], None);
    assert_eq!(plain.len(), 3);
    assert!(plain.iter().all(|s| {
        let frac = s.path.at(0.5).x.abs() / r;
        (0.45..=0.65).contains(&frac)
    }));
}

#[test]
fn drop_stubs_removes_short_detached_peek_segment() {
    let line = |y0: f64, y1: f64| {
        crate::flat::Path2::Line(crate::flat::P2::new(0.0, y0), crate::flat::P2::new(0.0, y1))
    };
    let kept = super::drop_stubs(vec![line(0.0, 4.1), line(30.0, 100.0)], 115.0);
    assert_eq!(kept.len(), 1);
    assert!((super::span_len(&kept[0]) - 70.0).abs() < 1e-6);
    let sole = super::drop_stubs(vec![line(0.0, 4.1)], 115.0);
    assert_eq!(sole.len(), 1);
    let twin = super::drop_stubs(vec![line(0.0, 35.0), line(50.0, 90.0)], 115.0);
    assert_eq!(twin.len(), 2);
    let short_breakout = super::drop_stubs(vec![line(0.0, 12.0), line(40.0, 240.0)], 500.0);
    assert_eq!(short_breakout.len(), 2);
}

#[test]
fn zero_slant_on_non_turn_or_empty_node_is_accepted_and_nonzero_rejected() {
    use arc_design::{Node, Piece, Quantity, Value};

    let make = |angle_rad: f64, with_extrude: bool| {
        let mut node = Node::told(
            "part",
            "wheel".into(),
            vec![(
                "cad",
                Value::Record(vec![(
                    "slant".into(),
                    Value::Number(Quantity::turn(angle_rad)),
                )]),
            )],
        );
        if with_extrude {
            node.pieces.push(Piece {
                shape: Shape::Extrude {
                    outline: Outline::polygon(&[
                        (-10.0, -10.0),
                        (10.0, -10.0),
                        (10.0, 10.0),
                        (-10.0, 10.0),
                    ]),
                    length: 20.0,
                },
                pose: Pose::default(),
                cut: false,
                trims: vec![],
            });
        }
        node
    };

    let (h, wrong) = super::read(&make(0.0, true));
    assert!(h.is_empty());
    assert!(wrong.is_empty(), "{wrong:?}");

    let (h, wrong) = super::read(&make(0.0, false));
    assert!(h.is_empty());
    assert!(wrong.is_empty(), "{wrong:?}");

    let (h, wrong) = super::read(&make(20.0_f64.to_radians(), true));
    assert!(h.is_empty());
    assert_eq!(wrong.len(), 1);
}

#[test]
fn helical_full_band_groups_pair_within_paper_cap_and_clips() {
    let camera = Camera::named("front").unwrap();
    let v = |x: f64, y: f64| Vertex { x, y, bulge: 0.0 };
    let shape = Shape::Turn {
        outline: Outline {
            vertices: vec![v(-67.0, 38.0), v(67.0, 38.0), v(67.0, 60.0), v(-67.0, 60.0)],
        },
        sweep: TAU,
    };
    let pose = Pose::shift(V3::default());
    let body = Body {
        path: "band".to_owned(),
        leaves: vec![Leaf::new("band", shape, pose)],
    };
    let slant = Helix {
        path: "band".to_owned(),
        pose,
        ends: (-67.0, 67.0),
        r: 60.0,
        root_r: 38.0,
        turn: 11.3_f64.to_radians(),
        worm: true,
    };
    let bodies = [body];
    let sight = Sight {
        bodies: &bodies,
        keep: &[true],
        camera,
        plane: None,
        upper: false,
        scale: 0.5,
    };
    let strokes = sight.seen(&[slant]);
    let thin: Vec<_> = strokes.iter().filter(|s| s.ink == Ink::Thin).collect();
    assert_eq!(thin.len(), 3);
    let mids: Vec<f64> = thin.iter().map(|s| s.path.at(0.5).x).collect();
    assert!((mids[0] + mids[2]).abs() < 1e-6);
    assert!(mids[1].abs() < 1e-6);
    let gap = (mids[1] - mids[0]).abs();
    assert!((gap * sight.scale - super::MAX_PAPER_PAIR).abs() < 1e-6);
    assert!(((mids[2] - mids[1]).abs() * sight.scale - super::MAX_PAPER_PAIR).abs() < 1e-6);
    assert!(thin.iter().all(|s| {
        let a = s.path.at(0.0);
        let b = s.path.at(1.0);
        a.x.abs() <= 67.0 + 1e-6
            && b.x.abs() <= 67.0 + 1e-6
            && (a.y.abs() - 60.0).abs() <= 1e-3
            && (b.y.abs() - 60.0).abs() <= 1e-3
    }));
    let want_slope = -1.0 / 11.3_f64.to_radians().tan();
    for s in &thin {
        let a = s.path.at(0.0);
        let b = s.path.at(1.0);
        let slope = (b.y - a.y) / (b.x - a.x);
        assert!(
            (slope - want_slope).abs() < 1e-4,
            "worm right-hand lead slope={slope} want={want_slope}"
        );
    }
}

#[test]
fn chamfered_cylinder_stops_slant_lines_at_chamfer_shoulders() {
    use arc_design::{Node, Piece, Quantity, Value};

    let lo = 0.0;
    let hi = 104.2;
    let ch = 2.0;
    let r_tip = 75.5;
    let r_root = 62.0;
    let v = |x: f64, y: f64| Vertex { x, y, bulge: 0.0 };
    let shape = Shape::Turn {
        outline: Outline {
            vertices: vec![
                v(lo, r_root),
                v(hi, r_root),
                v(hi, r_tip - ch),
                v(hi - ch, r_tip),
                v(lo + ch, r_tip),
                v(lo, r_tip - ch),
            ],
        },
        sweep: TAU,
    };
    let mut node = Node::told(
        "part",
        "pinion".into(),
        vec![(
            "cad",
            Value::Record(vec![(
                "slant".into(),
                Value::Number(Quantity::turn(16.2_f64.to_radians())),
            )]),
        )],
    );
    node.pieces.push(Piece {
        shape,
        pose: Pose::default(),
        cut: false,
        trims: vec![],
    });
    let (helices, wrong) = super::read(&node);
    assert!(wrong.is_empty());
    assert_eq!(helices.len(), 1);
    assert!((helices[0].ends.0 - (lo + ch)).abs() < 1e-6);
    assert!((helices[0].ends.1 - (hi - ch)).abs() < 1e-6);

    let body = Body {
        path: "pinion".into(),
        leaves: vec![Leaf::new(
            "pinion",
            node.pieces[0].shape.clone(),
            Pose::default(),
        )],
    };
    let sight = Sight {
        bodies: &[body],
        keep: &[true],
        camera: Camera::named("front").unwrap(),
        plane: None,
        upper: false,
        scale: 1.0,
    };
    let strokes = sight.seen(&helices);
    assert_eq!(strokes.len(), 3);
    assert!(strokes.iter().all(|s| {
        let a = s.path.at(0.0);
        let b = s.path.at(1.0);
        a.x >= lo + ch - 1e-6
            && a.x <= hi - ch + 1e-6
            && b.x >= lo + ch - 1e-6
            && b.x <= hi - ch + 1e-6
    }));
}
