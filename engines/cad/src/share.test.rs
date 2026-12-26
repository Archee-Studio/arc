use proptest::collection::vec;
use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use proptest::test_runner::RngSeed;

use super::share_lpt;

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 64,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x4c50_5431),
        ..ProptestConfig::default()
    })]

    #[test]
    fn share_lpt_preserves_order_and_matches_sequential(
        items in vec((0_u32..500, 0_usize..64), 0..48),
    ) {
        let expected: Vec<u64> = items
            .iter()
            .map(|&(v, w)| u64::from(v) * 31 + u64::try_from(w).unwrap_or(0))
            .collect();
        let got = share_lpt(
            &items,
            |&(_, w)| w,
            |&(v, w)| u64::from(v) * 31 + u64::try_from(w).unwrap_or(0),
        );
        prop_assert_eq!(got, expected);
    }
}
