use arc::{Form, Record};

pub(crate) fn texts(name: &str, text: &str) -> (Vec<String>, Vec<String>) {
    let folder = crate::place::own(module_path!()).join(format!("plate_{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    let file = format!("{name}.arcl");
    std::fs::write(folder.join(&file), format!("arc 0.1.0\n\n{text}")).unwrap();
    let record = Record::read(&folder).unwrap();
    let drawn = record.draw(&file, None, Form::Svg).unwrap();
    let notes = drawn.notes.iter().map(|note| format!("{note:?}")).collect();
    let svg = String::from_utf8(drawn.bytes).unwrap();
    let title = ["MATERIAL", "SCALE", "SHEET", "UNITS", "mm", "A3", "A4"];
    let mut found: Vec<String> = svg
        .split("</text>")
        .filter_map(|part| part.rsplit_once('>'))
        .map(|(_, text)| text.to_owned())
        .filter(|text| !title.contains(&text.as_str()) && !text.contains(':'))
        .filter(|text| text.to_lowercase() != name && !text.trim().is_empty())
        .collect();
    found.sort();
    (notes, found)
}

pub(crate) fn words(name: &str, text: &str) -> Vec<String> {
    let (notes, found) = texts(name, text);
    assert_eq!(notes, Vec::<String>::new(), "{name}");
    found
}

#[test]
fn a_curved_slot_shows_its_two_sides_and_its_angle() {
    let text = "use std/hole\n\npart sector {\n  body = extrude { length = 5 mm, outline = [{ at = [0 mm, 0 mm], r = 60 mm }] }\n  pin = hole { d = 20 mm, depth = 5 mm }\n  join pin in body.end { at = 0 mm, across = 0 mm }\n  slot = arc_slot { radius = 40 mm, width = 8 mm, from = 0 deg, sweep = 50 deg, depth = 5 mm }\n  join slot on body\n}\n";
    let found = words("sector", text);
    assert_eq!(
        found,
        [
            "50\u{b0}",
            "R36",
            "R44",
            "t = 5",
            "\u{2300}120",
            "\u{2300}20"
        ]
    );
}

#[test]
fn equal_teeth_are_one_size_a_count_and_the_angle_between_them() {
    let text = "part crown {\n  disc = cylinder { d = 80 mm, length = 6 mm }\n  tooth = extrude { length = 6 mm, outline = [[35 mm, -5 mm], [50 mm, -5 mm], [50 mm, 5 mm], [35 mm, 5 mm]] }\n  join tooth on disc { around = 0 deg, count = 8 }\n}\n";
    let found = words("crown", text);
    for wanted in ["8x 45\u{b0}", "10", "t = 6", "\u{2300}80"] {
        assert!(
            found.iter().any(|text| text == wanted),
            "{wanted} in {found:?}"
        );
    }
}

#[test]
fn a_notch_in_a_bore_is_its_width_and_its_depth_from_the_centre() {
    let text = "use std/hole\n\npart hub {\n  body = extrude { length = 5 mm, outline = [{ at = [0 mm, 0 mm], r = 40 mm }] }\n  bore = hole { d = 20 mm, depth = 5 mm }\n  join bore in body.end { at = 0 mm, across = 0 mm }\n  notch = extrude { cut = true, length = 5 mm, outline = [[-3 mm, 0 mm], [3 mm, 0 mm], [3 mm, 13 mm], [-3 mm, 13 mm]] }\n  join notch on body\n}\n";
    assert_eq!(
        words("hub", text),
        ["13", "6", "t = 5", "\u{2300}20", "\u{2300}80"]
    );
}
