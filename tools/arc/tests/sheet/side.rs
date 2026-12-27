use std::process::Command;

use arc::{Form, Record};
use arc_cad::{Item, Sheet, tally};

const BLOCKS: &str = r#"
  wall = block { length = 160 mm, width = 10 mm, height = 150 mm }
  shelf = block { length = 160 mm, width = 100 mm, height = 10 mm, round = 12 mm, corners = ["front left", "front right"] }
  join shelf on wall { back = 0 mm, bottom = 0 mm }
"#;

const PROFILE: &str = r#"
  wall = extrude { length = 160 mm, view = "left", outline = [[0 mm, 0 mm], [100 mm, 0 mm], [100 mm, 10 mm], [10 mm, 10 mm], [10 mm, 150 mm], [0 mm, 150 mm]] }
"#;

const REST: &str = r#"
  rib = extrude { length = 8 mm, view = "left", outline = [[0 mm, 0 mm], [60 mm, 0 mm], [0 mm, 60 mm]] }
  join rib on wall.front, SHELF.top { centred = true }
  anchors = hole { d = 11 mm, depth = 10 mm }
  join anchors in wall.front { left = 20 mm, right = 20 mm, top = [20 mm, 80 mm] }
  pins = hole { d = 9 mm, depth = 10 mm }
  join pins in SHELF.top { back = 65 mm, pitch = 70 mm }
  cad = { sheet = "A3" }
"#;

const PLATE: &str = "  b = block { length = 100 mm, width = 60 mm, height = 20 mm }
  h = hole { d = 8 mm, depth = 20 mm }
";

fn text(body: &str) -> String {
    format!("arc 0.1.0\n\nuse std/hole\n\npart a {{\n{body}\n}}\n")
}

