use std::f64::consts::TAU;

use arc_design::{Node, Piece};
use arc_solid::{Outline, Pose, Shape};

use super::{Feature, Seen, TurnKind, turn_radius};
use crate::camera::Camera;
use crate::marks::form::Form;
use crate::marks::place::Frame;

#[test]
fn turn_radius_prefers_cylindrical_bore_over_chamfer_lip() {
    let double_chamfer = Outline::polygon(&[
        (0.0, 0.0),
        (0.0, 62.0),
        (2.0, 60.0),
        (98.0, 60.0),
        (100.0, 62.0),
        (100.0, 0.0),
    ]);
    assert!((turn_radius(&double_chamfer, TurnKind::Cut) - 60.0).abs() < 1e-9);

    let single_chamfer = Outline::polygon(&[
        (0.0, 0.0),
        (0.0, 62.0),
        (2.0, 60.0),
        (100.0, 60.0),
        (100.0, 0.0),
    ]);
    assert!((turn_radius(&single_chamfer, TurnKind::Cut) - 60.0).abs() < 1e-9);

    let chamfered_shaft = Outline::polygon(&[
        (0.0, 0.0),
        (0.0, 58.0),
        (2.0, 60.0),
        (98.0, 60.0),
        (100.0, 58.0),
        (100.0, 0.0),
    ]);
    assert!((turn_radius(&chamfered_shaft, TurnKind::Solid) - 60.0).abs() < 1e-9);

    let cone = Outline::polygon(&[(0.0, 0.0), (0.0, 40.0), (50.0, 20.0), (50.0, 0.0)]);
    assert!((turn_radius(&cone, TurnKind::Cut) - 40.0).abs() < 1e-9);
}

#[test]
fn named_chamfered_bore_resolves_to_true_diameter_in_end_and_side_views() {
    let outline = Outline::polygon(&[
        (0.0, 0.0),
        (0.0, 62.0),
        (2.0, 60.0),
        (98.0, 60.0),
        (100.0, 62.0),
        (100.0, 0.0),
    ]);
    let mut bore = Node::told("revolve", "bore_cut".to_owned(), Vec::new());
    bore.solid = true;
    bore.cut = true;
    bore.poses = vec![Pose::default()];
    bore.pieces = vec![Piece {
        shape: Shape::Turn {
            outline,
            sweep: TAU,
        },
        pose: Pose::default(),
        cut: true,
        trims: Vec::new(),
    }];
    let mut root = Node::told("part", "hub".to_owned(), Vec::new());
    root.poses = vec![Pose::default()];
    root.nodes = vec![bore];
    let form = Form::default();

    let end_seen = Seen {
        root: &root,
        frame: Frame {
            camera: Camera::named("left").unwrap(),
            scale: 1.0,
            turn: 0.0,
        },
        form: &form,
        home: "",
    };
    let end_found = end_seen.find("bore_cut").unwrap();
    assert!(matches!(end_found[0], Feature::Ring { r, .. } if (r - 60.0).abs() < 1e-9));

    let side_seen = Seen {
        root: &root,
        frame: Frame {
            camera: Camera::named("front").unwrap(),
            scale: 1.0,
            turn: 0.0,
        },
        form: &form,
        home: "",
    };
    let side_found = side_seen.find("bore_cut").unwrap();
    assert!(matches!(side_found[0], Feature::Bar { r, .. } if (r - 60.0).abs() < 1e-9));
}
