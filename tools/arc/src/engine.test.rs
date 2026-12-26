use super::ENGINE_HINTS;
use super::ENGINES;
use crate::help::words::HINTS;

#[test]
fn engine_hints_match_words_and_design() {
    let mut from_engine = ENGINE_HINTS.to_vec();
    let mut from_design = arc_design::HINTS.to_vec();
    let mut from_words: Vec<&str> = HINTS.iter().map(|hint| hint.name).collect();
    from_engine.sort_unstable();
    from_design.sort_unstable();
    from_words.sort_unstable();
    assert_eq!(from_engine, from_design);
    assert_eq!(from_engine, from_words);
    for engine in ENGINES {
        assert!(ENGINE_HINTS.contains(&engine.hint));
    }
}
