use proptest::prelude::{ProptestConfig, prop_assert, prop_assert_eq, proptest};
use proptest::test_runner::RngSeed;

use super::{Analytic, OrthoAnalytic};
use crate::vector::V3;

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 96,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x4f52_5448),
        ..ProptestConfig::default()
    })]

    #[test]
    fn ortho_analytic_matches_dynamic_spans_pair_and_reverse(
        kind in 0_u8..3,
        fx in -25.0_f64..25.0,
        fy in -25.0_f64..25.0,
        fz in -25.0_f64..25.0,
        wx in -1.0_f64..1.0,
        wy in -1.0_f64..1.0,
        wz in -1.0_f64..1.0,
    ) {
        let raw = V3::new(wx, wy, wz);
        if raw.size() < 1e-3 {
            return Ok(());
        }
        let way = raw.unit();
        let from = V3::new(fx, fy, fz);
        let analytic = match kind {
            0 => Analytic::Box {
                length: 14.0,
                y0: -4.0,
                y1: 7.0,
                z0: -3.0,
                z1: 6.0,
            },
            1 => Analytic::Cylinder {
                length: 12.0,
                cy: 1.5,
                cz: -2.0,
                r2: 36.0,
            },
            _ => Analytic::TurnTube {
                x0: -2.0,
                x1: 15.0,
                r0_sq: 9.0,
                r1_sq: 64.0,
            },
        };
        let ortho = OrthoAnalytic::prepare(analytic, way);
        let (oa, on) = ortho.spans_pair(from);
        let (da, dn) = analytic.spans_pair(from, way);
        prop_assert_eq!(on, dn);
        for i in 0..on {
            prop_assert!((oa[i].0 - da[i].0).abs() <= 1e-11);
            prop_assert!((oa[i].1 - da[i].1).abs() <= 1e-11);
        }
        let (ra, rn) = ortho.spans_pair_rev(from);
        let (ea, en) = analytic.spans_pair(from, -way);
        prop_assert_eq!(rn, en);
        for i in 0..rn {
            prop_assert!((ra[i].0 - ea[i].0).abs() <= 1e-11);
            prop_assert!((ra[i].1 - ea[i].1).abs() <= 1e-11);
        }
        let pts = [
            from,
            from + V3::new(0.2, -0.1, 0.15),
            from + V3::new(-0.15, 0.25, -0.05),
            from + V3::new(0.05, 0.05, -0.2),
        ];
        let got4 = ortho.blocks_batch4(pts);
        let want4 = pts.map(|p| {
            let (arr, n) = ortho.spans_pair(p);
            arr.iter().take(n).any(|&(a, b)| b - a.max(0.0) > 1e-5)
        });
        prop_assert_eq!(got4, want4);
    }
}
