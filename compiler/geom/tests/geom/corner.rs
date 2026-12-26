use arc_geom::{GeomError, Point, Segment, Shape, chamfer, fillet};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn line(x0: f64, y0: f64, x1: f64, y1: f64) -> Shape {
    Shape::Line(Segment::new(p(x0, y0), p(x1, y1)))
}

#[test]
fn regression_a_non_finite_pick_is_refused() {
    let a = line(0.0, 0.0, 10.0, 0.0);
    let b = line(0.0, 0.0, 0.0, 10.0);
    let bad = Some(GeomError::BadShape("pick"));
    for pick in [p(f64::NAN, 0.0), p(0.0, f64::INFINITY)] {
        assert_eq!(fillet(&a, &b, 2.0, pick, p(0.0, 5.0)).err(), bad);
        assert_eq!(fillet(&a, &b, 2.0, p(5.0, 0.0), pick).err(), bad);
        assert_eq!(chamfer(&a, &b, 2.0, 2.0, pick, p(0.0, 5.0)).err(), bad);
        assert_eq!(chamfer(&a, &b, 2.0, 2.0, p(5.0, 0.0), pick).err(), bad);
    }
}
