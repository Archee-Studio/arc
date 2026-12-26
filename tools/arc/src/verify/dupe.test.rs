use super::check;
use arc_design::{Design, Library, design};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

fn solve(text: &str) -> Design {
    let library = Library::load("test", &|_| Some(text.to_owned()))
        .unwrap_or_else(|errs| panic!("load failed: {errs:?}"));
    design(&library, None)
        .unwrap_or_else(|errs| panic!("solve failed: {errs:?}"))
        .0
}

fn cyl_body(path: &str, at: V3, d: f64, len: f64) -> Body {
    Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(
            format!("{path}.body"),
            Shape::Turn {
                outline: Outline::polygon(&[
                    (0.0, 0.0),
                    (len, 0.0),
                    (len, d / 2.0),
                    (0.0, d / 2.0),
                ]),
                sweep: std::f64::consts::TAU,
            },
            Pose::new(at, V3::X, V3::Y),
        )],
    }
}

#[test]
fn flags_coincident_duplicate_body_and_allows_offset_copy() {
    let design =
        solve("arc 0.1.0\n\npart asm {\n  a = cylinder { d = 10 mm, length = 20 mm }\n}\n");
    let dupes = [
        cyl_body("asm.bolt_a", V3::new(10.0, 0.0, 0.0), 10.0, 20.0),
        cyl_body("asm.bolt_b", V3::new(10.02, 0.0, 0.0), 10.0, 20.0),
    ];
    let notes = check(&design, &dupes);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(
        notes[0].message.contains("duplicate placement"),
        "{notes:?}"
    );

    let separate = [
        cyl_body("asm.bolt_a", V3::new(10.0, 0.0, 0.0), 10.0, 20.0),
        cyl_body("asm.bolt_b", V3::new(35.0, 0.0, 0.0), 10.0, 20.0),
    ];
    let clean = check(&design, &separate);
    assert!(clean.is_empty(), "{clean:?}");
}
