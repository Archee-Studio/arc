use super::{Carry, pull, written};
use arc_design::share;

#[test]
fn every_end_and_sum_is_in_the_library() {
    let text: String = share().parts.iter().map(|(_, text)| *text).collect();
    let pull = pull().unwrap();
    let ends = pull.ends.iter().map(|end| &end.part);
    for name in ends.chain(&pull.sums) {
        assert!(text.contains(&format!("part {name} {{")), "{name}");
    }
    for name in pull.ends.iter().flat_map(|end| &end.pulls) {
        assert!(text.contains(&format!("  in {name} = 0 N")), "{name}");
    }
}

#[test]
fn written_adds_one_comma_after_a_trailing_comma() {
    let carry = Carry {
        file: "p.arcl".to_owned(),
        line: 2,
        name: "worm".to_owned(),
        of: "worm_hold".to_owned(),
        field: "end_pull".to_owned(),
        from: "belt.shaft_load".to_owned(),
        said: String::new(),
    };
    let text = "part p {\n  worm = worm_hold {\n    a = 1,\n  }\n}\n";
    let changed = written(text, &carry).expect("written");
    assert!(
        changed.contains("a = 1, end_pull = belt.shaft_load }"),
        "{changed}"
    );
}
