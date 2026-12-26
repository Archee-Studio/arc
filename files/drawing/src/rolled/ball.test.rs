use std::rc::Rc;

use arc_geom::Point;

use super::balls;
use crate::rolled::flat::{Flat, Shape};

fn arc(top: usize, [from, to]: [f64; 2]) -> Flat {
    let points = (0..=8).map(|step| {
        let (sin, cos) = (to - from)
            .mul_add(f64::from(step) / 8.0, from)
            .to_radians()
            .sin_cos();
        Point::new(2.0f64.mul_add(cos, 10.0), 2.0f64.mul_add(sin, 5.0))
    });
    Flat {
        top,
        nested: false,
        handle: Rc::from("A"),
        shape: Shape::Other,
        points: points.collect(),
    }
}

#[test]
fn arcs_that_close_a_circle_are_one_ball() {
    let halves = [arc(0, [90.0, 270.0]), arc(1, [270.0, 450.0])];
    let found = balls(&halves);
    let [(first, centre, radius)] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert_eq!(*first, 0);
    assert!((centre.x - 10.0).hypot(centre.y - 5.0) < 1e-9 && (radius - 2.0).abs() < 1e-9);
    let again = [arc(0, [90.0, 270.0]), arc(1, [100.0, 260.0])];
    assert!(balls(&again).is_empty() && balls(&halves[..1]).is_empty());
}
