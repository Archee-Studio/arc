use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use proptest::test_runner::RngSeed;

use super::Term;
use super::like_term;

fn like_term_ref(asked: &Term, word: &Term) -> f64 {
    if asked.raw == word.raw {
        return 1.0;
    }
    let (a, b) = (asked.stem_len, word.stem_len);
    if a > 2
        && a == b
        && a < asked.raw.len()
        && b < word.raw.len()
        && asked.stem_str() == word.stem_str()
    {
        return 0.8;
    }
    if asked.raw.len() < 3 || word.raw.len() < 3 || asked.eq_end || word.eq_end {
        return 0.0;
    }
    if let (Some(sa), Some(sb)) = (&asked.shape, &word.shape)
        && sa == sb
    {
        return 0.8;
    }
    if asked.bare_str() == word.bare_str() {
        0.9
    } else if word.raw.starts_with(asked.raw.as_str())
        || asked.raw.len() > 4 && word.raw.contains(asked.raw.as_str())
    {
        0.5
    } else {
        0.0
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 128,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x5241_4e4b),
        ..ProptestConfig::default()
    })]

    #[test]
    fn first_byte_prefilter_matches_reference_like_term(
        a in "[a-z0-9_=]{1,10}",
        b in "[a-z0-9_=]{1,10}",
    ) {
        let ta = Term::new(a);
        let tb = Term::new(b);
        prop_assert_eq!(like_term(&ta, &tb).to_bits(), like_term_ref(&ta, &tb).to_bits());
    }
}
