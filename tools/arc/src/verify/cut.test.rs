use super::check;
use arc_design::{Design, Library, bundled, design};
use arc_solid::Body;

fn solve(text: &str) -> (Design, Vec<Body>) {
    let library = Library::load("test", &|name| {
        if name == "test" {
            return Some(text.to_owned());
        }
        bundled(name).map(str::to_owned)
    })
    .unwrap_or_else(|errs| panic!("load failed: {errs:?}"));
    design(&library, None).unwrap_or_else(|errs| panic!("solve failed: {errs:?}"))
}

#[test]
fn catches_floating_and_deeply_buried_holes() {
    let bad = r#"arc 0.1.0
use std/hole

part motor_bad {
  body = block { length = 48 mm, width = 42.3 mm, height = 42.3 mm, round = 3 mm }
  holes = hole { d = 3.2 mm, depth = 5 mm }
  join holes in body.end { across = [-15.5 mm, 15.5 mm], lift = [-15.5 mm, 15.5 mm] }
}
"#;
    let (model, bodies) = solve(bad);
    let notes = check(&model, &bodies, &[]);
    assert!(
        notes.iter().any(|n| n.message.contains("floating in air")),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|n| n.message.contains("completely buried")),
        "{notes:?}"
    );

    let fixed = r#"arc 0.1.0
use std/bldc

part motor_ok {
  m = stepper { frame = "NEMA17" }
}
"#;
    let (model, bodies) = solve(fixed);
    let notes = check(&model, &bodies, &[]);
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn catches_thin_skin_buried_spotface_and_allows_flush_counterbore() {
    let buried = r#"arc 0.1.0
use std/hole

part plate_bad {
  body = block { length = 20 mm, width = 60 mm, height = 60 mm }
  sf = spotface { d = 10 mm, depth = 20 mm, face_d = 22 mm, face_depth = 2 mm }
  join sf in body.start { lift = -0.2 mm }
}
"#;
    let (model, bodies) = solve(buried);
    let notes = check(&model, &bodies, &[]);
    assert!(
        notes.iter().any(|n| n.message.contains("thin skin")),
        "{notes:?}"
    );

    let valid = r#"arc 0.1.0
use std/hole

part plate_ok {
  body = block { length = 20 mm, width = 60 mm, height = 60 mm }
  cb = counterbore { d = 10 mm, depth = 20 mm, head_d = 18 mm, head_depth = 8 mm }
  blind = hole { d = 8 mm, depth = 19.5 mm }
  join cb in body.start { across = -15 mm }
  join blind in body.start { across = 15 mm }
}
"#;
    let (model, bodies) = solve(valid);
    let notes = check(&model, &bodies, &[]);
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn allows_internal_opt_out_and_stepped_bore() {
    let ok = r#"arc 0.1.0

part housing_ok {
  body = block { length = 40 mm, width = 60 mm, height = 60 mm }
  pocket = cylinder { d = 24 mm, length = 10 mm, cut = true }
  inner = cylinder { d = 14 mm, length = 29.5 mm, cut = true }
  chamber = block { length = 10 mm, width = 10 mm, height = 10 mm, cut = true, cad = { internal = true } }
  join pocket in body.start
  join inner on pocket.end
  join chamber in body.start { lift = -15 mm, across = 18 mm }
}
"#;
    let (model, bodies) = solve(ok);
    let notes = check(&model, &bodies, &[]);
    assert!(notes.is_empty(), "{notes:?}");
}
