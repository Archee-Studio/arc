use std::f64::consts::TAU;

use arc_solid::{Body, Last, Leaf, Outline, Pose, Shade, Shape, V3, Vertex};
use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use proptest::test_runner::RngSeed;

fn bits(spans: &[(f64, f64)]) -> Vec<(u64, u64)> {
    spans
        .iter()
        .map(|&(a, b)| (a.to_bits(), b.to_bits()))
        .collect()
}

fn outline_from(radii: &[f64], bulges: &[f64], shift: (f64, f64)) -> Outline {
    let count = radii.len();
    let vertices = radii
        .iter()
        .enumerate()
        .map(|(i, &r)| {
            let angle = TAU * f64::from(u32::try_from(i).unwrap_or(0))
                / f64::from(u32::try_from(count).unwrap_or(1));
            let bulge = bulges.get(i).copied().unwrap_or(0.0);
            Vertex {
                x: r.mul_add(angle.cos(), shift.0),
                y: r.mul_add(angle.sin(), shift.1),
                bulge,
            }
        })
        .collect();
    Outline { vertices }
}

fn prism(radius: f64, length: f64) -> Shape {
    Shape::Extrude {
        outline: Outline::circle(0.0, 0.0, radius),
        length,
    }
}

fn drum(inner: f64, outer: f64, length: f64, sweep: f64) -> Shape {
    Shape::Turn {
        outline: Outline::polygon(&[(0.0, inner), (length, inner), (length, outer), (0.0, outer)]),
        sweep,
    }
}

fn ref_blocks(bodies: &[Body], p: V3, toward: V3, beside: Option<&str>) -> bool {
    bodies
        .iter()
        .any(|body| beside != Some(body.path.as_str()) && body.blocks(p, toward))
}

fn ref_front(bodies: &[Body], index: usize, from: V3, toward: V3) -> bool {
    let Some(target) = bodies.get(index) else {
        return false;
    };
    let own = target
        .spans(from, -toward)
        .first()
        .map_or(f64::INFINITY, |span| span.0);
    own.is_finite()
        && bodies.iter().enumerate().all(|(other, body)| {
            if other == index {
                return true;
            }
            let hit = body
                .spans(from, -toward)
                .first()
                .map_or(f64::INFINITY, |span| span.0);
            hit > own - 1e-4
        })
}

type Spec = (f64, f64, f64, f64, f64, f64, u8);

