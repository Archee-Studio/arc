use arc::{Drawn, Form, Record};
use arc_cad::{Ink, Item, Path2};

const STACK: &str = r#"arc 0.1.0

use std/bolt

part lid {
  in name = "Lid"
  material = "S235"
  plate = block { length = 120 mm, width = 80 mm, height = 18 mm }
  holes = hole { d = 13 mm, depth = 18 mm }
  join holes in plate.top { left = 25 mm, right = 25 mm, centred = true }
}

part stack {
  name = "May ep"
  low = lid { name = "Base" }
  lid = lid {}
  join lid.plate on low.plate.top { centred = true }
  bolts = bolt { size = "M12", length = 60 mm }
  join bolts in lid.plate.top { at = [25 mm, 95 mm], lift = bolts.table.head }
  nuts = nut { size = "M12" }
  join nuts on low.plate.bottom { at = [25 mm, 95 mm] }
  cad = { views = ["front", "top"], HINTS }
}
"#;

fn drawn(name: &str, hints: &str) -> Drawn {
    let folder = crate::place::own(module_path!()).join(format!("tongue_{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("a.arcl"), STACK.replace("HINTS", hints)).unwrap();
    let record = Record::read(&folder).unwrap();
    record.draw("a.arcl", None, Form::Svg).unwrap()
}

fn words(drawn: &Drawn) -> Vec<String> {
    let said = drawn
        .sheet
        .items
        .iter()
        .chain(&drawn.sheet.frame)
        .flat_map(|item| match item {
            Item::Sign(sign) => sign.placed(),
            own => vec![own.clone()],
        })
        .filter_map(|item| match item {
            Item::Words(words) => Some(words.text),
            _ => None,
        });
    said.collect()
}

fn notes(drawn: &Drawn) -> String {
    format!("{:?}", drawn.notes)
}

fn hatches(drawn: &Drawn) -> usize {
    let items = drawn.sheet.items.iter();
    items.filter(|item| matches!(item, Item::Hatch(_))).count()
}

fn breaks(drawn: &Drawn) -> usize {
    let waves = |item: &&Item| matches!(item, Item::Stroke(stroke) if stroke.ink == Ink::Thin && matches!(stroke.path, Path2::Poly(_)));
    drawn.sheet.items.iter().filter(waves).count()
}

#[test]
fn one_word_turns_the_whole_sheet_and_names_what_it_cannot() {
    let found = drawn(
        "whole",
        r#"language = "vi", notes = ["Lap rap xong moi son"]"#,
    );
    let words = words(&found);
    for known in [
        "NAME",
        "QTY",
        "MATERIAL",
        "SCALE",
        "Lid",
        "Bolt M12 x 55",
        "Nut M12",
    ] {
        assert!(
            !words.iter().any(|word| word == known),
            "{known}: {words:?}"
        );
    }
    let said = notes(&found);
    assert!(
        said.contains("`May ep`, `Lap rap xong moi son`; write"),
        "{said}"
    );
}

#[test]
fn a_standard_puts_codes_apart_and_leaves_unknown_fields_empty() {
    let hints = r#"standard = "TCVN", language = "en", title = { name = "Press", drawn = ["A. Name", "20.12"], page = 1 }"#;
    let found = drawn("codes", hints);
    let words = words(&found);
    for wanted in [
        "Code", "M12x60", "Bolt", "A. Name", "20.12", "Sheet", "Sheets", "Checked",
    ] {
        assert!(
            words.iter().any(|word| word == wanted),
            "{wanted}: {words:?}"
        );
    }
    assert!(found.notes.is_empty(), "{}", notes(&found));
}

#[test]
fn a_list_that_fills_the_sheet_goes_on_beside_the_title_block() {
    let columns = |row: &str| {
        let hints = format!(
            r#"standard = "TCVN", language = "en", sheet = "A2", scale = 0.5, parts = {{ row = {row} }}"#
        );
        let found = drawn(&format!("full{}", row.len()), &hints);
        words(&found).iter().filter(|word| *word == "Code").count()
    };
    assert_eq!(columns("8 mm"), 1);
    assert_eq!(columns("60 mm"), 2);
}

#[test]
fn one_fastener_of_a_kind_is_opened_unless_told_otherwise() {
    let open = drawn("open", "");
    assert_eq!((hatches(&open), breaks(&open)), (2, 2));
    assert_eq!(hatches(&drawn("shut", "open = false")), 0);
    assert_eq!(hatches(&drawn("cut", "sections = []")), hatches(&open));
}
