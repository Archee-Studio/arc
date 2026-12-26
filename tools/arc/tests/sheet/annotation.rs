use std::fmt::Write;
use std::path::Path;

use arc::{Drawn, Form, Record};
use arc_cad::{Angle, Dim, Item, Radius};

mod seats;

fn made(far: f64, cad: &str) -> Drawn {
    let test = std::thread::current();
    let test = test.name().unwrap().replace("::", "_");
    let folder = crate::place::own(module_path!()).join(format!("annotation_{test}"));
    std::fs::create_dir_all(&folder).unwrap();
    let text = format!(
        "arc 0.1.0\n\npart tab {{\n  body = extrude {{ length = 6 mm, outline = [[0 mm, 0 mm], [60 mm, 0 mm], [60 mm, 20 mm], [30 mm, 50 mm], [0 mm, 50 mm, 10 mm]] }}\n  bore = cylinder {{ d = 12 mm, length = 6 mm, cut = true }}\n  join bore in body.end {{ at = 15 mm, across = {far} mm }}\n  cad = {{ frame = false, scale = 0.5, {cad} }}\n}}\n"
    );
    std::fs::write(folder.join("tab.arcl"), text).unwrap();
    let record = Record::read(&folder).unwrap();
    record.draw("tab.arcl", None, Form::Svg).unwrap()
}

fn only(dims: &str) -> Drawn {
    made(20.0, &format!("auto = false, dims = [{dims}]"))
}

fn said(made: &Drawn) -> Vec<&str> {
    let notes = made.notes.iter().map(|note| note.0.as_str());
    notes
        .filter(|note| !note.starts_with("the sizes do not fix"))
        .collect()
}

fn near(found: f64, wanted: f64) {
    assert!((found - wanted).abs() < 1e-6, "{found} {wanted}");
}

fn dims(made: &Drawn) -> Vec<&Dim> {
    let items = made.sheet.items.iter();
    items
        .filter_map(|item| match item {
            Item::Dim(dim) => Some(dim),
            _ => None,
        })
        .collect()
}

fn rounds(made: &Drawn) -> Vec<&Radius> {
    let items = made.sheet.items.iter();
    items
        .filter_map(|item| match item {
            Item::Radius(radius) => Some(&**radius),
            _ => None,
        })
        .collect()
}

fn angles(made: &Drawn) -> Vec<&Angle> {
    let items = made.sheet.items.iter();
    items
        .filter_map(|item| match item {
            Item::Angle(angle) => Some(angle),
            _ => None,
        })
        .collect()
}

#[test]
fn a_chain_stands_in_one_row_on_its_side() {
    let made = only("{ length = [\"bottom\", \"bore\", \"top\"], side = \"left\", row = 1 }");
    assert_eq!(said(&made), Vec::<&str>::new());
    let found = dims(&made);
    let labels: Vec<&str> = found.iter().map(|dim| dim.label.as_str()).collect();
    assert_eq!(labels, ["20", "30"]);
    let (a, b) = (found[0].ends(), found[1].ends());
    near(a.0.to(a.1), 10.0);
    near(a.1.to(b.0), 0.0);
    near(found[0].a.x - a.0.x, 10.0);
}

#[test]
fn rows_from_one_base_step_away_from_the_part() {
    let text =
        "{ length = [\"left\", \"bore\", \"right\"], side = \"below\", row = 1, base = true }";
    let made = only(text);
    assert_eq!(said(&made), Vec::<&str>::new());
    let found = dims(&made);
    let labels: Vec<&str> = found.iter().map(|dim| dim.label.as_str()).collect();
    assert_eq!(labels, ["15", "60"]);
    let (a, b) = (found[0].ends().0, found[1].ends().0);
    near(a.x - b.x, 0.0);
    near(a.y - b.y, 10.0);
}

#[test]
fn a_radius_and_a_diameter_take_the_form_and_direction_asked_for() {
    let made = only(
        "{ radius = \"corner5.round\", toward = 135 deg, form = \"centre\" }, { diameter = \"bore\", toward = 60 deg, form = \"across\" }",
    );
    assert_eq!(said(&made), Vec::<&str>::new());
    let found = rounds(&made);
    let [radius, whole] = found.as_slice() else {
        panic!("{} marks", found.len());
    };
    assert_eq!(radius.label, "R10");
    near(radius.path[0].to(radius.center), 0.0);
    near(radius.tip.to(radius.center), 5.0);
    near(radius.tip.x - radius.center.x, -5.0 * 0.5_f64.sqrt());
    assert_eq!(whole.label, "\u{2300}12");
    near(whole.heads[0].0.to(whole.heads[1].0), 6.0);
    near(whole.tip.x - whole.center.x, 1.5);
}

