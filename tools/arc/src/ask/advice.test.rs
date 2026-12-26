use arc_design::{Lever, Value};

use super::solve_hint;

#[test]
fn solve_hint_names_first_free_parameter() {
    let levers = vec![Lever {
        spot: Default::default(),
        paths: vec!["gear.shaft.d".to_owned()],
        value: Value::Text("20 mm".to_owned()),
        origin: None,
        file: "design.arcl".to_owned(),
        line: 4,
    }];
    let hint = solve_hint("design.arcl", "design.arcl", "gear", &levers).expect("hint");
    assert_eq!(
        hint,
        "    try `arc verify design.arcl --solve \"shaft.d=<lo>..<hi>\"` to find a feasible range"
    );
}

#[test]
fn solve_hint_uses_entry_file_when_failure_is_in_std() {
    let levers = vec![Lever {
        spot: Default::default(),
        paths: vec!["box.shaft.d".to_owned()],
        value: Value::Text("30 mm".to_owned()),
        origin: None,
        file: "design/foo.arcl".to_owned(),
        line: 7,
    }];
    let hint = solve_hint("std/strength.arcl", "design/foo.arcl", "box", &levers).expect("hint");
    assert!(
        hint.contains("arc verify design/foo.arcl --solve"),
        "{hint}"
    );
    assert!(!hint.contains("std/"), "{hint}");
}
