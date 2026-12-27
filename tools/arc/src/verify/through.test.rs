use super::blind;
use arc_design::{Design, Library, design};
use arc_solid::Body;

fn solve(depth: u32, thru: &str) -> (Design, Vec<Body>) {
    let text = format!(
        "arc 0.1.0

part plate {{
  body = cylinder {{ d = 100 mm, length = 20 mm }}
  light = cylinder {{ d = 20 mm, length = {depth} mm, cut = true, cad = {{ thru = {thru} }} }}
  join light on body {{ across = 30 mm, count = 4 }}
}}
"
    );
    let library = Library::load("test", &|_| Some(text.clone()))
        .unwrap_or_else(|errs| panic!("load failed: {errs:?}"));
    design(&library, None).unwrap_or_else(|errs| panic!("solve failed: {errs:?}"))
}

#[test]
fn a_hole_called_through_leaves_nothing_at_its_end() {
    let (model, bodies) = solve(14, "true");
    let told = blind(&model, &bodies);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(told[0].message.contains("6.0 mm are left"), "{told:?}");
    for (depth, thru) in [(20, "true"), (14, "false")] {
        let (model, bodies) = solve(depth, thru);
        assert!(blind(&model, &bodies).is_empty(), "{depth} {thru}");
    }
}
