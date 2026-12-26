use std::f64::consts::FRAC_PI_2;

use super::{DrawOp, HatchSpec, Xform, transform_ops};
use crate::flat::{P2, Path2, bow};

#[test]
fn reflected_loop_keeps_arc_bulge_matching_reflected_edge() {
    let bulge = (FRAC_PI_2 * 0.25).tan();
    let p0 = P2::new(0.0, 1.0);
    let p1 = P2::new(1.0, 0.0);
    let p2 = P2::new(1.0, 2.0);
    let ops = vec![DrawOp::Hatch {
        loops: vec![vec![(p0, bulge), (p1, 0.0), (p2, 0.0)]],
        spec: HatchSpec {
            gap: 2.0,
            turn: 0.0,
            cross: false,
            solid: false,
        },
    }];
    let xf = Xform::flip_y();
    let mut out = Vec::new();
    transform_ops(&ops, xf, &mut out);
    let Some(DrawOp::Hatch { loops, .. }) = out.first() else {
        panic!("expected hatch op");
    };
    let ring = &loops[0];
    let arc_idx = ring
        .iter()
        .position(|(_, b)| b.abs() > 1e-6)
        .expect("expected curved edge");
    let (a, b_val) = ring[arc_idx];
    let (c, _) = ring[(arc_idx + 1) % ring.len()];
    let arc = bow(a, c, b_val);
    let Path2::Arc { center, radius, .. } = arc else {
        panic!("expected arc path");
    };
    let mid = arc.at(0.5);
    let expected = xf.apply(bow(p0, p1, bulge).at(0.5));
    assert!(center.to(P2::new(1.0, -1.0)) < 1e-9);
    assert!((radius - 1.0).abs() < 1e-9);
    assert!(mid.to(expected) < 1e-9);
}

#[test]
fn reflected_ellipse_negates_from_and_sweep_so_arc_matches_reflection() {
    let ellipse = Path2::Ellipse {
        center: P2::new(10.0, 5.0),
        major: P2::new(8.0, 0.0),
        ratio: 0.5,
        from: 0.6,
        sweep: 1.4,
    };
    for xf in [Xform::flip_x(), Xform::flip_y()] {
        let ops = vec![DrawOp::Stroke {
            stroke: crate::flat::Stroke {
                ink: crate::flat::Ink::Outline,
                path: ellipse.clone(),
            },
            past: 0.0,
        }];
        let mut out = Vec::new();
        transform_ops(&ops, xf, &mut out);
        let Some(DrawOp::Stroke { stroke, .. }) = out.first() else {
            panic!("expected stroke op");
        };
        for t in [0.0, 0.5, 1.0] {
            let got = stroke.path.at(t);
            let want = xf.apply(ellipse.at(t));
            assert!(got.to(want) < 1e-9, "t={t}: got {got:?}, want {want:?}");
        }
    }
}

#[test]
fn vertex_spec_ignores_non_finite_bulge() {
    let pt = |x: f64, y: f64, bulge: f64| {
        arc_design::Value::Record(vec![
            (
                "at".to_owned(),
                arc_design::Value::List(vec![
                    arc_design::Value::Number(arc_design::Quantity::length(x)),
                    arc_design::Value::Number(arc_design::Quantity::length(y)),
                ]),
            ),
            (
                "bulge".to_owned(),
                arc_design::Value::Number(arc_design::Quantity::plain(bulge)),
            ),
        ])
    };
    let line = arc_design::Value::Record(vec![(
        "line".to_owned(),
        arc_design::Value::List(vec![pt(0.0, 0.0, f64::NAN), pt(10.0, 0.0, 0.0)]),
    )]);
    let layer =
        super::super::geom::eval_items(&arc_design::Value::List(vec![line]), Xform::default());
    assert_eq!(layer.ops.len(), 1);
    assert!(matches!(
        &layer.ops[0],
        DrawOp::Stroke {
            stroke: crate::flat::Stroke {
                path: Path2::Line(_, _),
                ..
            },
            ..
        }
    ));
}
