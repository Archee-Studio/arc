use arc::Form;

use crate::assembly::{drawn, entities};
use crate::plate::{texts, words};

#[test]
fn a_channel_gives_its_inside_width_between_the_walls() {
    let text = "part channel {\n  material = \"5052\"\n  shell = extrude {\n    outline = [[0 mm, 0 mm], [80 mm, 0 mm], [80 mm, 40 mm], [78 mm, 40 mm], [78 mm, 2 mm], [2 mm, 2 mm], [2 mm, 40 mm], [0 mm, 40 mm]]\n    length = 120 mm\n  }\n  cad = { views = [\"front\", \"top\", \"left\"] }\n}\n";
    let found = words("channel", text);
    assert!(found.iter().any(|text| text == "76"), "{found:?}");
    assert!(!found.iter().any(|text| text == "78"), "{found:?}");
}

#[test]
fn the_sheet_starter_bends_with_one_thickness_all_round() {
    let text = include_str!("../../../../std/templates/sheet/sheet.arcl");
    let text = text.strip_prefix("arc 0.1.0\n\n").unwrap_or(text);
    let found = words("sheet_starter", text);
    for wanted in ["2x R3", "2x R6"] {
        assert!(
            found.iter().any(|text| text == wanted),
            "{wanted} in {found:?}"
        );
    }
}

#[test]
fn a_radial_hole_in_a_tube_is_not_measured_across_the_bore() {
    let text = "part collar {\n  material = \"6061\"\n  body = tube { d = 48 mm, bore = 40 mm, length = 40 mm }\n  port = oil_hole { d = 5 mm, depth = 4 mm }\n  join port in body.side { at = 12 mm, around = 90 deg }\n  cad = { views = [\"front\", \"left\"] }\n}\n\npart oil_hole {\n  in d: length\n  in depth: length\n  bit = cylinder { d = d, length = depth, cut = true }\n}\n";
    let found = words("collar", text);
    assert!(found.iter().any(|text| text.ends_with("48")), "{found:?}");
    assert!(!found.iter().any(|text| text == "44"), "{found:?}");
}

#[test]
fn a_part_on_its_own_layer_keeps_hidden_lines_dashed_and_outlines_heavy() {
    let text = "part block_with_hole {\n  material = \"7075\"\n  body = block { length = 60 mm, width = 40 mm, height = 30 mm }\n  bore = cylinder { d = 10 mm, length = 40 mm, cut = true }\n  join bore in body.end { centred = true }\n  cad = { layer = \"FIXTURE\", views = [\"front\", \"top\", \"left\"] }\n}\n";
    let made = drawn("own_layer", text, Form::Dxf);
    let lines = entities(&made, "LINE");
    let on_layer: Vec<_> = lines
        .iter()
        .filter(|rows| {
            rows.iter()
                .any(|(code, tag)| code == "8" && tag == "FIXTURE")
        })
        .collect();
    let has = |code: &str| {
        on_layer
            .iter()
            .filter(|rows| rows.iter().any(|(own, _)| own == code))
            .count()
    };
    assert!(has("6") > 0);
    assert!(has("370") > 0);
}

#[test]
fn the_valve_starter_keeps_its_seal_groove_clear_of_its_port() {
    let text = include_str!("../../../../std/templates/valve/valve.arcl");
    let text = text.strip_prefix("arc 0.1.0\n\n").unwrap_or(text);
    let (notes, found) = texts("valve_starter", text);
    assert_eq!(notes, Vec::<String>::new());
    for wanted in ["\u{2300}24", "\u{2300}32.4"] {
        assert!(
            found.iter().any(|text| text == wanted),
            "{wanted} in {found:?}"
        );
    }
    assert!(
        !found.iter().any(|text| text.ends_with("19.2")),
        "{found:?}"
    );
}

#[test]
fn two_equal_pins_are_sized_once_as_two() {
    let text = include_str!("../../../../std/templates/fixture/fixture.arcl");
    let text = text.strip_prefix("arc 0.1.0\n\n").unwrap_or(text);
    let (_, found) = texts("fixture_starter", text);
    let pins = |wanted: &str| found.iter().filter(|text| text.trim() == wanted).count();
    assert_eq!(pins("2x \u{2300}12 m6"), 1, "{found:?}");
    assert_eq!(pins("\u{2300}12 m6"), 0, "{found:?}");
}

#[test]
fn the_housing_starter_is_hollow() {
    let file = crate::place::own(module_path!()).join("housing.arcl");
    std::fs::write(
        &file,
        include_str!("../../../../std/templates/housing/housing.arcl"),
    )
    .unwrap();
    let run = std::process::Command::new(env!("CARGO_BIN_EXE_arc"))
        .args([
            "eval",
            "--file",
            file.to_str().unwrap(),
            "housing.mass < 12 kg",
        ])
        .output()
        .unwrap();
    let said = String::from_utf8([run.stdout, run.stderr].concat()).unwrap();
    assert!(said.contains("true"), "{said}");
}
