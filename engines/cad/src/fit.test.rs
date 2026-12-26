use super::*;

fn sampled(count: u32, at: impl Fn(f64) -> P2) -> Vec<P2> {
    (0..=count)
        .map(|step| at(f64::from(step) / f64::from(count)))
        .collect()
}

#[test]
fn a_tilted_circle_is_a_true_ellipse() {
    let want = Path2::Ellipse {
        center: P2::new(40.0, -7.0),
        major: P2::new(12.0, 9.0),
        ratio: 0.37,
        from: 0.4,
        sweep: 2.1,
    };
    let found = exact(&Path2::Poly(sampled(64, |t| want.at(t))));
    assert!(matches!(found, Path2::Ellipse { .. }), "{found:?}");
    for step in 0..=20 {
        let t = f64::from(step) / 20.0;
        assert!(found.at(t).to(want.at(t)) < 1e-6);
    }
}

#[test]
fn a_free_curve_becomes_few_tangent_arcs() {
    let points = sampled(72, |t| P2::new(60.0 * t, 8.0 * (3.0 * t).sin()));
    let found = bend(&points);
    assert!(found.len() < 24, "{} vertices", found.len());
    let pieces: Vec<Path2> = bows(&found).collect();
    for p in &points {
        let gap = pieces
            .iter()
            .map(|piece| off(piece, *p))
            .fold(f64::MAX, f64::min);
        assert!(gap < 2.0 * CLOSE);
    }
    for pair in pieces.windows(2) {
        let [a, b] = pair else { continue };
        let turn = lean(a.at(0.999).way(a.at(1.0)), b.at(0.0).way(b.at(0.001)));
        assert!(turn.abs() < 2e-3, "a kink of {turn}");
    }
}

#[test]
fn a_corner_stays_sharp() {
    let mut points = sampled(10, |t| P2::new(10.0 * t, 0.0));
    points.extend(sampled(10, |t| P2::new(10.0, 10.0 * t)));
    assert_eq!(bend(&points).len(), 3);
}
