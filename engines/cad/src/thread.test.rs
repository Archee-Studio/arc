use std::f64::consts::TAU;

use super::{TIP, Thread, clamp_span, shaped};
use arc_solid::{Body, Leaf, Outline, Pose, Shape};

#[test]
fn clamp_span_trims_root_and_ring_against_chamfers() {
    let outline = Outline::polygon(&[
        (0.0, 0.0),
        (0.0, 4.0),
        (1.0, 5.0),
        (89.0, 5.0),
        (90.0, 4.0),
        (90.0, 0.0),
    ]);
    let minor = 4.188;
    let root = clamp_span(&outline, (0.0, 90.0), minor);
    assert!((root.0 - 0.188).abs() < 1e-6, "{root:?}");
    assert!((root.1 - 89.812).abs() < 1e-6, "{root:?}");
    let ring = clamp_span(&outline, (0.0, 90.0), 5.0);
    assert!((ring.0 - 1.0).abs() < 1e-6, "{ring:?}");
    assert!((ring.1 - 89.0).abs() < 1e-6, "{ring:?}");
}

#[test]
fn blind_thread_drill_cone_uses_120_degree_point() {
    let stock = Outline::polygon(&[(0.0, 0.0), (30.0, 0.0), (30.0, 20.0), (0.0, 20.0)]);
    let bore = Outline::polygon(&[(0.0, 0.0), (20.0, 0.0), (20.0, 5.0), (0.0, 5.0)]);
    let body = Body {
        path: "block".to_owned(),
        leaves: vec![
            Leaf::new(
                "block.body",
                Shape::Turn {
                    outline: stock,
                    sweep: TAU,
                },
                Pose::default(),
            ),
            Leaf::new(
                "block.bore",
                Shape::Turn {
                    outline: bore,
                    sweep: TAU,
                },
                Pose::default(),
            )
            .hole(),
        ],
    };
    let minor = 8.5;
    let thread = Thread {
        path: "block.bore".to_owned(),
        label: "M10".to_owned(),
        hole: true,
        length: 15.0,
        whole: 20.0,
        mouth: (0.0, 20.0),
        poses: vec![Pose::default()],
        major: 5.0,
        minor: minor / 2.0,
        pitch: 1.5,
        spans: vec![(0.0, 15.0)],
        root_spans: vec![(0.0, 15.0)],
        ring_spans: vec![(0.0, 15.0)],
        tip: true,
    };
    let out = shaped(&[body], &[thread]);
    let cone = out[0].leaves.last().unwrap();
    let wanted = (minor / 2.0) / 60.0_f64.to_radians().tan();
    assert!((TIP - 60.0).abs() < 1e-9);
    let bounds = cone.shape.outline().bounds();
    assert!(
        ((bounds.1.0 - bounds.0.0) - wanted).abs() < 1e-9,
        "{bounds:?}"
    );
}