fn scene(specs: &[Spec]) -> Vec<Body> {
    specs
        .iter()
        .enumerate()
        .map(|(i, &(ox, oy, oz, angle, radius, length, kind))| {
            let pose = Pose::shift(V3::new(ox, oy, oz)).then(&Pose::about_x(angle));
            let main = Leaf::new("m", prism(radius, length), pose);
            let cut = Leaf::new(
                "c",
                prism(radius * 0.45, length * 1.5),
                pose.then(&Pose::shift(V3::new(-length * 0.25, 0.0, 0.0))),
            )
            .hole();
            let leaves = match kind % 4 {
                0 => vec![main],
                1 => vec![main, cut],
                2 => vec![cut, main],
                _ => vec![cut],
            };
            Body {
                path: format!("b{i}"),
                leaves,
            }
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 48,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x736f_6c69),
        ..ProptestConfig::default()
    })]

    #[test]
    fn leaf_ring_matches_outline_contains(
        radii in vec(2.0_f64..25.0, 3..=24),
        bulges in vec(-0.8_f64..0.8, 3..=24),
        sx in -10.0_f64..10.0,
        sy in -10.0_f64..10.0,
        points in vec((-40.0_f64..40.0, -40.0_f64..40.0), 1..=24),
    ) {
        let outline = outline_from(&radii, &bulges, (sx, sy));
        let shape = Shape::Extrude {
            outline: outline.clone(),
            length: 10.0,
        };
        let leaf = Leaf::new("p", shape.clone(), Pose::default());
        for (x, y) in points {
            let p = V3::new(5.0, x, y);
            prop_assert_eq!(leaf.contains(p), outline.contains(x, y));
            prop_assert_eq!(leaf.contains(p), shape.contains(p));
        }
    }

    #[test]
    fn turned_ring_matches_outline_contains(
        radii in vec(2.0_f64..15.0, 3..=16),
        bulges in vec(-0.7_f64..0.7, 3..=16),
        points in vec((-20.0_f64..20.0, 0.5_f64..25.0, -3.0_f64..3.0), 1..=20),
    ) {
        let outline = outline_from(&radii, &bulges, (0.0, 18.0));
        let shape = Shape::Turn {
            outline: outline.clone(),
            sweep: TAU,
        };
        let leaf = Leaf::new("t", shape.clone(), Pose::default());
        for (x, r, angle) in points {
            let p = V3::new(x, r * angle.cos(), r * angle.sin());
            prop_assert_eq!(leaf.contains(p), outline.contains(x, p.y.hypot(p.z)));
            prop_assert_eq!(leaf.contains(p), shape.contains(p));
        }
    }

    #[test]
    fn spans_are_repeatable_and_match_body(
        inner in 0.5_f64..6.0,
        gap in 2.0_f64..12.0,
        length in 5.0_f64..30.0,
        sweep_frac in 0.25_f64..=1.0,
        rays in vec(
            (
                -35.0_f64..35.0,
                -35.0_f64..35.0,
                -35.0_f64..35.0,
                -1.0_f64..1.0,
                -1.0_f64..1.0,
                -1.0_f64..1.0,
            ),
            1..=16,
        ),
    ) {
        let shape = drum(inner, inner + gap, length, TAU * sweep_frac);
        let body = Body {
            path: "d".to_owned(),
            leaves: vec![Leaf::new("l", shape.clone(), Pose::default())],
        };
        for (fx, fy, fz, wx, wy, wz) in rays {
            let raw = V3::new(wx, wy, wz);
            if raw.size() < 1e-3 {
                continue;
            }
            let (from, way) = (V3::new(fx, fy, fz), raw.unit());
            let first = shape.spans(from, way);
            let second = shape.spans(from, way);
            let wrapped = body.spans(from, way);
            prop_assert_eq!(bits(&first), bits(&second));
            prop_assert_eq!(bits(&first), bits(&wrapped));
        }
    }

    #[test]
    fn shade_blocks_and_front_match_body_reference(
        specs in vec(
            (
                -20.0_f64..20.0,
                -20.0_f64..20.0,
                -20.0_f64..20.0,
                -3.0_f64..3.0,
                2.0_f64..10.0,
                4.0_f64..20.0,
                0_u8..4_u8,
            ),
            1..=8,
        ),
        dir in (-1.0_f64..1.0, -1.0_f64..1.0, -1.0_f64..1.0),
        probes in vec((-30.0_f64..30.0, -30.0_f64..30.0, -30.0_f64..30.0, 0_u8..10_u8), 1..=20),
    ) {
        let raw = V3::new(dir.0, dir.1, dir.2);
        if raw.size() < 1e-3 {
            return Ok(());
        }
        let toward = raw.unit();
        let bodies = scene(&specs);
        let shade = Shade::new(&bodies, toward);
        let reused = Last::default();
        for (px, py, pz, selector) in probes {
            let p = V3::new(px, py, pz);
            let beside = if selector % 2 == 0 {
                None
            } else {
                bodies
                    .get(usize::from(selector) % bodies.len())
                    .map(|body| body.path.as_str())
            };
            let expected = ref_blocks(&bodies, p, toward, beside);
            prop_assert_eq!(shade.blocks(p, beside, &reused), expected);
            prop_assert_eq!(shade.blocks(p, beside, &Last::default()), expected);
            prop_assert_eq!(shade.blocks(p, beside, &reused), expected);
            let target = usize::from(selector) % bodies.len();
            let front = ref_front(&bodies, target, p, toward);
            prop_assert_eq!(shade.front(target, p), front);
            prop_assert_eq!(shade.front(target, p), front);
        }
    }
}
