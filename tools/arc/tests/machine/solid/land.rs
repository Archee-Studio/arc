use std::path::Path;
use std::process::Command;

use arc::{Form, Record, entries};

const REST: &str = r#"
part rest {
  material = "S235"
  in length = 140 mm
  in depth = 90 mm
  in wall = 12 mm
  in edge = 25 mm
  in pitch = 60 mm

  foot = block { length = wall, width = length, height = depth }
  back = block { length = 98 mm, width = length, height = wall }
  join back on foot.end { across = -(depth - wall) / 2 }

  rib = extrude { length = 10 mm, outline = [[0 mm, 0 mm], [50 mm, 0 mm], [0 mm, 50 mm]] }
  join rib.side1 on foot.end { at = 5 mm, across = -(depth / 2 - wall) }

  bolts = hole { d = 11 mm, depth = wall }
  join bolts in back.top { at = [30 mm, 78 mm], across = [-(length / 2 - edge), length / 2 - edge] }

  pins = hole { d = 8 mm, depth = wall }
  join pins in foot.end { at = [-pitch / 2, pitch / 2], across = 25 mm }
  CAD
}
"#;

fn folder(name: &str, body: &str) -> String {
    let folder = crate::place::own(module_path!()).join(format!("land_{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    let text = format!("arc 0.1.0\n\nuse std/hole\n{body}");
    std::fs::write(folder.join("a.arcl"), text).unwrap();
    folder.to_str().unwrap().to_owned()
}

fn run(args: &[&str]) -> String {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    String::from_utf8([done.stdout, done.stderr].concat()).unwrap()
}

fn landed(file: &str, name: &str) -> serde_json::Value {
    let text = run(&["read", file, "--json", "--deep"]);
    let rows: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    let ends = format!(".{name}.landed");
    let found = rows
        .iter()
        .find(|row| row["path"].as_str().unwrap().ends_with(&ends));
    found.unwrap()["value"].clone()
}

#[test]
fn read_says_where_each_hole_and_solid_landed() {
    let file = format!("{}/a.arcl", folder("rest", &REST.replace("CAD", "")));
    let text = run(&["read", &file]);
    for wanted in [
        "foot: stands first; 12 left to right, 140 front to back, 90 high",
        "rib: touches foot.right and back.top; 50 left to right, 10 front to back, 50 high",
        "bolts: 4x hole d 11 top to bottom (-z), through back, 12 thick; `join bolts in back.top { right = [20 mm, 68 mm], front = 25 mm, back = 25 mm }`; nearest edge left 42, right 20, front 25, back 25",
        "pins: 2x hole d 8 right to left (-x), through foot, 12 thick; `join pins in foot.right { front = 40 mm, back = 40 mm, top = 20 mm }`; nearest edge front 40, back 40, bottom 70, top 20",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
    let pins = landed(&file, "pins");
    assert_eq!(
        pins["spots"],
        serde_json::json!([[12.0, 40.0, 70.0], [12.0, 100.0, 70.0]])
    );
    assert_eq!(pins["through"], true);
}

#[test]
fn a_hole_in_the_wrong_place_is_noted() {
    let plate = "plate = block { length = 120 mm, width = 80 mm, height = 10 mm }";
    let rows = [
        (
            "through",
            "d = 9 mm, depth = 10 mm",
            "in plate.top { at = 20 mm }",
            "",
        ),
        ("edge_tap", "d = 4 mm, depth = 10 mm", "in plate.end", ""),
        (
            "over",
            "d = 9 mm, depth = 30 mm",
            "in plate.top { at = 20 mm }",
            "30 mm deep in 10 mm of material",
        ),
        (
            "lengthwise",
            "d = 9 mm, depth = 10 mm",
            "in plate.end",
            "runs right to left (-x) along the plate and ends inside it",
        ),
        (
            "wide",
            "d = 12 mm, depth = 40 mm",
            "in plate.end",
            "breaks out of both its sides",
        ),
        (
            "doubled",
            "d = 9 mm, depth = 10 mm",
            "in plate.top { at = [20 mm, 60 mm], across = [0 mm, 60 mm] }",
            "2 of its 4 copies touch no material",
        ),
        (
            "floats",
            "d = 9 mm, depth = 10 mm",
            "in plate.top { at = 20 mm, lift = 8 mm }",
            "only 2 of its 10 mm depth is in material",
        ),
    ];
    for (name, hole, place, wanted) in rows {
        let body =
            format!("part {name} {{\n  {plate}\n  h = hole {{ {hole} }}\n  join h {place}\n}}\n");
        let text = run(&["verify", &format!("{}/a.arcl", folder(name, &body))]);
        assert_eq!(text.contains("note:"), !wanted.is_empty(), "{name}\n{text}");
        assert!(text.contains(wanted), "{name}\n{text}");
    }
    let pair = "use std/bevel\npart pair {\n  body = bevel_pair { module = 3 mm, pinion_teeth = 20, wheel_teeth = 57, pinion_bore = 8 mm, wheel_bore = 8 mm }\n}\n";
    let text = run(&["verify", &format!("{}/a.arcl", folder("pair", pair))]);
    assert!(!text.contains("note:"), "{text}");
    let body = "part two {\n  a = block { length = 40 mm, width = 40 mm, height = 10 mm }\n  b = block { length = 20 mm, width = 20 mm, height = 30 mm }\n  join b.bottom on a.top { at = 20 mm }\n  h = hole { d = 6 mm, depth = 5 mm }\n  join h on a.top { at = 30 mm }\n}\n";
    let text = run(&["verify", &format!("{}/a.arcl", folder("two", body))]);
    assert!(text.contains("joined to `a` but cuts `b`"), "{text}");
}

#[test]
fn every_word_that_steers_a_sheet_is_found_with_an_example_that_draws() {
    for (asked, wanted) in [
        ("dimension", "cad = { dims = [{ length"),
        ("pitch", "cad = { dims = [{ pitch"),
        (
            "left view",
            "cad = { views = [\"front\", \"top\", \"left\"] }",
        ),
        ("title block", "cad = { title = "),
        ("notes", "cad = { notes = "),
    ] {
        let words = asked.split(' ');
        let text = run(&std::iter::once("search").chain(words).collect::<Vec<_>>());
        assert!(text.contains(wanted), "{asked}\n{text}");
    }
    let samples = entries()
        .into_iter()
        .filter(|entry| entry.name.starts_with("cad.") && !entry.form.contains("..."));
    let mut wrong = Vec::new();
    for (index, entry) in samples.enumerate() {
        let form = if entry.name == "cad.tolerances"
            || entry.name == "cad.together"
            || entry.name == "cad.oil"
            || entry.name == "cad.medium"
            || entry.form.contains("pitch = \"pins\"")
            || entry.form.contains("arc =")
        {
            continue;
        } else {
            entry.form
        };
        let folder = folder(&format!("hint{index}"), &REST.replace("CAD", &form));
        let record = Record::read(Path::new(&folder)).unwrap();
        let notes = record.draw("a.arcl", None, Form::Svg).unwrap().notes;
        if !notes.is_empty() {
            wrong.push((form.clone(), notes));
        }
        let text = run(&["verify", &format!("{folder}/a.arcl")]);
        assert!(!text.contains("did you mean"), "{form}\n{text}");
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    let wrong = folder(
        "wrong",
        &REST.replace("CAD", "cad = { vews = [\"front\"] }"),
    );
    let text = run(&["verify", &format!("{wrong}/a.arcl")]);
    assert!(text.contains("did you mean `views`"), "{text}");
}

#[test]
fn through_requires_reaching_the_far_face() {
    for depth in [1, 11, 12, 13] {
        let body = REST.replace("CAD", "").replace(
            "d = 8 mm, depth = wall",
            &format!("d = 8 mm, depth = {depth} mm"),
        );
        let file = format!("{}/a.arcl", folder(&format!("depth{depth}"), &body));
        let pins = landed(&file, "pins");
        assert_eq!(pins["through"], depth >= 12, "{pins}");
    }
}
