use std::collections::BTreeMap;

use arc::Record;

fn told(text: &str) -> Vec<String> {
    let text = format!("arc 0.1.0\n\n{text}");
    let record = Record::new(BTreeMap::from([("rig.arcl".to_owned(), text)]));
    let found = record.check();
    found.problems.into_iter().map(|one| one.message).collect()
}

fn only(text: &str, words: &str) {
    let told = told(text);
    assert!(told.len() == 1 && told[0].contains(words), "{told:?}");
}

fn sound(text: &str) {
    assert_eq!(told(text), Vec::<String>::new());
}

const LOOP: &str = r#"
part strap {
  ENDLESS
  body = tube { d = 60 mm, bore = 56 mm, length = 20 mm }
}

part frame {
  floor = block { length = 200 mm, width = 80 mm, height = 10 mm }
  one = block { length = 10 mm, width = 80 mm, height = 100 mm }
  two = block { length = 10 mm, width = 80 mm, height = HIGH }
  join one on floor.top { left = 0 mm }
  join two on floor.top { right = 0 mm }
}

part rod {
  body = cylinder { d = 20 mm, length = 180 mm }
}

part rig {
  frame = frame {}
  rod = rod {}
  wheel = tube { d = 56 mm, bore = 20 mm, length = 20 mm }
  strap = strap {}
  join rod on frame.one.right { centred = true }
  join wheel on rod.body { at = 60 mm }
  join strap.body on wheel
}
"#;

const POT: &str = r#"
part pot {
  cad = { kind = "cast", cast = "R3, draft 2" }
  least_wall = 6 mm
  body = block { length = 100 mm, width = 100 mm, height = 100 mm }
  room = block { length = 80 mm, width = 80 mm, height = 80 mm, cut = true }
  join room in body.top { lift = -ROOF, centred = true }
  MOUTH
}
"#;

const ROW: &str = r#"
part tray {
  cad = { general = "ISO 2768-mK" }
  body = block { length = 60 mm, width = 40 mm, height = 40 mm }
  slot = block { length = 40.5 mm, width = 40 mm, height = 20 mm, cut = true }
  join slot in body.top { left = 10 mm }
}

part slug {
  cad = { general = "ISO 2768-mK" }
  body = block { length = 40 mm, width = 30 mm, height = 20 mm }
}

part rig {
  play = { of = "slug", to = "tray", least = LEAST, most = 1.2 mm }
  tray = tray {}
  slug = slug {}
  join slug on tray.body.top { left = 10 mm, front = 5 mm, lift = -20 mm }
}
"#;

#[test]
fn a_loop_round_a_rod_held_at_both_ends_cannot_come_off() {
    let rig = |mark: &str, high: &str| LOOP.replace("ENDLESS", mark).replace("HIGH", high);
    only(&rig("endless = true", "100 mm"), "cannot come off");
    sound(&rig("", "100 mm"));
    sound(&rig("endless = true", "20 mm"));
}

#[test]
fn a_casting_opens_its_hollow_and_keeps_its_wall() {
    let mouth = "neck = cylinder { d = 30 mm, length = 30 mm, cut = true }\n  join neck in body.top { centred = true }";
    let pot = |roof: &str, mouth: &str| POT.replace("ROOF", roof).replace("MOUTH", mouth);
    only(&pot("10 mm", ""), "closed hollow");
    sound(&pot("10 mm", mouth));
    only(&pot("4 mm", mouth), "4 mm thick");
}

#[test]
fn a_row_of_sizes_is_added_up_against_its_gap() {
    let row = |least: &str| ROW.replace("LEAST", least);
    sound(
        &row("0 mm")
            .replace("40.5 mm", "41 mm")
            .replace("1.2 mm", "2 mm"),
    );
    let text = row("0.4 mm");
    only(&text, "over 2 sizes");
    sound(
        &text
            .replace(
                "cad = { general = \"ISO 2768-mK\" }\n  body = block { ",
                "body = block { cad = { tolerances = { length = 0.02 mm } }, ",
            )
            .replace(
                "cut = true }",
                "cut = true, cad = { tolerances = { length = 0.02 mm } } }",
            ),
    );
}
