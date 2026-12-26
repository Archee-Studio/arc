use super::{Ease, flat, rounded_tagged};

#[test]
fn negative_corner_radius_is_rejected() {
    let pts = [
        (flat(0.0, 0.0), Ease::Round(-3.0)),
        (flat(20.0, 0.0), Ease::Round(0.0)),
        (flat(20.0, 20.0), Ease::Round(0.0)),
    ];
    assert!(rounded_tagged(&pts).is_err());
}
