use super::*;

fn kept(ends: [(f64, f64); 2]) -> Vec<Stroke> {
    let line = |a: (f64, f64), b: (f64, f64)| Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
    };
    let strokes = vec![
        line((0.0, 0.0), (13.0, 0.0)),
        line((ends[0].0, 0.6), (ends[1].0, 0.6)),
        line((0.0, 0.6), (0.0, 5.0)),
    ];
    let owners: Vec<Owner> = vec![Some(Arc::from("part")); 3];
    spread(strokes, &owners).0
}

fn length_at(strokes: &[Stroke], y: f64) -> f64 {
    strokes
        .iter()
        .filter_map(|s| match s.path {
            Path2::Line(a, b) if (a.y - y).abs() < 1e-6 && (b.y - y).abs() < 1e-6 => Some(a.to(b)),
            _ => None,
        })
        .sum()
}

#[test]
fn the_circle_of_a_small_chamfer_is_left_out_beside_the_edge() {
    let ring = |radius: f64, sweep: f64| Stroke {
        ink: Ink::Outline,
        path: Path2::Arc {
            center: P2::default(),
            radius,
            from: 0.0,
            sweep,
        },
    };
    let left = |strokes: Vec<Stroke>| {
        let owners = vec![Some(Arc::from("wheel")); strokes.len()];
        spread(strokes, &owners).0.len()
    };
    let full = 2.0 * PI;
    assert_eq!(left(vec![ring(50.0, full), ring(49.5, full)]), 1);
    assert_eq!(left(vec![ring(50.0, full), ring(48.0, full)]), 2);
    assert_eq!(left(vec![ring(50.0, 1.0), ring(49.5, full)]), 2);
}

#[test]
fn a_shorter_line_between_two_slanted_ends_stays() {
    let out = kept([(0.65, 0.0), (12.35, 0.0)]);
    assert!((length_at(&out, 0.6) - 11.7).abs() < 1e-6);
}

#[test]
fn a_line_as_long_as_its_neighbour_is_a_double() {
    let out = kept([(0.0, 0.0), (13.0, 0.0)]);
    assert!(length_at(&out, 0.6) < 1e-6);
}

#[test]
fn a_line_that_runs_past_its_round_ends_where_the_round_begins() {
    let line = |a: (f64, f64), b: (f64, f64)| Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
    };
    let round = Stroke {
        ink: Ink::Outline,
        path: Path2::Arc {
            center: P2::new(0.0, -30.0),
            radius: 30.0,
            from: std::f64::consts::FRAC_PI_2,
            sweep: std::f64::consts::FRAC_PI_2,
        },
    };
    let strokes = vec![line((60.0, 0.0), (-5.0, 0.0)), line((-5.0, 0.0), (-5.0, -0.42)), round];
    let owners: Vec<Owner> = vec![Some(Arc::from("part")); 3];
    let out = spread(strokes, &owners).0;
    assert_eq!(out.len(), 2);
    assert!((length_at(&out, 0.0) - 60.0).abs() < 1e-6);
}
#[test]
fn a_short_hidden_line_that_ends_in_the_open_is_left_out() {
    let line = |ink: Ink, ends: [(f64, f64); 2]| {
        let [a, b] = ends.map(|(x, y)| P2::new(x, y));
        Stroke { ink, path: Path2::Line(a, b) }
    };
    let foot = line(Ink::Outline, [(0.0, 0.0), (40.0, 0.0)]);
    let count = |high: f64| {
        let strokes = vec![foot.clone(), line(Ink::Hidden, [(10.0, 0.0), (10.0, high)])];
        spread(strokes, &[None, None]).0.len()
    };
    assert_eq!((count(6.0), count(30.0)), (1, 2));
    let roof = line(Ink::Outline, [(0.0, 6.0), (40.0, 6.0)]);
    let strokes = vec![foot.clone(), roof, line(Ink::Hidden, [(10.0, 0.0), (10.0, 6.0)])];
    assert_eq!(spread(strokes, &[None, None, None]).0.len(), 3);
}

#[test]
fn a_hidden_line_past_a_hidden_arc_trims_to_the_arc_tangent() {
    let line = |a: (f64, f64), b: (f64, f64)| Stroke {
        ink: Ink::Hidden,
        path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
    };
    let corner = Stroke {
        ink: Ink::Hidden,
        path: Path2::Arc {
            center: P2::new(13.2, 13.2),
            radius: 13.2,
            from: -std::f64::consts::FRAC_PI_2,
            sweep: -std::f64::consts::FRAC_PI_2,
        },
    };
    let strokes = vec![
        line((100.0, 0.0), (0.0, 0.0)),
        line((0.0, 11.73), (0.0, 80.0)),
        line((10.0, 50.0), (55.0, 50.0)),
        corner.clone(),
    ];
    let owners = vec![Some(Arc::from("wall")); strokes.len()];
    let out = spread(strokes, &owners).0;
    let top = out.iter().find_map(|s| match s.path {
        Path2::Line(a, b) if a.y.abs() < 1e-6 && b.y.abs() < 1e-6 => Some((a.x, b.x)),
        _ => None,
    });
    assert_eq!(top.map(|(a, b)| (a.round(), b.round())), Some((100.0, 13.0)));
    let left = out.iter().find_map(|s| match s.path {
        Path2::Line(a, b) if a.x.abs() < 1e-6 && b.x.abs() < 1e-6 => Some((a.y, b.y)),
        _ => None,
    });
    assert_eq!(left.map(|(a, b)| (a.round(), b.round())), Some((13.0, 80.0)));
    let far = out.iter().find_map(|s| match s.path {
        Path2::Line(a, b) if (a.y - 50.0).abs() < 1e-6 => Some((a.x, b.x)),
        _ => None,
    });
    assert_eq!(far, Some((10.0, 55.0)));
    assert!(out.iter().all(|s| s.path.length() > SAME));
}

#[test]
fn a_clipped_chamfer_line_with_a_connecting_diagonal_stays() {
    let line = |a: (f64, f64), b: (f64, f64)| Stroke {
        ink: Ink::Outline,
        path: Path2::Line(P2::new(a.0, a.1), P2::new(b.0, b.1)),
    };
    let with_diag = vec![
        line((0.667, 0.0), (100.0, 0.0)),
        line((0.0, 0.667), (28.0, 0.667)),
        line((0.667, 0.0), (0.0, 0.667)),
        line((0.0, 0.667), (0.0, 30.0)),
    ];
    let owners = vec![Some(Arc::from("wheel")); with_diag.len()];
    let out = spread(with_diag, &owners).0;
    assert!((length_at(&out, 0.667) - 28.0).abs() < 1e-6);

    let high_diag = vec![
        line((0.0, 0.0), (85.0, 0.0)),
        line((63.0, 0.667), (85.667, 0.667)),
        line((85.0, 0.0), (85.667, 0.667)),
        line((85.667, 0.667), (85.667, 60.0)),
    ];
    let owners = vec![Some(Arc::from("wheel")); high_diag.len()];
    let out = spread(high_diag, &owners).0;
    assert!((length_at(&out, 0.667) - 22.667).abs() < 1e-6);

    let without_diag = vec![
        line((0.667, 0.0), (100.0, 0.0)),
        line((0.0, 0.667), (28.0, 0.667)),
        line((0.0, 0.667), (0.0, 30.0)),
    ];
    let owners = vec![Some(Arc::from("wheel")); without_diag.len()];
    let out = spread(without_diag, &owners).0;
    assert!(length_at(&out, 0.667) < 1e-6);
}
