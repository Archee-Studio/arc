use std::f64::consts::TAU;

use super::*;
use crate::sight::straight;

fn max_error(original: &[P2], simplified: &[P2]) -> f64 {
    original
        .iter()
        .map(|&p| {
            simplified
                .windows(2)
                .filter_map(|pair| match *pair {
                    [a, b] => Some(segment_dist_sq(p, a, b).sqrt()),
                    _ => None,
                })
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

#[test]
fn closed_ellipse_compresses_within_tolerance() {
    let count = 3_600_u32;
    let rx = 7.2;
    let ry = 13.75;
    let points: Vec<P2> = (0..=count)
        .map(|i| {
            let angle = f64::from(i) * TAU / f64::from(count);
            P2::new(rx * angle.cos(), ry * angle.sin())
        })
        .collect();
    let simplified = simplify_poly(points.clone(), POLY_TOL);
    assert!(
        simplified.len() < 80,
        "expected < 80 vertices, got {}",
        simplified.len()
    );
    assert_eq!(simplified.first(), points.first());
    assert_eq!(simplified.last(), points.last());
    let err = max_error(&points, &simplified);
    assert!(err <= POLY_TOL, "max error {err} > {POLY_TOL}");
}

#[test]
fn collinear_polyline_collapses_to_line() {
    let count = 100_u32;
    let points: Vec<P2> = (0..=count)
        .map(|i| {
            let t = f64::from(i) / f64::from(count);
            P2::new(10.0 + 40.0 * t, -5.0 + 25.0 * t)
        })
        .collect();
    let simplified = simplify_poly(points.clone(), POLY_TOL);
    let endpoints = vec![points[0], points[points.len() - 1]];
    assert_eq!(simplified, endpoints);
    match straight(&points) {
        Some(Path2::Line(a, b)) => {
            assert!(a.to(points[0]) < 1e-9);
            assert!(b.to(points[points.len() - 1]) < 1e-9);
        }
        other => panic!("expected Line, got {other:?}"),
    }
}

#[test]
fn square_keeps_all_four_corners() {
    let corners = [
        P2::new(0.0, 0.0),
        P2::new(10.0, 0.0),
        P2::new(10.0, 10.0),
        P2::new(0.0, 10.0),
        P2::new(0.0, 0.0),
    ];
    let mut points = Vec::new();
    for pair in corners.windows(2) {
        let [a, b] = *pair else { continue };
        for i in 0..25_u32 {
            points.push(a.mix(b, f64::from(i) / 25.0));
        }
    }
    points.push(corners[4]);
    let simplified = simplify_poly(points, POLY_TOL);
    assert_eq!(simplified, corners);
}

#[test]
fn coincident_points_collapse_while_preserving_endpoints() {
    let a = P2::new(0.0, 0.0);
    let b = P2::new(0.0, 0.00002);
    let c = P2::new(5.0, 0.0);
    let d = P2::new(5.0, 0.00003);
    let simplified = simplify_poly(vec![a, b, c, d], POLY_TOL);
    assert_eq!(simplified, vec![a, d]);
}

#[test]
fn projected_tilted_arc_fits_single_ellipse_without_biarcs() {
    use arc_solid::{Curve, V3};

    use crate::camera::Camera;
    use crate::fit::settle;
    use crate::flat::Ink;
    use crate::sight::project;

    let Some(camera) = Camera::named("iso") else {
        panic!("expected iso camera");
    };
    let curve = Curve::Arc {
        center: V3::default(),
        u: V3::new(15.0, 0.0, 0.0),
        v: V3::new(0.0, 15.0, 0.0),
        sweep: TAU,
    };
    let Some(raw) = project(&curve, &camera, 0.0, 1.0) else {
        panic!("expected projected path");
    };
    assert!(matches!(raw, Path2::Poly(_)), "expected Poly, got {raw:?}");
    let mut strokes = vec![Stroke {
        ink: Ink::Outline,
        path: raw,
    }];
    settle(&mut strokes);
    assert!(
        matches!(strokes[0].path, Path2::Ellipse { .. }),
        "expected single Ellipse, got {:?}",
        strokes[0].path
    );
}

#[test]
fn surviving_dense_polyline_compresses_in_settle_and_export() {
    use crate::flat::Ink;
    use crate::print::{Step, traced};

    let count = 3_600_u32;
    let rx = 7.2;
    let ry = 13.75;
    let points: Vec<P2> = (0..=count)
        .map(|i| {
            let angle = f64::from(i) * TAU / f64::from(count);
            P2::new(rx * angle.cos(), ry * angle.sin())
        })
        .collect();
    let dense = Path2::Poly(points.clone());
    let mut strokes = vec![Stroke {
        ink: Ink::Thin,
        path: dense.clone(),
    }];
    simplify(&mut strokes);
    let Path2::Poly(kept) = &strokes[0].path else {
        panic!("expected Poly, got {:?}", strokes[0].path);
    };
    assert!(
        kept.len() <= 60,
        "expected <= 60 points, got {}",
        kept.len()
    );
    assert!(max_error(&points, kept) <= POLY_TOL);

    let steps = traced(&dense);
    let lines = steps
        .iter()
        .filter(|step| matches!(step, Step::Line(_)))
        .count();
    assert!(lines < 60, "expected < 60 exported lines, got {lines}");
}
