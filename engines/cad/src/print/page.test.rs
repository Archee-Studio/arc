use super::{Mark, Step, hatch, traced};
use crate::flat::{P2, Path2};
use crate::paper::Hatch;

#[test]
fn a_circle_becomes_four_curves() {
    let steps = traced(&Path2::Arc {
        center: P2::new(5.0, 5.0),
        radius: 10.0,
        from: 0.0,
        sweep: std::f64::consts::TAU,
    });
    let curves: Vec<_> = steps
        .iter()
        .filter_map(|step| match step {
            Step::Curve(a, _, end) => Some((*a, *end)),
            _ => None,
        })
        .collect();
    assert_eq!(curves.len(), 4);
    assert!(curves[0].0.to(P2::new(15.0, 5.0 + 5.522_847)) < 1e-5);
    assert!(curves[0].1.to(P2::new(5.0, 15.0)) < 1e-9);
}

#[test]
fn hatch_lines_stay_inside_and_skip_the_hole() {
    let square = |half: f64| {
        [(-half, -half), (half, -half), (half, half), (-half, half)]
            .map(|(x, y)| (P2::new(x, y), 0.0))
            .to_vec()
    };
    let mut out = Vec::new();
    hatch(
        &Hatch {
            loops: vec![square(10.0), square(5.0)],
            turn: 0.0,
            gap: 2.0,
            cross: false,
            phase: 0.0,
            origin: P2::default(),
        },
        0.25,
        &mut out,
    );
    let long: f64 = out
        .iter()
        .map(|mark| match mark {
            Mark::Line { steps, .. } => match steps.as_slice() {
                [Step::Move(a), Step::Line(b)] => a.to(*b),
                _ => 0.0,
            },
            _ => 0.0,
        })
        .sum();
    assert_eq!(out.len(), 15);
    assert!((long - 150.0).abs() < 1e-6, "{long}");
}

#[test]
fn traced_handles_non_finite_arc_sweep_without_hanging() {
    for sweep in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
        let steps = traced(&Path2::Arc {
            center: P2::default(),
            radius: 10.0,
            from: 0.0,
            sweep,
        });
        assert_eq!(steps.len(), 1);
    }
}