fn run(name: &str, verb: &str, body: &str) -> String {
    let folder = crate::place::own(module_path!()).join(format!("side_{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("a.arcl");
    std::fs::write(&file, text(body)).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg(verb)
        .arg(&file)
        .output()
        .unwrap();
    String::from_utf8([done.stdout, done.stderr].concat()).unwrap()
}

fn landed(name: &str, body: &str, wanted: &[&str]) {
    let text = run(name, "read", body);
    for line in wanted {
        assert!(text.contains(line), "{line}\n{text}");
    }
}

fn drawn(name: &str, body: &str) -> Sheet {
    let folder = crate::place::own(module_path!()).join(format!("side_{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("a.arcl"), text(body)).unwrap();
    let record = Record::read(&folder).unwrap();
    record.draw("a.arcl", None, Form::Svg).unwrap().sheet
}

fn labels(sheet: &Sheet) -> Vec<&str> {
    let dims = sheet.items.iter().filter_map(|item| match item {
        Item::Dim(dim) => Some(dim.label.as_str()),
        _ => None,
    });
    let mut dims: Vec<&str> = dims.collect();
    dims.sort_unstable();
    dims
}

fn says(sheet: &Sheet, wanted: &str) -> bool {
    let word = |item: &Item| matches!(item, Item::Words(words) if words.text == wanted);
    sheet.items.iter().any(word)
}

#[test]
fn a_place_reads_the_same_however_the_solid_was_made() {
    for (name, body, shelf) in [("blocks", BLOCKS, "shelf"), ("profile", PROFILE, "wall")] {
        let rib = format!(
            "rib: touches wall.front and {shelf}.top; 8 left to right, 60 front to back, 60 high, seen from the left; `join rib on wall.front, {shelf}.top {{ centred = true }}`"
        );
        let pins = format!(
            "`join pins in {shelf}.top {{ left = 45 mm, right = 45 mm, back = 65 mm }}`; nearest edge left 45, right 45, front 35, back 65"
        );
        landed(
            name,
            &format!("{body}{}", REST.replace("SHELF", shelf)),
            &[
                &rib,
                "`join anchors in wall.front { left = 20 mm, right = 20 mm, top = [20 mm, 80 mm] }`; nearest edge left 20, right 20, bottom 70, top 20",
                &pins,
            ],
        );
    }
}

#[test]
fn the_sheet_shows_the_stated_sizes_once() {
    let sheet = drawn(
        "sheet",
        &format!("{BLOCKS}{}", REST.replace("SHELF", "shelf")),
    );
    let tally = tally(&sheet);
    let wanted = [
        "10", "10", "100", "150", "160", "20", "20", "20", "60", "60", "65", "70", "8", "80",
    ];
    assert_eq!(labels(&sheet), wanted);
    assert_eq!((tally.twice, tally.loose, tally.texts), (0, 0, 0));
}

#[test]
fn a_corner_round_on_the_centre_of_a_hole_hides_no_size() {
    let plate = |round: u32| {
        format!(
            "  in across = 90 mm given \"the sketch\"
  in up = 50 mm given \"the sketch\"
  b = extrude {{ length = 12 mm, outline = [[0 mm, 0 mm, {round} mm], [110 mm, 0 mm, {round} mm], [110 mm, 70 mm, {round} mm], [0 mm, 70 mm, {round} mm]] }}
  h = hole {{ d = 9 mm, depth = 12 mm }}
  join h in b.end {{ at = [55 mm - across / 2, 55 mm + across / 2], across = [35 mm - up / 2, 35 mm + up / 2] }}"
        )
    };
    for round in [8, 10, 12] {
        let sheet = drawn(&format!("centre_{round}"), &plate(round));
        assert_eq!(labels(&sheet), ["110", "50", "70", "90"], "R{round}");
        let tally = tally(&sheet);
        assert_eq!((tally.twice, tally.loose), (0, 0), "R{round}");
    }
}

#[test]
fn a_given_size_the_sheet_leaves_out_gets_a_note() {
    let plate = |hint: &str| {
        format!(
            "  in load = 9 kN given \"the brief\"
  in many = 2 given \"the brief\"
  in size = 8 mm given \"the brief\"
  in spare = 33 mm given \"the brief\"
  in pitch = 70 mm given \"the brief\"
  b = block {{ length = 100 mm, width = 60 mm, height = 20 mm }}
  h = hole {{ d = size, depth = 20 mm }}
  join h in b.top {{ pitch = [pitch, 0 mm], count = many, centred = true }}
  cad = {{ {hint} }}"
        )
    };
    let text = run("absent", "verify", &plate("dims = false"));
    assert!(text.contains("a.pitch: 70 mm is given, but"), "{text}");
    assert!(text.contains("a.size: 8 mm is given, but"), "{text}");
    assert_eq!(text.matches("is given, but").count(), 2, "{text}");
    for hint in [
        "",
        "dims = false, notes = [\"2 holes \u{2300}8, 70 apart\"]",
    ] {
        let text = run("present", "verify", &plate(hint));
        assert!(
            text.contains("\npass") && !text.contains("is given, but"),
            "{text}"
        );
    }
}

#[test]
fn a_named_corner_shows_its_radius_where_one_end_is_cut_away() {
    let notch = "  b = block { length = 100 mm, width = 16 mm, height = 80 mm }
  cut r = block { length = 80 mm, width = 14 mm, height = 40 mm }
  join r in b.back { centred = true, bottom = 0 mm }
  cut n = block { length = 30 mm, width = 16 mm, height = 20 mm, round = 5 mm, corners = [\"top left\", \"top right\"] }
  join n in b.front { centred = true, bottom = 0 mm }";
    let text = run("radius", "verify", notch);
    assert!(text.starts_with("pass"), "{text}");
    let sheet = drawn("radius", notch);
    assert!(says(&sheet, "2x R5"), "{:?}", sheet.items);
}

#[test]
fn every_kind_of_place_lands() {
    let grid = "  join h in b.top { pitch = [25 mm, 30 mm], count = [4, 2] }";
    landed(
        "grid",
        &format!("{PLATE}{grid}"),
        &[
            "h: 8x",
            "left = [12.5 mm, 37.5 mm, 62.5 mm, 87.5 mm], front = 15 mm, back = 15 mm",
        ],
    );
    let row =
        "  join h in b.top { left = 10 mm, pitch = [20 mm, 0 mm], count = 5, centred = true }";
    landed(
        "row",
        &format!("{PLATE}{row}"),
        &["left = [10 mm, 30 mm, 50 mm, 70 mm, 90 mm], centred = true"],
    );
    let pad = "  p = extrude { length = 5 mm, outline = [[0 mm, 0 mm], [30 mm, 0 mm], [30 mm, 20 mm], [0 mm, 20 mm]] }
  join p on b.top { right = 10 mm, front = 5 mm }
  c = cylinder { d = 12 mm, length = 25 mm }
  join c on p.top { centred = true }
  join h in b.left { centred = true }";
    landed(
        "pad",
        &format!("{PLATE}{pad}"),
        &[
            "p: touches b.top and c.bottom; 30 left to right, 20 front to back, 5 high; `join p on b.top { right = 10 mm, front = 5 mm }`",
            "c: touches p.top; 12 left to right, 12 front to back, 25 high; `join c on p.top { centred = true }`",
            "h: hole d 8 left to right (+x), blind in b, 20 deep of 100; `join h in b.left { centred = true }`",
        ],
    );
    landed(
        "first",
        "  wall = block { length = 100 mm, width = 10 mm, height = 60 mm }
  base = block { length = 100 mm, width = 60 mm, height = 10 mm }
  join wall on base.top { back = 0 mm }",
        &[
            "wall: touches base.top; 100 left to right, 10 front to back, 60 high; `join wall on base.top { back = 0 mm }`",
            "base: stands first; 100 left to right, 60 front to back, 10 high",
        ],
    );
    landed(
        "from",
        "  w = block { length = 100 mm, width = 10 mm, height = 80 mm }
  f = block { length = 100 mm, width = 60 mm, height = 10 mm }
  join f on w.front { bottom = 0 mm }
  h = hole { d = 8 mm, depth = 10 mm }
  join h in f.top { back = 40 mm, from = w.back, centred = true }",
        &[
            "`join h in f.top { back = 30 mm, centred = true }`; nearest edge left 50, right 50, front 30, back 40",
        ],
    );
    landed(
        "slope",
        "  b = extrude { length = 80 mm, outline = [[0 mm, 0 mm], [60 mm, 0 mm], [60 mm, 20 mm], [0 mm, 60 mm]] }
  h = hole { d = 8 mm, depth = 15 mm }
  join h in b.side3 { left = 20 mm, top = 15 mm }",
        &["starts 20 from the left, 12.48 from the front, 51.68 from the bottom of the part"],
    );
    landed(
        "bar",
        "  b = cylinder { d = 40 mm, length = 120 mm }
  h = hole { d = 8 mm, depth = 20 mm }
  join h in b.top { left = [20 mm, 100 mm], centred = true }",
        &[
            "2x hole d 8 top to bottom (-z), blind in b, 20 deep of 40; `join h in b.top { left = 20 mm, right = 20 mm, centred = true }`",
        ],
    );
}

#[test]
fn a_hole_into_a_hollow_is_through() {
    landed(
        "hollow",
        &format!(
            "{PLATE}  i = block {{ length = 90 mm, width = 50 mm, height = 15 mm, cut = true }}
  join i in b.top {{ centred = true }}
  g = hole {{ d = 6 mm, depth = 5 mm }}
  join g in b.bottom {{ centred = true }}
  join h in b.left {{ centred = true }}"
        ),
        &["g: hole d 6 bottom to top (+z), through b, 5 thick"],
    );
}

#[test]
fn a_place_said_too_little_or_too_much_gets_one_line_with_the_fix() {
    let corner = "  f = block { length = 100 mm, width = 90 mm, height = 10 mm }
  join f on b { back = 0 mm, bottom = 0 mm }
  join h in f.top { front = 9 mm, centred = true }
  r = extrude { length = 8 mm, view = \"right\", outline = [[0 mm, 0 mm], [9 mm, 0 mm], [0 mm, 9 mm]] }
  join r on b.front, f.top { centred = true }";
    let wide = "  join h in b.top { centred = true }
  t = block { length = 80 mm, width = 60 mm, height = 5 mm }
  join t on b.top { left = 0 mm, right = 0 mm }";
    for (name, body, say, fix) in [
        (
            "under",
            "  join h in b.top { left = 20 mm }",
            "nothing says where `h` is from front to back on `b.top`",
            "add `front = 20 mm`, `back = 20 mm` or `centred = true`",
        ),
        (
            "over",
            wide,
            "`left` and `right` together need `t` to be 100 mm long there, but it is 80 mm",
            "keep one of the two, or make it 100 mm long",
        ),
        (
            "settled",
            "  join h in b.top { top = 5 mm, centred = true }",
            "`top` is already settled by the face it is joined to",
            "use left, right, front, back",
        ),
        (
            "open",
            "  join h in b { left = 5 mm, centred = true }",
            "`h` does not say which side of `b` it enters",
            "`join h in b.top { ... }`",
        ),
        (
            "mixed",
            "  join h in b.top { left = 5 mm, at = 5 mm }",
            "`at` does not go with a side",
            "write `join h in b.top { left = 5 mm, front = 5 mm }`",
        ),
        (
            "pitch",
            "  join h in b.top { pitch = 30 mm }",
            "`pitch` could run in more than one direction",
            "left to right then front to back, such as pitch = [30 mm, 0 mm]",
        ),
        (
            "turned",
            corner,
            "`r` seen from the right meets `b.front` and `f.top` with an edge",
            "write view = \"left\" in `r`",
        ),
    ] {
        let text = run(name, "verify", &format!("{PLATE}{body}"));
        assert!(text.contains(say) && text.contains(fix), "{name}\n{text}");
        assert!(text.contains("1 problem\n"), "{name}\n{text}");
    }
}

#[test]
fn the_notes_the_sheet_writes_itself_stand_line_under_line() {
    let folder = crate::place::own(module_path!()).join("own_notes");
    std::fs::create_dir_all(&folder).unwrap();
    let text = "arc 0.1.0\n\npart pin {\n  cad = { general = \"ISO 2768-mK\", edges = [-0.3 mm, 0.3 mm] }\n  body = cylinder { d = 20 mm, length = 60 mm }\n}\n";
    std::fs::write(folder.join("pin.arcl"), text).unwrap();
    let drawn = Record::read(&folder)
        .unwrap()
        .draw("pin.arcl", None, Form::Svg);
    let drawn = drawn.unwrap();
    let heights: Vec<f64> = ["General tolerances ISO 2768-mK", "Units: mm"]
        .iter()
        .map(|wanted| {
            let items = drawn.sheet.frame.iter().chain(&drawn.sheet.items);
            let mut texts = items.filter_map(|item| match item {
                Item::Words(text) if text.text == *wanted => Some(text.at.y),
                _ => None,
            });
            texts.next().unwrap()
        })
        .collect();
    let gap = heights[1] - heights[0];
    assert!(gap > 3.0 && gap < 8.0, "{gap}");
}
