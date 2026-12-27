use super::{Words, asked};

fn words(like: &[&str]) -> Words {
    let like: Vec<String> = like.iter().map(|&item| item.to_owned()).collect();
    Words::new(&like)
}

#[test]
fn a_pattern_keeps_its_anchors_and_its_groups() {
    let own = words(&["^probe\\.split\\.(teeth|q|width)$"]);
    assert!(own.hit("probe.split.q"));
    assert!(own.hit("probe.split.teeth"));
    assert!(!own.hit("probe.pull.torque"));
    assert!(!own.hit("probe.split.worm.width"));
}

#[test]
fn plain_words_are_found_anywhere_and_a_bar_is_or() {
    let own = words(&["Belt|slow_plan", "worm"]);
    assert!(own.hit("design.belt.ratio"));
    assert!(own.hit("design.slow_plan.d"));
    assert!(own.hit("Worm wheel"));
    assert!(!own.hit("design.gear"));
}

#[test]
fn a_comma_inside_a_pattern_does_not_break_it() {
    let own = words(&["^try_[0-9]{1", "2}$"]);
    assert!(own.hit("try_12"));
    assert!(!own.hit("try_123"));
}

#[test]
fn a_broken_pattern_is_looked_up_as_text() {
    assert!(words(&["d (10 mm"]).hit("needs d (10 mm) > 20 mm"));
}

#[test]
fn a_value_named_in_a_pattern_is_asked_for() {
    let like = vec!["^plan\\.(belt|why)$".to_owned()];
    assert!(asked(&like, "why"));
    assert!(!asked(&like, "source"));
}

#[test]
fn a_bar_typed_the_way_grep_wants_it_is_or() {
    let own = words(&["6310\\|6311"]);
    assert!(own.hit("{ name = \"6311\" }"));
    assert!(own.hit("{ name = \"6310\" }"));
    assert!(!own.hit("{ name = \"6410\" }"));
    let shaped = words(&["^plan\\.(belt\\|worm)"]);
    assert!(shaped.hit("plan.worm"));
}
