use std::fs;
use std::process::Command;

const PLATE: &str = "arc 0.1.0

part plate {
  cad = { views = [\"front\", \"left\"], scale = 1 }
  body = extrude { outline = [[0 mm, 0 mm], [160 mm, 0 mm], [160 mm, 90 mm], [0 mm, 90 mm]], length = 12 mm }
  bore = cylinder { d = 50 mm, length = 12 mm, cut = true }
  join bore in body.end { at = 80 mm, across = 45 mm }
}
";

const BORE: &str = "for c in circle\n  where c.d == 50 mm\n  set c { d = 55 mm }";
const SIZE: &str = "for s in size\n  where s.value == 50 mm\n  delete s";
const WIDE: &str = "for s in size\n  where s.value == 160 mm\n  delete s";

fn arc(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (out.status.code().unwrap(), String::from_utf8(text).unwrap())
}

fn spot(name: &str) -> String {
    let folder = crate::place::own(module_path!()).join("review");
    fs::create_dir_all(&folder).unwrap();
    folder.join(name).to_str().unwrap().to_owned()
}

fn sheet(end: &str) -> String {
    let (file, out) = (spot(&format!("{end}.arcl")), spot(&format!("plate.{end}")));
    fs::write(&file, PLATE).unwrap();
    let (code, text) = arc(&["render", &file, "--to", end, "-o", &out]);
    assert_eq!(code, 0, "{text}");
    out
}

const DRAWN: [&str; 5] = ["views disagree", "size", "no size", "no place", "count"];

fn kinds(text: &str) -> Vec<&str> {
    let heads = text.lines().filter_map(|line| line.split_once(". "));
    let mut found: Vec<&str> = heads
        .filter_map(|(_, rest)| rest.split([',', '(']).next())
        .map(str::trim)
        .filter(|kind| DRAWN.contains(kind))
        .collect();
    found.dedup();
    found
}

#[test]
fn a_review_names_the_planted_mistake_and_nothing_else() {
    for end in ["dxf", "dwg"] {
        let old = sheet(end);
        let (_, clean) = arc(&["verify", &old]);
        assert_eq!(kinds(&clean), Vec::<&str>::new(), "{clean}");
        assert!(clean.contains("not checked: "), "{clean}");
        let cases = [
            ("bore", BORE, vec!["size", "views disagree"]),
            ("lost", SIZE, vec!["no size"]),
            ("wide", WIDE, vec!["no size"]),
        ];
        for (name, edit, want) in cases {
            let (rule, new) = (
                spot(&format!("{name}_{end}.arql")),
                spot(&format!("{name}.{end}")),
            );
            fs::write(
                &rule,
                format!("arc 0.1.0\n\nchange {name} {{\n  {edit}\n}}\n"),
            )
            .unwrap();
            let (code, text) = arc(&["render", &old, "--change", &rule, "-o", &new]);
            assert_eq!(code, 0, "{text}");
            let (code, text) = arc(&["verify", &new]);
            assert_eq!(code, 1, "{text}");
            assert_eq!(kinds(&text), want, "{text}");
        }
    }
}

#[test]
fn reading_the_views_offers_the_review_and_the_comparison() {
    let (code, text) = arc(&["read", &sheet("dxf"), "views"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("`arc verify ") && text.contains("--against "),
        "{text}"
    );
}

const HELD: &str = "arc 0.1.0

use std/hole

part held {
  cad = { projection = \"first\", views = [\"front\", \"top\", \"right\", \"iso\"], notes = [\"FIRST ANGLE\"] }
  SOLIDS
}
";

const SHELF: &str = "wall = block { length = 160 mm, width = 10 mm, height = 150 mm }
  shelf = block { length = 160 mm, width = 100 mm, height = 10 mm }
  join shelf on wall { back = 0 mm, bottom = 0 mm }
  pin = hole { d = 9 mm, depth = 10 mm }
  join pin in shelf.top { left = 45 mm, back = 65 mm }";

const BLIND: &str = "body = block { length = 60 mm, width = 40 mm, height = 30 mm }
  pin = hole { d = 9 mm, depth = 12 mm }
  join pin in body.top { left = 20 mm, back = 15 mm }";

#[test]
fn only_a_blind_hole_tells_the_projection_and_a_picture_needs_no_sizes() {
    let (file, out) = (spot("held.arcl"), spot("held.dxf"));
    for (solids, tells) in [(SHELF, false), (BLIND, true)] {
        fs::write(&file, HELD.replace("SOLIDS", solids)).unwrap();
        assert_eq!(arc(&["render", &file, "--to", "dxf", "-o", &out]).0, 0);
        let (_, text) = arc(&["verify", &out]);
        assert_eq!(kinds(&text), Vec::<&str>::new(), "{text}");
        assert!(!text.contains("projection"), "{text}");
        let silent = text.contains("first or third angle: no sign");
        assert_eq!(!silent, tells, "{text}");
    }
}

fn levels(text: &str) -> Vec<(f64, &str)> {
    let mut out = Vec::new();
    let dims = text.split("\nDIMENSION\n").skip(1);
    for dim in dims.map(|rest| rest.split("\n  0\n").next().unwrap()) {
        let lines: Vec<&str> = dim.lines().collect();
        let spot = lines.iter().position(|line| line.trim() == "20");
        let level = lines[spot.unwrap() + 1];
        out.push((level.trim().parse::<f64>().unwrap(), level));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.dedup_by(|a, b| (a.0 - b.0).abs() < 0.01);
    out
}

#[test]
fn only_crowded_rows_of_sizes_get_a_spacing_note() {
    let (file, out) = (spot("rows.arcl"), spot("rows.dxf"));
    for pitch in [10, 5] {
        let text = format!(
            "arc 0.1.0\n\npart steps {{\n  a = cylinder {{ d = 30 mm, length = 40 mm }}\n  b = cylinder {{ d = 40 mm, length = 60 mm }}\n  join a, b\n  cad = {{ scale = 1, style = {{ pitch = {pitch} mm }} }}\n}}\n"
        );
        fs::write(&file, text).unwrap();
        let (code, text) = arc(&["render", &file, "-o", &out]);
        assert_eq!(code, 0, "{text}");
        let (_, text) = arc(&["verify", &out]);
        assert!(!text.contains("crowded"), "{pitch}: {text}");
    }
    let text = fs::read_to_string(&out).unwrap().replace("\r\n", "\n");
    let levels = levels(&text);
    let (far, near) = (levels[0], levels[1]);
    assert_eq!(format!("{:.2}", near.0 - far.0), "7.00", "{levels:?}");
    let close = format!("\n{}\n", near.0 - 3.0);
    fs::write(&out, text.replace(&format!("\n{}\n", far.1), &close)).unwrap();
    let (_, text) = arc(&["verify", &out]);
    assert!(
        text.contains("3 mm apart on paper, which is crowded"),
        "{text}"
    );
}

#[test]
fn verify_keeps_mass_facts_when_rules_also_bind_drawn_kinds() {
    let file = spot("heavy_drawn.arcl");
    let combined = spot("heavy_drawn.arql");
    let drawn_only = spot("drawn_only.arql");
    fs::write(
        &file,
        "arc 0.1.0\n\npart bar {\n  material = \"steel\"\n  body = block { length = 100 mm, width = 100 mm, height = 100 mm }\n}\n",
    )
    .unwrap();
    fs::write(
        &drawn_only,
        "arc 0.1.0\n\nrule no_fault {\n  for f in fault\n  check f.count == 0\n}\n",
    )
    .unwrap();
    fs::write(
        &combined,
        "arc 0.1.0\n\nrule is_light {\n  for p in bar\n  check p.mass < 1 kg\n  say \"too heavy\"\n}\n\nrule no_fault_two {\n  for f in fault\n  check f.count == 0\n}\n",
    )
    .unwrap();

    let (code, text) = arc(&["verify", &file, &combined]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("too heavy"), "{text}");

    let (code, text) = arc(&["verify", &file, &drawn_only, &combined]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("too heavy"), "{text}");
}

#[test]
fn a_sheet_that_comes_back_says_what_was_changed_by_hand() {
    let source = PLATE.replace(
        "scale = 1 }",
        "scale = 1, title = { name = \"Plate\", number = \"P-01\" }, tables = [{ title = \"DATA\", rows = [[\"Teeth\", 24], [\"Grade\", \"8\"]] }] }",
    );
    for end in ["dxf", "dwg"] {
        let (file, out) = (
            spot(&format!("back_{end}.arcl")),
            spot(&format!("back.{end}")),
        );
        fs::write(&file, &source).unwrap();
        let (code, text) = arc(&["render", &file, "--to", end, "-o", &out]);
        assert_eq!(code, 0, "{text}");
        let (_, text) = arc(&["verify", &out]);
        assert!(!text.contains("changed by hand"), "{text}");
        let (ask, new) = (
            spot(&format!("back_{end}.arql")),
            spot(&format!("new.{end}")),
        );
        let edits = "arc 0.1.0\n\nchange number {\n  for a in attribute\n  where a.tag == \"NUMBER\"\n  check count == 1\n  set a { text = \"P-02\" }\n}\n\nchange grade {\n  for c in cell\n  where c.text == \"8\"\n  check count == 1\n  set c { text = \"7\" }\n}\n";
        fs::write(&ask, edits).unwrap();
        let (code, text) = arc(&["render", &out, "--change", &ask, "-o", &new]);
        assert_eq!(code, 0, "{text}");
        let (_, text) = arc(&["verify", &new]);
        for said in [
            "2 texts",
            "title block NUMBER: \"P-01\" is now \"P-02\"",
            "table row \"Grade 8\": \"8\" is now \"7\"",
        ] {
            assert!(text.contains(said), "{end} {said}: {text}");
        }
    }
}
