use super::{Outline, Vertex};

#[test]
fn arcs_count_in_and_out() {
    let circle = Outline::circle(1.0, 2.0, 3.0);
    assert!(circle.contains(1.0, 4.99));
    assert!(circle.contains(3.9, 2.0));
    assert!(!circle.contains(1.0, 5.01));
    let (low, high) = circle.bounds();
    assert!((low.1 + 1.0).abs() < 1e-9 && (high.1 - 5.0).abs() < 1e-9);
    let corner = |x: f64, y: f64, bulge: f64| Vertex { x, y, bulge };
    let notch = Outline {
        vertices: vec![
            corner(0.0, 0.0, 0.0),
            corner(10.0, 0.0, 0.0),
            corner(10.0, 10.0, -(std::f64::consts::FRAC_PI_8.tan())),
            corner(0.0, 0.0, 0.0),
        ],
    };
    assert!(!notch.contains(5.0, 5.0 - 1e-3));
    assert!(notch.contains(9.0, 1.0));
}

#[test]
fn chords_guard_non_positive_and_non_finite_sag() {
    let circle = Outline::circle(0.0, 0.0, 10.0);
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e-20] {
        let segs = circle.chords(bad);
        assert_eq!(segs.len(), 2);
    }
}

#[test]
fn zero_length_edge_normal_is_finite() {
    let edge = super::Edge {
        a: (3.0, 4.0),
        b: (3.0, 4.0),
        bulge: 0.0,
        kind: crate::kind::FeatureKind::Plain,
    };
    let (nx, ny) = edge.normal(0.5);
    assert!(nx.is_finite() && ny.is_finite());
    assert!((nx.hypot(ny) - 1.0).abs() < 1e-12);
}
