use super::{Loft, grown, lofted};
use crate::FINE;
use arc_solid::{Body, Leaf, Outline, Pose, Shape};

#[test]
fn degenerate_loft_and_grown_inputs_stay_finite() {
    let shape = Shape::Turn {
        outline: Outline::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (0.0, 5.0)]),
        sweep: std::f64::consts::TAU,
    };
    let leaf = Leaf::new("r", shape, Pose::default());
    let body = Body {
        path: "b".to_owned(),
        leaves: vec![leaf.clone()],
    };
    let loft = Loft {
        section: vec![(0.0, 0.0), (5.0, 0.0), (5.0, 5.0), (0.0, 5.0)],
        rate: 0.0,
        at: 5.0,
        apex: Some(5.0),
        turn: 0.0,
    };
    let skin = lofted(&loft, &leaf, FINE);
    assert!(
        skin.points
            .iter()
            .all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
    );

    let zero_edge_shape = Shape::Turn {
        outline: Outline::polygon(&[(0.0, 0.0), (0.0, 0.0), (10.0, 0.0), (10.0, 5.0)]),
        sweep: std::f64::consts::TAU,
    };
    let zero_leaf = Leaf::new("z", zero_edge_shape, Pose::default());
    let made = grown(&body, &zero_leaf).unwrap();
    let Shape::Turn { outline, .. } = made.shape else {
        panic!("expected Turn");
    };
    assert!(
        outline
            .vertices
            .iter()
            .all(|v| v.x.is_finite() && v.y.is_finite())
    );
}
