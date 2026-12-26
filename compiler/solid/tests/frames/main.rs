use arc_solid::{Leaf, Outline, Pose, Shape, V3, slice};

#[test]
fn nested_quarter_turns_preserve_local_points() {
    for (x, y) in [
        (V3::Y, -V3::X),
        (-V3::X, -V3::Y),
        (-V3::Y, V3::X),
        (V3::X, V3::Y),
    ] {
        let outer = Pose::new(V3::new(2., -3., 4.), x, y);
        let inner = Pose::new(V3::new(1., 2., -5.), V3::Z, V3::X);
        for i in -3..=3 {
            for j in -3..=3 {
                let local = V3::new(f64::from(i), f64::from(j), 1.);
                let world = outer.then(&inner).apply(local);
                let expected =
                    outer.at + x * (1. + local.y) + y * (2. + local.z) + V3::Z * (local.x - 5.);
                assert_eq!(world, expected);
                assert_eq!(outer.then(&inner).inverse().apply(world), local);
                let delta = world - outer.then(&inner).at;
                assert_eq!(delta.dot(delta), local.dot(local));
            }
        }
    }
}

#[test]
fn translated_prism_sections_have_the_four_expected_sides() {
    let offset = V3::new(2., -1., 4.);
    let leaf = Leaf::new(
        "block",
        Shape::Extrude {
            outline: Outline::polygon(&[(0., 0.), (5., 0.), (5., 3.), (0., 3.)]),
            length: 10.,
        },
        Pose::shift(offset),
    );
    for x in -2..=12 {
        if x == 0 || x == 10 {
            continue;
        }
        let at = offset + V3::X * f64::from(x);
        let edges = slice(&leaf, at, V3::X);
        if !(0..=10).contains(&x) {
            assert!(edges.is_empty());
            continue;
        }
        let y = V3::Y * 5.;
        let z = V3::Z * 3.;
        assert_eq!(edges.len(), 4);
        for (a, b) in [
            (at, at + y),
            (at + y, at + y + z),
            (at + y + z, at + z),
            (at + z, at),
        ] {
            assert!(edges.iter().any(|edge| {
                let ends = (edge.at(0.), edge.at(1.));
                ends == (a, b) || ends == (b, a)
            }));
        }
    }
}
