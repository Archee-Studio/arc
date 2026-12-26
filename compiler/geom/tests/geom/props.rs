use std::f64::consts::TAU;

use arc_geom::{
    Arc, Circle, Point, Polyline, Segment, Shape, Vertex, extend, fillet, intersections, offset,
    signed_distance, trim,
};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed};

fn config() -> ProptestConfig {
    Config {
        cases: 256,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x6765_6f6d),
        ..Config::default()
    }
}

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn coordinate() -> impl Strategy<Value = f64> {
    -50.0..50.0_f64
}

fn point() -> impl Strategy<Value = Point> {
    (coordinate(), coordinate()).prop_map(|(x, y)| p(x, y))
}

fn simple_shape() -> impl Strategy<Value = Shape> {
    let line = (point(), 2.0..40.0_f64, 0.0..TAU).prop_map(|(a, length, angle)| {
        Shape::Line(Segment::new(
            a,
            p(a.x + length * angle.cos(), a.y + length * angle.sin()),
        ))
    });
    let circle = (point(), 1.0..30.0_f64)
        .prop_map(|(center, radius)| Shape::Circle(Circle { center, radius }));
    let arc = (point(), 1.0..30.0_f64, 0.0..TAU, 0.3..6.0_f64).prop_map(
        |(center, radius, start, span)| {
            Shape::Arc(Arc {
                center,
                radius,
                start,
                end: start + span,
            })
        },
    );
    prop_oneof![line, circle, arc]
}

fn shape() -> impl Strategy<Value = Shape> {
    let polyline = (
        proptest::collection::vec((point(), -1.0..1.0_f64), 2..5),
        any::<bool>(),
    )
        .prop_filter("vertices apart", |(vs, _)| {
            vs.iter()
                .zip(vs.iter().cycle().skip(1))
                .all(|(a, b)| a.0.distance(b.0) > 1.0)
        })
        .prop_map(|(vs, closed)| {
            Shape::Polyline(Polyline {
                vertices: vs
                    .into_iter()
                    .map(|(at, bulge)| Vertex { at, bulge })
                    .collect(),
                closed,
            })
        });
    prop_oneof![simple_shape(), polyline]
}

