use acadrust::types::Vector3;

use super::curve;

#[test]
fn a_curve_passes_through_its_points_and_has_the_knots_of_a_cubic() {
    let points: Vec<Vector3> = (0..9)
        .map(|index| f64::from(index) * 0.2)
        .map(|turn| Vector3::new(10.0 * turn.cos(), 10.0 * turn.sin(), 0.0))
        .collect();
    let made = curve(&points).unwrap();
    assert_eq!(made.knots.len(), made.control_points.len() + 4);
    for (index, point) in points.iter().enumerate() {
        let own = made.control_points[index * 3];
        assert!((own.x - point.x).hypot(own.y - point.y) < 1e-9);
    }
    for bend in &made.control_points {
        assert!((bend.x.hypot(bend.y) - 10.0).abs() < 0.12);
    }
    assert!(curve(&points[..3]).is_none());
}

#[test]
fn a_sharp_corner_polyline_stays_a_polyline() {
    let box_loop = [
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(10.0, 0.0, 0.0),
        Vector3::new(10.0, 10.0, 0.0),
        Vector3::new(0.0, 10.0, 0.0),
        Vector3::new(0.0, 0.0, 0.0),
    ];
    assert!(curve(&box_loop).is_none());
}
