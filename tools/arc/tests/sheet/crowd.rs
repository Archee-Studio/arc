use arc::{Drawn, Form, Record};
use arc_cad::{Ink, Item};

fn drawn(name: &str, text: &str) -> Drawn {
    let folder = crate::place::own(module_path!()).join(format!("crowd_{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("{name}.arcl"));
    std::fs::write(file, format!("arc 0.1.0\n\n{text}")).unwrap();
    let record = Record::read(&folder).unwrap();
    let file = format!("{name}.arcl");
    record.draw(&file, None, Form::Svg).unwrap()
}

fn label(item: &Item) -> Option<&str> {
    match item {
        Item::Dim(dim) => Some(&dim.label),
        Item::Words(words) => Some(&words.text),
        _ => None,
    }
}

fn texts(made: &Drawn) -> Vec<&str> {
    made.sheet.items.iter().filter_map(label).collect()
}

fn count(made: &Drawn, wanted: &str) -> usize {
    let found = texts(made);
    found.iter().filter(|text| **text == wanted).count()
}

fn dashed(made: &Drawn) -> usize {
    let hidden = |item: &&Item| matches!(item, Item::Stroke(stroke) if stroke.ink == Ink::Hidden);
    made.sheet.items.iter().filter(hidden).count()
}

fn plate(cad: &str) -> String {
    format!(
        "part plate {{\n  base = block {{ length = 60 mm, width = 40 mm, height = 20 mm }}\n  eye = cylinder {{ d = 10 mm, length = 20 mm, cut = true }}\n  join eye in base.top {{ at = 30 mm, across = 0 mm }}\n  cad = {{ {cad} }}\n}}\n"
    )
}

#[test]
fn a_hole_shows_its_depth_even_without_hidden_lines() {
    let views = "views = [\"front\", \"top\"]";
    let depth = drawn("depth", &plate(&format!("{views}, hidden = false")));
    assert!(dashed(&depth) >= 2, "{:?}", depth.sheet.items);
    let none = drawn("none", &plate(&format!("{views}, hidden = \"none\"")));
    assert_eq!(dashed(&none), 0);
    let open = "views = [\"section\", \"right\"], hidden = false";
    assert_eq!(dashed(&drawn("open", &plate(open))), 0);
}

#[test]
fn a_copy_that_cuts_nothing_is_not_drawn_or_counted() {
    let text = "part strip {\n  base = block { length = 100 mm, width = 40 mm, height = 10 mm }\n  eye = cylinder { d = 10 mm, length = 10 mm, cut = true }\n  join eye in base.top { at = [20 mm, 60 mm, 140 mm, 180 mm], across = 0 mm }\n}\n";
    let made = drawn("strip", text);
    let found = texts(&made);
    assert!(found.contains(&"2x \u{2300}10"), "{found:?}");
    assert!(!found.contains(&"4x \u{2300}10"), "{found:?}");
    assert!(!found.contains(&"180") && !found.contains(&"140"));
}

#[test]
fn a_general_tolerance_is_written_once() {
    let twice = "general = \"ISO 2768-mK\", notes = [\"General tolerances ISO 2768-mK.\", \"Break sharp edges.\"]";
    let said = |made: &Drawn| {
        let svg = String::from_utf8(made.bytes.clone()).unwrap();
        svg.matches("2768").count()
    };
    assert_eq!(said(&drawn("once", &plate(twice))), 1);
    assert_eq!(
        said(&drawn("alone", &plate("general = \"ISO 2768-mK\""))),
        1
    );
}

#[test]
fn a_size_that_the_others_already_give_stands_in_brackets() {
    let text = "part pin {\n  head = extrude { outline = [[12 mm, 0 mm], [6 mm, 10 mm], [-6 mm, 10 mm], [-12 mm, 0 mm], [-6 mm, -10 mm], [6 mm, -10 mm]], length = 8 mm }\n  body = cylinder { d = 12 mm, length = 45 mm }\n  join head, body\n}\n";
    let made = drawn("pin", text);
    assert_eq!(count(&made, "(53)"), 1, "{:?}", texts(&made));
    assert_eq!(count(&made, "53"), 0);
}

#[test]
fn a_split_body_keeps_only_sizes_that_end_on_it() {
    let text = "part half {\n  base = block { length = 100 mm, width = 60 mm, height = 40 mm }\n  off = block { length = 15 mm, width = 120 mm, height = 120 mm, cut = true }\n  join off in base.top { at = 50 mm, across = 0 mm }\n}\n";
    let made = drawn("half", text);
    let found = texts(&made);
    assert!(found.contains(&"25"), "{found:?}");
    assert!(!found.contains(&"40"), "{found:?}");
}

#[test]
fn turned_views_stay_in_line() {
    let long = |made: &Drawn| {
        let lines = made.sheet.items.iter().filter_map(|item| match item {
            Item::Stroke(stroke) if stroke.ink == Ink::Outline => Some(&stroke.path),
            _ => None,
        });
        let points = lines.filter_map(|path| match path {
            arc_cad::Path2::Line(a, b) => Some([*a, *b]),
            _ => None,
        });
        let mut all: Vec<f64> = points.flatten().map(|p| p.y).collect();
        all.sort_by(f64::total_cmp);
        all.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        all.len()
    };
    let turned = drawn(
        "turned",
        &plate("views = [\"front\", \"top\"], turn = 90 deg"),
    );
    assert_eq!(long(&turned), 2, "{:?}", turned.sheet.items);
}

#[test]
fn a_slot_just_wider_than_its_bore_is_drawn() {
    let slot = "part key {
  base = block { length = 100 mm, width = 80 mm, height = 16 mm }
  bore = cylinder { d = 12.7 mm, length = 16 mm, cut = true }
  join bore in base.top { at = 50 mm }
  slot = block { length = 4 mm, width = 14 mm, height = 16 mm, cut = true }
  join slot.top on base.top { at = 48 mm, lift = -16 mm }
}
";
    let made = drawn("key", slot);
    assert_eq!((count(&made, "4"), count(&made, "14")), (1, 1));
}

#[test]
fn the_leaders_of_a_small_stepped_shaft_do_not_cross() {
    let text = "use std/gearbox\n\npart small {\n  line = line_shaft { d = 35 mm, hub_d = 40 mm, hub = 40 mm, step_d = 46 mm, collar = 8 mm, next = 0 mm, next_d = 1 mm, back_length = 42 mm, front_length = 72 mm, front_out = true, back_out = false, end_d = 30 mm, end_length = 80 mm }\n}\n";
    let drawn = drawn("small_stepped", text);
    let notes: Vec<String> = drawn.notes.iter().map(|note| note.0.clone()).collect();
    let crossed = notes
        .iter()
        .filter(|note| note.starts_with("the leaders of"));
    assert_eq!(crossed.count(), 0, "{notes:?}");
}
