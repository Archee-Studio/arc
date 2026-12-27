use super::loads;
use arc_design::{Value, share};

#[test]
fn every_part_and_method_is_in_the_library() {
    let text: String = share().parts.iter().map(|(_, text)| *text).collect();
    for name in loads()
        .unwrap()
        .iter()
        .flat_map(|load| load.parts.iter().chain(&load.methods))
    {
        assert!(text.contains(&format!("part {name} {{")), "{name}");
    }
}

#[test]
fn a_named_element_is_not_called_a_number() {
    let said = super::stands_behind("element", &Value::Text("chain".to_owned()), "`chain_drive`");
    assert!(said.contains("told `chain`"), "{said}");
    assert!(!said.contains("is a number"), "{said}");
    let counted = super::stands_behind("chain_pull", &Value::Flag(true), "`chain_drive`");
    assert!(counted.contains("`chain_pull` is a number"), "{counted}");
}