fn same_set(a: &[Point], b: &[Point]) -> bool {
    a.len() == b.len() && a.iter().all(|x| b.iter().any(|y| x.distance(*y) < 1e-6))
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn intersection_is_symmetric_and_lies_on_both(a in shape(), b in shape()) {
        let (ab, ba) = (intersections(&a, &b), intersections(&b, &a));
        prop_assert!(same_set(&ab, &ba), "{ab:?} against {ba:?}");
        for point in &ab {
            prop_assert!(signed_distance(&a, *point).unwrap().abs() < 1e-6);
            prop_assert!(signed_distance(&b, *point).unwrap().abs() < 1e-6);
        }
    }

    #[test]
    fn offset_is_the_distance_away(base in simple_shape(), fraction in 0.05..0.95_f64, d in -10.0..10.0_f64) {
        let Ok(moved) = offset(&base, d) else {
            return Ok(());
        };
        let sample = match &moved {
            Shape::Line(s) => p(s.a.x + fraction * (s.b.x - s.a.x), s.a.y + fraction * (s.b.y - s.a.y)),
            Shape::Circle(c) => p(c.center.x + c.radius * (fraction * TAU).cos(), c.center.y + c.radius * (fraction * TAU).sin()),
            Shape::Arc(a) => a.point_at(a.start + fraction * a.sweep()),
            Shape::Polyline(_) => return Ok(()),
        };
        let got = signed_distance(&base, sample).unwrap();
        prop_assert!((got - d).abs() < 1e-6, "asked {d}, got {got}");
    }

    #[test]
    fn a_wide_bulge_keeps_its_distance_through_an_offset(
        bulge in (-4.0..-1.0_f64).prop_union(1.0..4.0),
        tail in point(),
        d in 0.5..4.0_f64,
    ) {
        prop_assume!(tail.distance(p(10.0, 0.0)) > 1.0 && tail.distance(p(0.0, 0.0)) > 1.0);
        let path = Shape::Polyline(Polyline {
            vertices: vec![
                Vertex { at: p(0.0, 0.0), bulge: 0.0 },
                Vertex { at: p(10.0, 0.0), bulge },
                Vertex { at: tail, bulge: 0.0 },
            ],
            closed: false,
        });
        let Ok(Shape::Polyline(out)) = offset(&path, d) else {
            return Ok(());
        };
        prop_assume!(out.vertices.len() == 3);
        let chord = tail.distance(p(10.0, 0.0));
        let sweep = 4.0 * bulge.atan();
        let radius = chord / (2.0 * (sweep.abs() / 2.0).sin());
        let rise = radius * (sweep / 2.0).cos();
        let side = if bulge > 0.0 { 1.0 } else { -1.0 };
        let (nx, ny) = (-(tail.y - 0.0) / chord, (tail.x - 10.0) / chord);
        let center = p(
            f64::midpoint(10.0, tail.x) + side * rise * nx,
            f64::midpoint(0.0, tail.y) + side * rise * ny,
        );
        for (i, pair) in out.vertices.windows(2).enumerate() {
            let (a, b) = (pair[0].at, pair[1].at);
            let mid = p(
                f64::midpoint(a.x, b.x) + pair[0].bulge * (b.y - a.y) / 2.0,
                f64::midpoint(a.y, b.y) - pair[0].bulge * (b.x - a.x) / 2.0,
            );
            let got = if i == 0 { mid.y.abs() } else { (mid.distance(center) - radius).abs() };
            prop_assert!((got - d).abs() < 1e-6, "piece {i}: bulge {bulge}, tail {tail:?}, d {d}: {got}");
        }
    }

    #[test]
    fn a_polygon_offsets_inward_by_the_distance(
        sides in 3..9_usize, radius in 5.0..40.0_f64, turn in 0.0..TAU, share in 0.05..0.9_f64,
    ) {
        let vertices: Vec<Vertex> = (0..sides)
            .map(|i| {
                let angle = turn + TAU * f64::from(u32::try_from(i).unwrap_or(0)) / f64::from(u32::try_from(sides).unwrap_or(3));
                Vertex { at: p(radius * angle.cos(), radius * angle.sin()), bulge: 0.0 }
            })
            .collect();
        let inradius = radius * (std::f64::consts::PI / f64::from(u32::try_from(sides).unwrap_or(3))).cos();
        let d = share * inradius;
        let polygon = Shape::Polyline(Polyline { vertices, closed: true });
        let Shape::Polyline(inner) = offset(&polygon, d).unwrap() else { return Ok(()); };
        for pair in inner.vertices.windows(2) {
            let mid = p(f64::midpoint(pair[0].at.x, pair[1].at.x), f64::midpoint(pair[0].at.y, pair[1].at.y));
            let got = signed_distance(&polygon, mid).unwrap();
            prop_assert!((got - d).abs() < 1e-6, "asked {d}, got {got}");
        }
    }

    #[test]
    fn trimming_and_extending_end_on_the_same_boundary(
        a in point(), length in 10.0..40.0_f64, angle in 0.0..TAU,
        t in 0.15..0.85_f64, skew in 0.3..2.8_f64, pick in 0.02..0.98_f64,
    ) {
        prop_assume!((pick - t).abs() > 0.01);
        let at = |fraction| p(a.x + fraction * length * angle.cos(), a.y + fraction * length * angle.sin());
        let end = at(1.0);
        let cross = at(t);
        let (ex, ey) = ((angle + skew).cos(), (angle + skew).sin());
        let edge = Shape::Line(Segment::new(
            p(cross.x - 8.0 * ex, cross.y - 8.0 * ey),
            p(cross.x + 8.0 * ex, cross.y + 8.0 * ey),
        ));

        let target = Shape::Line(Segment::new(a, end));
        let trimmed = trim(&target, std::slice::from_ref(&edge), at(pick)).unwrap();
        let [Shape::Line(rest)] = trimmed.as_slice() else {
            return Err(TestCaseError::fail(format!("expected one trimmed line, got {trimmed:?}")));
        };
        let (from, to) = if pick < t { (cross, end) } else { (a, cross) };
        prop_assert!(rest.a.distance(from) < 1e-6 && rest.b.distance(to) < 1e-6, "{rest:?} from {from:?} to {to:?}");

        let tip = at(t * 0.5);
        let short = Shape::Line(Segment::new(a, tip));
        let grown = extend(&short, &[edge], tip).unwrap();
        let Shape::Line(out) = grown else {
            return Err(TestCaseError::fail(format!("expected a line, got {grown:?}")));
        };
        prop_assert!(out.a.distance(a) < 1e-6 && out.b.distance(cross) < 1e-6, "{out:?} to {cross:?}");
    }

    #[test]
    fn fillet_is_tangent_to_both_lines(
        corner in point(), angle in 0.0..TAU, opening in 0.5..2.6_f64, radius in 0.2..3.0_f64,
    ) {
        let (ua, ub) = ((angle.cos(), angle.sin()), ((angle + opening).cos(), (angle + opening).sin()));
        let (a, b) = (p(corner.x + 20.0 * ua.0, corner.y + 20.0 * ua.1), p(corner.x + 20.0 * ub.0, corner.y + 20.0 * ub.1));
        let first = Shape::Line(Segment::new(corner, a));
        let second = Shape::Line(Segment::new(corner, b));
        let f = fillet(&first, &second, radius, a, b).unwrap();
        let (Shape::Line(fa), Shape::Line(fb)) = (&f.first, &f.second) else { return Ok(()); };
        let arc = f.arc.unwrap();
        let line_distance = |s: &Segment| {
            let (dx, dy) = (s.b.x - s.a.x, s.b.y - s.a.y);
            ((arc.center.x - s.a.x) * dy - (arc.center.y - s.a.y) * dx).abs() / dx.hypot(dy)
        };
        prop_assert!((line_distance(fa) - radius).abs() < 1e-6);
        prop_assert!((line_distance(fb) - radius).abs() < 1e-6);
        let ends = [arc.point_at(arc.start), arc.point_at(arc.end)];
        prop_assert!(ends.iter().any(|e| e.distance(fa.a) < 1e-6) && ends.iter().any(|e| e.distance(fb.a) < 1e-6));
        prop_assert!(fa.b.distance(a) < 1e-6 && fb.b.distance(b) < 1e-6);
    }
}
