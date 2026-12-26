use super::off;
use crate::flat::{P2, Path2};

#[test]
fn clockwise_arc_touches_curve_without_false_fault() {
    let arc = Path2::Arc {
        center: P2::new(0.0, 0.0),
        radius: 10.0,
        from: std::f64::consts::FRAC_PI_2,
        sweep: -std::f64::consts::FRAC_PI_2,
    };
    let tip = P2::new(
        10.0 * std::f64::consts::FRAC_PI_4.cos(),
        10.0 * std::f64::consts::FRAC_PI_4.sin(),
    );
    assert!(off(tip, &arc) < 1e-6);
    assert!(off(P2::new(-10.0, 0.0), &arc) > 1.0);
}
