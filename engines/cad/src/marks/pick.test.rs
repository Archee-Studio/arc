use std::f64::consts::TAU;

use super::{Shape, choose};
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::marks::ask::Asked;
use crate::marks::form::Form;

fn rect_strokes(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Stroke> {
    let corners = [
        P2::new(x0, y0),
        P2::new(x1, y0),
        P2::new(x1, y1),
        P2::new(x0, y1),
    ];
    (0..4)
        .map(|i| Stroke {
            ink: Ink::Outline,
            path: Path2::Line(corners[i], corners[(i + 1) % 4]),
        })
        .collect()
}

fn full_circle(cx: f64, cy: f64, r: f64) -> Stroke {
    Stroke {
        ink: Ink::Outline,
        path: Path2::Arc {
            center: P2::new(cx, cy),
            radius: r,
            from: 0.0,
            sweep: TAU,
        },
    }
}

#[test]
fn choose_prioritizes_envelope_center_distance_and_concentric_bores() {
    let mut strokes = rect_strokes(0.0, 0.0, 200.0, 100.0);
    strokes.push(full_circle(50.0, 50.0, 20.0));
    strokes.push(full_circle(50.0, 50.0, 32.0));
    strokes.push(full_circle(140.0, 50.0, 25.0));
    let form = Form::read(&strokes);
    let choice = choose(&form, &|_| true, (Asked::default(), true), &[]);

    let has_len = |want: f64| {
        choice
            .picks
            .iter()
            .any(|p| matches!(p.shape, Shape::Along { .. }) && (p.value - want).abs() < 0.05)
    };
    let has_dia = |want: f64| {
        choice.picks.iter().any(|p| {
            matches!(p.shape, Shape::Ring { whole: true, .. }) && (p.value - want).abs() < 0.05
        })
    };

    assert!(has_len(200.0), "missing overall width 200");
    assert!(has_len(100.0), "missing overall height 100");
    assert!(has_len(90.0), "missing center-to-center distance 90");
    assert!(has_dia(40.0), "missing inner concentric bore Ø40");
    assert!(has_dia(64.0), "missing outer concentric seat Ø64");
    assert!(has_dia(50.0), "missing second shaft bore Ø50");
}