#[test]
fn an_angle_stands_on_the_side_asked_for() {
    for (side, wanted) in [("left", 45.0), ("above", 135.0)] {
        let made = only(&format!(
            "{{ angle = [\"side3\", \"side1\"], side = \"{side}\" }}"
        ));
        assert_eq!(said(&made), Vec::<&str>::new());
        let found = angles(&made);
        near(found[0].sweep.to_degrees(), wanted);
        assert_eq!(found[0].label, format!("{wanted}\u{b0}"));
    }
}

#[test]
fn a_record_changes_one_choice_and_the_rest_stays() {
    let labels = |made: &Drawn| {
        let dims = dims(made).into_iter().map(|dim| dim.label.clone());
        let rounds = rounds(made).into_iter().map(|round| round.label.clone());
        let angles = angles(made).into_iter().map(|angle| angle.label.clone());
        let mut found: Vec<String> = dims.chain(rounds).chain(angles).collect();
        found.sort();
        found
    };
    let plain = made(20.0, "turn = 0 deg");
    let asked = made(20.0, "dims = [{ diameter = \"bore\", toward = 200 deg }]");
    assert_eq!(labels(&plain), labels(&asked));
    let found = rounds(&asked);
    let bore = found.iter().find(|round| round.label == "\u{2300}12");
    let bore = bore.unwrap();
    near(
        bore.tip.x - bore.center.x,
        3.0 * 200.0_f64.to_radians().cos(),
    );
}

#[test]
fn a_mark_follows_its_feature_when_the_design_changes() {
    let text =
        "auto = false, dims = [{ length = [\"bottom\", \"bore\"], side = \"left\", row = 1 }]";
    for far in [17.0, 20.0, 23.0] {
        let made = made(far, text);
        assert_eq!(said(&made), Vec::<&str>::new());
        let found = dims(&made);
        assert_eq!(found[0].label, format!("{far}"));
        let (a, b) = found[0].ends();
        near(a.to(b), far / 2.0);
    }
}

#[test]
fn a_mark_that_names_nothing_real_is_said_and_never_drawn() {
    for (text, wanted) in [
        (
            "{ diameter = \"bor\" }",
            "nothing is called `bor`; did you mean `bore`?",
        ),
        (
            "{ length = [\"left\", \"bore\"], side = \"below\", shift = [3 mm, 2 mm] }",
            "holds no points",
        ),
        (
            "{ length = [\"left\", \"bore\"], say = \"16\" }",
            "say must hold <>",
        ),
        ("{ radius = \"side1\" }", "`side1` is not round here"),
        (
            "{ length = [\"side3\", \"top\"], side = \"left\" }",
            "use its \"start\" or \"end\"",
        ),
    ] {
        let made = only(text);
        assert_eq!(said(&made).len(), 1, "{:?}", made.notes);
        assert!(made.notes[0].0.contains(wanted), "{:?}", made.notes);
        assert!(dims(&made).is_empty() && rounds(&made).is_empty());
    }
}

#[test]
fn a_sheet_with_a_size_missing_or_given_twice_is_a_fault() {
    let whole = made(20.0, "centres = true");
    assert_eq!(whole.notes, []);
    let hidden = made(20.0, "dims = [{ hide = \"bore\" }]");
    assert!(
        hidden
            .notes
            .iter()
            .any(|note| note.0.contains("do not fix bore")),
        "{:?}",
        hidden.notes
    );
    let chain = "{ length = [\"left\", \"bore\", \"right\"], side = \"below\" }";
    let total = "{ length = [\"left\", \"right\"], side = \"below\", row = 2 }";
    let twice = made(20.0, &format!("dims = [{chain}, {total}]"));
    assert!(
        twice
            .notes
            .iter()
            .any(|note| note.0.contains("60.00 repeats")),
        "{:?}",
        twice.notes
    );
}

