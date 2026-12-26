use std::f64::consts::TAU;

use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};
use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use proptest::test_runner::RngSeed;

use super::{AROUND, Check, NEAR, RING, RING_LEN, hoop, hoop_near};

fn scalar_hoop_ref(body: &Body, (p, r): (V3, f64), tangent: V3, bend: f64) -> (i32, bool) {
    let a = tangent.normal();
    let b = tangent.cross(a);
    let at = |(sin, cos): (f64, f64)| body.contains(p + a * (r * cos) + b * (r * sin));
    let flags: [bool; RING_LEN] = std::array::from_fn(|i| at(AROUND[i].1));
    let inside = flags.iter().filter(|f| **f).count();
    let inside = i32::try_from(inside).unwrap_or(0);
    let mut turns = Vec::new();
    for (i, &held) in flags.iter().enumerate() {
        let next = flags[(i + 1) % RING_LEN];
        if held != next {
            turns.push((i, held));
        }
    }
    let smooth = if turns.len() == 2 && (inside - RING / 2).abs() <= 2 {
        let bisect = |(idx, held): (usize, bool)| {
            let mut lo = AROUND[idx].1;
            let mut hi = AROUND[(idx + 1) % RING_LEN].1;
            for _ in 0..12 {
                let ms = lo.0 + hi.0;
                let mc = lo.1 + hi.1;
                let inv = 1.0 / ms.mul_add(ms, mc * mc).sqrt();
                let mid = (ms * inv, mc * inv);
                if at(mid) == held {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            lo
        };
        let u0 = bisect(turns[0]);
        let u1 = bisect(turns[1]);
        u0.0.mul_add(u1.0, u0.1 * u1.1) < -bend.cos()
    } else {
        false
    };
    (inside, smooth)
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 48,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x484f_4f50),
        ..ProptestConfig::default()
    })]

    #[test]
    fn ternary_simd_hoop_matches_scalar_binary_reference(
        x in 0.5_f64..19.5,
        angle in 0.0_f64..TAU,
        on_seam in proptest::bool::ANY,
    ) {
        let body = Body {
            path: "b".to_owned(),
            leaves: vec![Leaf::new(
                "s",
                Shape::Turn {
                    outline: Outline::polygon(&[(0.0, 0.0), (20.0, 0.0), (20.0, 8.0), (0.0, 8.0)]),
                    sweep: TAU,
                },
                Pose::default(),
            )],
        };
        let (p, tangent) = if on_seam {
            (
                V3::new(x, 8.0 * angle.cos(), 8.0 * angle.sin()),
                V3::X,
            )
        } else {
            (
                V3::new(0.0, 8.0 * angle.cos(), 8.0 * angle.sin()),
                V3::new(0.0, -angle.sin(), angle.cos()),
            )
        };
        let got = hoop(&body, (p, NEAR), tangent, 0.04);
        let near = body.near(p, 1.0);
        let got_near = hoop_near(&near, (p, NEAR), tangent, 0.04, Check::Full);
        let (want_in, want_smooth) = scalar_hoop_ref(&body, (p, NEAR), tangent, 0.04);
        prop_assert_eq!(got.inside, want_in);
        prop_assert_eq!(got.smooth, want_smooth);
        prop_assert_eq!(got_near.inside, want_in);
        prop_assert_eq!(got_near.smooth, want_smooth);
    }
}
