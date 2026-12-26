use super::loads;
use arc_design::share;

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