fn fed(line: &str) -> Vec<(String, bool)> {
    let text = format!(
        "arc 0.1.0\n\nuse std/hole\n\npart tab {{\n  in wide = 100 mm\n  in tall = 50 mm\n  in back = 35 mm\n  in up = 20 mm\n  in bore = 12 mm\n  in count = 1\n{line}\n  t = 6 mm\n  body = extrude {{ length = t, outline = [[0 mm, 0 mm], [wide, 0 mm], [wide, tall], [0 mm, tall]] }}\n  eye = hole {{ d = bore, depth = t }}\n  join eye in body.end {{ at = wide - back, across = up }}\n}}\n"
    );
    let record = Record::new([("tab.arcl".to_owned(), text)].into());
    let made = record.draw("tab.arcl", None, Form::Svg).unwrap();
    let inputs = made.sheet.told.iter().filter(|one| one.kind == "input");
    let sized = |one: &arc_cad::Told| one.facts.iter().any(|fact| fact.1.flag() == Some(true));
    inputs.map(|one| (one.name.clone(), sized(one))).collect()
}

#[test]
fn every_input_that_shows_is_written_before_other_sizes() {
    let all = ["wide", "tall", "back", "up", "bore"];
    let all: Vec<(String, bool)> = all.iter().map(|name| ((*name).to_owned(), true)).collect();
    assert_eq!(fed(""), all);
    let left = fed("  in spare = 5 mm");
    assert!(left.iter().all(|(name, _)| name != "spare"));
}

#[test]
fn a_diameter_is_written_inside_or_outside_its_circle() {
    let spot = |place: &str| {
        let text = format!(
            "arc 0.1.0\n\npart tab {{\n  body = cylinder {{ d = 90 mm, length = 6 mm }}\n  eye = cylinder {{ d = 30 mm, length = 6 mm, cut = true }}\n  join eye in body.end\n  cad = {{ views = [\"right\"], scale = 1, dims = [{{ diameter = \"eye\", write = \"{place}\" }}] }}\n}}\n"
        );
        let record = Record::new([("tab.arcl".to_owned(), text)].into());
        let made = record.draw("tab.arcl", None, Form::Svg).unwrap();
        let eye = rounds(&made)
            .into_iter()
            .find(|round| round.label.ends_with("30"));
        let eye = eye.unwrap();
        (eye.text.x - eye.center.x).hypot(eye.text.y - eye.center.y)
    };
    assert!(spot("inside") < 15.0);
    assert!(spot("outside") > 15.0);
}

fn shown(made: &Drawn, value: &str) -> bool {
    let words = made
        .sheet
        .items
        .iter()
        .any(|item| matches!(item, Item::Words(words) if words.text == format!("t = {value}")));
    let told = made.notes.iter().any(|note| {
        note.0.contains("fit no chosen view")
            && note.0.split([' ', ',', ';']).any(|word| word == value)
    });
    dims(made).iter().any(|dim| dim.label == value) || words || told
}

#[test]
fn every_overall_size_is_drawn_or_named() {
    let slit = "  ring = tube { d = 32 mm, bore = 25 mm, length = 12 mm }\n  cut = extrude { length = 12 mm, cut = true, outline = [[12 mm, -1 mm], [17 mm, -1 mm + 5 mm * tan(30 deg)], [17 mm, 1 mm + 5 mm * tan(30 deg)], [12 mm, 1 mm]] }\n  join cut in ring.end { at = 0 mm, across = 0 mm }\n";
    let block = "  body = block { length = 70 mm, width = 26 mm, height = 14 mm }\n  bore = cylinder { d = 9 mm, length = 14 mm, cut = true }\n  join bore in body.top { at = 20 mm, across = 0 mm }\n";
    let tab = "  body = extrude { length = 6 mm, outline = [[0 mm, 0 mm], [60 mm, 0 mm], [60 mm, 20 mm], [30 mm, 50 mm], [0 mm, 50 mm, 10 mm]] }\n  bore = cylinder { d = 12 mm, length = 6 mm, cut = true }\n  join bore in body.end { at = 15 mm, across = 20 mm }\n";
    let mut checked = 0;
    let shapes = [
        (slit, &["12"][..]),
        (block, &["70", "26", "14"][..]),
        (tab, &["60", "50", "6"][..]),
    ];
    for (body, owed) in shapes {
        for views in [
            "\"right\"",
            "\"front\"",
            "\"top\"",
            "\"left\", \"top\"",
            "\"iso\"",
            "\"section_top\"",
        ] {
            let text =
                format!("arc 0.1.0\n\npart one {{\n{body}  cad = {{ views = [{views}] }}\n}}\n");
            let record = Record::new([("one.arcl".to_owned(), text.clone())].into());
            let made = record.draw("one.arcl", None, Form::Svg).unwrap();
            for value in owed {
                let labels: Vec<&str> = dims(&made).iter().map(|dim| dim.label.as_str()).collect();
                assert!(
                    shown(&made, value),
                    "{views} {value}: {labels:?} {:?}\n{text}",
                    made.notes
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 42);
}
