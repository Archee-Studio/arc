use super::{Detail, skin};
use arc_solid::{Leaf, Outline, Pose, Shape};

#[test]
fn zero_sweep_turned_skin_with_fair_stays_finite() {
    let shape = Shape::Turn {
        outline: Outline::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (0.0, 5.0)]),
        sweep: 0.0,
    };
    let leaf = Leaf::new("s", shape, Pose::default());
    let detail = Detail {
        sag: 0.02,
        fair: true,
    };
    let out = skin(&leaf, 5.0, detail);
    assert!(
        out.points
            .iter()
            .all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
    );
}
