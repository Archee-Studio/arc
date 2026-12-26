use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use proptest::test_runner::RngSeed;

use super::{Last, Shade};
use crate::body::{Body, Leaf};
use crate::outline::Outline;
use crate::shape::Shape;
use crate::vector::{Pose, V3};

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 48,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x5348_4144),
        ..ProptestConfig::default()
    })]

    #[test]
    fn csr_shade_blocks_and_any_open4_match_direct_group_scan(
        boxes in vec((-40.0_f64..40.0, -40.0_f64..40.0, -40.0_f64..40.0, 2.0_f64..15.0), 1..=8),
        queries in vec((-45.0_f64..45.0, -45.0_f64..45.0, -45.0_f64..45.0), 4..=16),
    ) {
        let bodies: Vec<Body> = boxes
            .iter()
            .enumerate()
            .map(|(i, &(x, y, z, s))| {
                let shape = Shape::Extrude {
                    outline: Outline::polygon(&[(0.0, 0.0), (s, 0.0), (s, s), (0.0, s)]),
                    length: s,
                };
                let cut = Shape::Extrude {
                    outline: Outline::circle(s * 0.5, s * 0.5, s * 0.2),
                    length: s + 2.0,
                };
                let pose = Pose::shift(V3::new(x, y, z));
                Body {
                    path: format!("b{i}"),
                    leaves: vec![
                        Leaf::new(format!("b{i}.s"), shape, pose),
                        Leaf::new(format!("b{i}.c"), cut, Pose::shift(V3::new(x - 1.0, y, z))).hole(),
                    ],
                }
            })
            .collect();
        let toward = V3::new(0.3, -0.5, 0.8).unit();
        let shade = Shade::new(&bodies, toward);
        let last = Last::default();
        let last_packet = Last::default();
        for (qx, qy, qz) in &queries {
            let p = V3::new(*qx, *qy, *qz);
            let got = shade.blocks(p, None, &last);
            let expected = bodies.iter().any(|body| {
                body.spans(p, toward)
                    .into_iter()
                    .any(|(a, b)| b - a.max(0.0) > 1e-5)
            });
            prop_assert_eq!(got, expected);
            let cluster = [
                p + V3::new(0.01, 0.0, 0.0),
                p + V3::new(-0.01, 0.0, 0.0),
                p + V3::new(0.0, 0.01, 0.0),
                p + V3::new(0.0, -0.01, 0.0),
            ];
            let got_open = shade.any_open4(cluster, None, &last_packet);
            let want_open = cluster.iter().any(|&q| !shade.blocks(q, None, &last));
            prop_assert_eq!(got_open, want_open);
        }
    }
}
