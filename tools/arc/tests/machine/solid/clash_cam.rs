use std::fs;
use std::process::Command;

use arc_design::{Library, design};
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3, overlap};

fn run_verify(name: &str, body: &str) -> (i32, String) {
    let path = crate::place::own(module_path!()).join(format!("clash_cam_{name}.arcl"));
    fs::write(&path, format!("arc 0.1.0\n\n{body}\n")).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg("verify")
        .arg(&path)
        .output()
        .unwrap();
    let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    (done.status.code().unwrap(), text)
}

#[test]
fn thin_pin_between_ruling_lines_is_caught_by_mesh_fallback() {
    let plate_box = Shape::Extrude {
        outline: Outline::polygon(&[
            (-300.0, -300.0),
            (300.0, -300.0),
            (300.0, 300.0),
            (-300.0, 300.0),
        ]),
        length: 10.0,
    };
    let plate = Body {
        path: "rig.plate".to_owned(),
        leaves: vec![Leaf::new("rig.plate.body", plate_box, Pose::default())],
    };
    let pin_shape = Shape::Turn {
        outline: Outline::polygon(&[(0.0, 0.0), (600.0, 0.0), (600.0, 4.0), (0.0, 4.0)]),
        sweep: std::f64::consts::TAU,
    };
    let pin = Body {
        path: "rig.pin".to_owned(),
        leaves: vec![Leaf::new(
            "rig.pin.body",
            pin_shape,
            Pose::shift(V3::new(-300.0, 0.0, 0.0)),
        )],
    };
    assert!(
        overlap(&plate, &pin, 0.05).is_none(),
        "expected 12x12 ruling probe grid to miss this 8mm pin piercing a 600x600x10mm plate"
    );

    let arcl = "part plate {
  body = block { length = 600 mm, width = 600 mm, height = 10 mm }
}

part pin {
  body = cylinder { d = 8 mm, length = 600 mm }
}

part rig {
  plate = plate {}
  pin = pin {}
  join pin on plate.body.top { at = 300 mm, lift = -300 mm }
}
";
    let library = Library::load("rig.arcl", &|_| Some(format!("arc 0.1.0\n\n{arcl}"))).unwrap();
    let (_, bodies) = design(&library, None).unwrap();
    assert_eq!(bodies.len(), 2);
    assert!(
        overlap(&bodies[0], &bodies[1], 0.05).is_none(),
        "expected design bodies to reproduce the 12x12 ruling blind spot"
    );
    let (code, text) = run_verify("piercing_pin", arcl);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("plate") && text.contains("pin") && text.contains("same place"),
        "{text}"
    );
}

#[test]
fn touching_pin_produces_zero_false_positives() {
    let arcl = "part plate {
  body = block { length = 600 mm, width = 600 mm, height = 10 mm }
}

part pin {
  body = cylinder { d = 8 mm, length = 600 mm }
}

part rig {
  plate = plate {}
  pin = pin {}
  join pin on plate.body.top { at = 300 mm }
}
";
    let (code, text) = run_verify("touching_pin", arcl);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("0 clashes"), "{text}");
}

#[test]
fn pin_in_matching_clearance_hole_produces_zero_false_positives() {
    let arcl = "use std/hole

part plate {
  body = block { length = 600 mm, width = 600 mm, height = 10 mm }
  bore = hole { d = 8 mm, depth = 10 mm }
  join bore in body.top { at = 300 mm }
}

part pin {
  body = cylinder { d = 8 mm, length = 10 mm }
}

part rig {
  plate = plate {}
  pin = pin {}
  join pin in plate.body.top { at = 300 mm }
}
";
    let (code, text) = run_verify("matched_hole_pin", arcl);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("0 clashes"), "{text}");
}

#[test]
fn miss_diagnostic_names_nearest_solid_and_signed_gap() {
    let floating = "use std/hole

part plate {
  body = block { length = 100 mm, width = 60 mm, height = 10 mm }
  hole = hole { d = 20 mm, depth = 10 mm }
  join hole on body.top { at = 30 mm, lift = 4.2 mm }
}
";
    let (code, text) = run_verify("miss_floating", floating);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("hole.bore removes nothing"), "{text}");
    assert!(text.contains("nearest solid 'plate.body'"), "{text}");
    assert!(text.contains("4.2 mm away"), "{text}");

    let flush = "use std/hole

part plate {
  body = block { length = 100 mm, width = 60 mm, height = 10 mm }
  hole = hole { d = 20 mm, depth = 10 mm }
  join hole on body.top { at = 30 mm }
}
";
    let (code, text) = run_verify("miss_flush", flush);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("hole.bore removes nothing"), "{text}");
    assert!(text.contains("nearest solid 'plate.body'"), "{text}");
    assert!(text.contains("0.0 mm away"), "{text}");
}
