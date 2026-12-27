use std::fmt::Write;

use arc::{Drawn, Form, Record};

pub(crate) fn drawn(name: &str, text: &str, form: Form) -> Drawn {
    let folder = crate::place::own(module_path!()).join(format!("assembly_{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    let file = format!("{name}.arcl");
    std::fs::write(folder.join(&file), format!("arc 0.1.0\n\n{text}")).unwrap();
    let record = Record::read(&folder).unwrap();
    record.draw(&file, None, form).unwrap()
}

type Rows = Vec<(String, String)>;

pub(crate) fn entities(made: &Drawn, kind: &str) -> Vec<Rows> {
    let text = std::str::from_utf8(&made.bytes).unwrap();
    let body = text.split("ENTITIES").nth(1).unwrap();
    let lines: Vec<&str> = body.lines().map(str::trim).skip(1).collect();
    let pairs: Rows = lines
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[a, b]| ((*a).to_owned(), (*b).to_owned()))
        .collect();
    pairs
        .chunk_by(|_, next| next.0 != "0")
        .filter(|rows| rows[0].1 == kind)
        .map(<[(String, String)]>::to_vec)
        .collect()
}

fn numbered(made: &Drawn) -> Vec<Rows> {
    let named = |rows: &Rows| {
        rows.iter()
            .any(|(code, tag)| code == "2" && tag.starts_with("NUMBER"))
    };
    let mut found = entities(made, "ATTRIB");
    found.retain(named);
    found
}

fn numbers(rows: &Rows, code: &str) -> Vec<f64> {
    rows.iter()
        .filter(|(known, _)| known == code)
        .map(|(_, value)| value.parse().unwrap())
        .collect()
}

fn words(made: &Drawn) -> Vec<String> {
    let text = std::str::from_utf8(&made.bytes).unwrap();
    text.split("</text>")
        .filter_map(|part| part.rsplit_once('>'))
        .map(|(_, text)| text.to_owned())
        .collect()
}

fn outlines(made: &Drawn) -> usize {
    entities(made, "LINE")
        .iter()
        .filter(|rows| rows.iter().any(|(_, value)| value == "OUTLINE"))
        .count()
}

fn face(rows: &Rows) -> f64 {
    let start = rows.iter().position(|(code, _)| code == "93").unwrap();
    let count: usize = rows[start].1.parse().unwrap();
    let rows = rows[start..].to_vec();
    let (x, y) = (numbers(&rows, "10"), numbers(&rows, "20"));
    let mut bulge = numbers(&rows, "42");
    bulge.resize(count, 0.0);
    let area: f64 = (0..count)
        .map(|i| {
            let j = (i + 1) % count;
            let chord = (x[j] - x[i]).hypot(y[j] - y[i]);
            let sweep = 4.0 * bulge[i].atan();
            let round = if bulge[i].abs() > 1e-9 {
                let r = chord / (2.0 * (sweep / 2.0).sin());
                0.5 * r * r * (sweep - sweep.sin())
            } else {
                0.0
            };
            0.5 * x[i].mul_add(y[j], -(x[j] * y[i])) + round
        })
        .sum();
    area.abs()
}

#[test]
fn a_prism_with_a_rounded_end_is_hatched_over_its_whole_face() {
    let part = |end: &str| {
        format!(
            "part square {{\n  cad = {{ views = [\"section\"], dims = false, scale = 1 }}\n  body = extrude {{ length = 20 mm, {end} outline = [[-30 mm, -30 mm], [30 mm, -30 mm], [30 mm, 30 mm], [-30 mm, 30 mm]] }}\n}}\n"
        )
    };
    let corner = 25.0 - std::f64::consts::PI * 25.0 / 4.0;
    for (name, end, wanted) in [
        ("plain", "", 1200.0),
        (
            "round",
            "end_round = 5 mm,",
            2.0_f64.mul_add(-corner, 1200.0),
        ),
        (
            "both",
            "start_round = 5 mm, end_round = 5 mm,",
            4.0_f64.mul_add(-corner, 1200.0),
        ),
        ("chamfer", "end_chamfer = 5 mm,", 1175.0),
    ] {
        let made = drawn(name, &part(end).replace("square", name), Form::Dxf);
        let found = entities(&made, "HATCH");
        assert_eq!(found.len(), 1, "{name}");
        let area = face(&found[0]);
        assert!((area - wanted).abs() < 0.05, "{name}: {area} for {wanted}");
    }
}

const PLATE: &str = "part plate {\n  body = block { length = 10 mm, width = 80 mm, height = 60 mm }\n}\n\npart pin {\n  cad = { whole = true }\n  body = cylinder { d = 6 mm, length = 30 mm }\n}\n\n";

#[test]
fn a_body_in_front_of_the_cut_is_left_out() {
    let held = |name: &str, around: &str| {
        let text = format!(
            "{PLATE}part {name} {{\n  cad = {{ views = [\"section\"], dims = false, scale = 1 }}\n  plate = plate {{}}\n  pin = pin {{}}\n  join pin on plate.body.end {{ across = 25 mm, around = {around} }}\n}}\n"
        );
        let made = drawn(name, &text, Form::Dxf);
        (outlines(&made), entities(&made, "LEADER").len())
    };
    assert_eq!(held("ahead", "90 deg"), (4, 1));
    assert_eq!(held("behind", "270 deg"), (7, 2));
    assert_eq!(held("middle", "0 deg"), (7, 2));
}

#[test]
fn an_assembly_shows_the_centre_distance_and_no_place_of_a_screw() {
    let text = |hint: &str| {
        format!(
            "{PLATE}part axle {{\n  body = cylinder {{ d = 20 mm, length = 60 mm }}\n}}\n\npart pair {{\n  cad = {{ views = [\"front\", \"top\", \"left\"] {hint} }}\n  slow = axle {{}}\n  fast = axle {{}}\n  join fast on slow {{ across = 47.123456 mm }}\n  cap = pin {{}}\n  join cap on fast.body.end\n  pin = pin {{}}\n  join pin on slow.body.end {{ across = 6.72433 mm }}\n}}\n"
        )
    };
    let made = words(&drawn("pair", &text(""), Form::Svg));
    assert!(made.iter().any(|word| word == "47.123"), "{made:?}");
    assert!(
        !made.iter().any(|word| word.starts_with("6.72")),
        "{made:?}"
    );
    let asked = words(&drawn("pair", &text(", dims = [\"across\"]"), Form::Svg));
    assert!(asked.iter().any(|word| word == "6.724"), "{asked:?}");
}

fn crossed(a: [(f64, f64); 2], b: [(f64, f64); 2]) -> bool {
    let turn = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
        (q.0 - p.0).mul_add(r.1 - p.1, -((q.1 - p.1) * (r.0 - p.0)))
    };
    turn(a[0], a[1], b[0]) * turn(a[0], a[1], b[1]) < 0.0
        && turn(b[0], b[1], a[0]) * turn(b[0], b[1], a[1]) < 0.0
}

#[test]
fn every_part_has_one_number_in_order_and_no_two_leaders_cross() {
    let count = 20_i32;
    let mut text = PLATE.to_owned();
    text.push_str("part many {\n  cad = { views = [\"left\", \"front\"], dims = false }\n  plate = plate {}\n");
    for index in 0..count {
        let (row, column) = (index / 5, index % 5);
        let name = format!("pin_{index}");
        writeln!(
            text,
            "  {name} = stud {{ label = \"Stud {index}\" }}\n  join {name} on plate.body.start {{ at = {} mm, across = {} mm }}",
            12 * row - 18,
            14 * column - 28
        )
        .unwrap();
    }
    text.push_str("}\n\npart stud {\n  in label: text\n  name = label\n  body = cylinder { d = 6 mm, length = 8 mm }\n}\n");
    let made = drawn("many", &text, Form::Dxf);
    let leaders: Vec<[(f64, f64); 2]> = entities(&made, "LEADER")
        .iter()
        .map(|rows| {
            let (x, y) = (numbers(rows, "10"), numbers(rows, "20"));
            [(x[0], y[0]), (x[1], y[1])]
        })
        .collect();
    assert_eq!(leaders.len(), 21);
    for (index, a) in leaders.iter().enumerate() {
        for b in &leaders[index + 1..] {
            assert!(!crossed(*a, *b), "{a:?} {b:?}");
        }
    }
    let scale = 5.0 / numbers(&numbered(&made)[0], "40")[0];
    let shelves: Vec<(f64, f64)> = entities(&made, "INSERT")
        .iter()
        .filter(|rows| rows.iter().any(|(_, value)| value.starts_with("ARC_PART")))
        .map(|rows| {
            (
                numbers(rows, "10")[0] * scale,
                numbers(rows, "20")[0] * scale,
            )
        })
        .collect();
    assert_eq!(shelves.len(), 21);
    for (index, a) in shelves.iter().enumerate() {
        for b in &shelves[index + 1..] {
            assert!((a.0 - b.0).hypot(a.1 - b.1) > 9.99, "{a:?} {b:?}");
        }
    }
    let mut shown: Vec<usize> = numbered(&made)
        .iter()
        .filter_map(|rows| rows.iter().find(|(code, _)| code == "1"))
        .map(|(_, text)| text.parse().unwrap())
        .collect();
    shown.sort_unstable();
    assert_eq!(shown, (1..=21).collect::<Vec<usize>>());
}

const HUB: &str = "part shaft {
  name = \"Shaft\"
  in long = 80 mm
  body = cylinder { d = 40 mm k6, length = long }
}
part wheel {
  body = tube { d = 90 mm, bore = 40 mm H7, length = 40 mm }
}
part hub {
  a = shaft {}
  b = shaft { long = 50 mm }
  join a, b
  w = wheel {}
  join w on a.body { at = 10 mm }
}
";

#[test]
fn parts_that_meet_show_their_fit_in_a_cut_and_unlike_parts_get_their_own_row() {
    let made = drawn("hub", HUB, Form::Svg);
    let words = words(&made);
    let count = |wanted: &str| words.iter().filter(|word| *word == wanted).count();
    assert_eq!(count("\u{2300}40 H7/k6"), 1, "{words:?}");
    assert_eq!(count("Shaft"), 2, "{words:?}");
    assert!(!entities(&drawn("hub", HUB, Form::Dxf), "HATCH").is_empty());
}

const STEPS: &str = "part steps {
  a = cylinder { d = 30 mm, length = 40 mm }
  b = cylinder { d = 40 mm, length = 60 mm }
  c = cylinder { d = 30 mm, length = 30 mm }
  join a, b, c
  cad = { scale = 1 }
}
";

#[test]
fn size_lines_stand_ten_millimetres_apart_from_the_outline_on() {
    let made = drawn("steps", STEPS, Form::Dxf);
    let flat = |rows: &&Rows| {
        numbers(rows, "50")
            .first()
            .is_none_or(|turn| turn.abs() < 1e-6)
    };
    let level = |rows: &Rows| numbers(rows, "20").first().copied();
    let mut levels: Vec<f64> = entities(&made, "DIMENSION")
        .iter()
        .filter(flat)
        .filter_map(level)
        .collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    let shape = entities(&made, "LINE");
    let edges = shape
        .iter()
        .filter(|rows| rows.iter().any(|(_, value)| value == "OUTLINE"))
        .filter_map(level);
    let foot = edges.fold(f64::INFINITY, f64::min);
    let [far, near, ..] = levels.as_slice() else {
        panic!("{levels:?}");
    };
    assert!((foot - near - 10.0).abs() < 0.01, "{foot} {levels:?}");
    assert!((near - far - 10.0).abs() < 0.01, "{foot} {levels:?}");
}

const WEB: &str = "part web {
  base = block { length = 120 mm, width = 60 mm, height = 15 mm }
  wall = block { length = 20 mm, width = 60 mm, height = 60 mm }
  join wall on base.top { left = 0 mm, centred = true }
  rib = extrude { length = 8 mm, view = \"front\", outline = [[0 mm, 0 mm], [55 mm, 0 mm], [0 mm, 50 mm]] }
  join rib on base.top { left = 20 mm, centred = true }
  cad = { views = [\"section\", \"top\"], HATCH }
}
";

#[test]
fn an_assembly_draws_the_centre_lines_of_the_parts_it_shows() {
    let middles = |name: &str, text: &str| {
        let made = drawn(
            name,
            &text.replace("\"section\", ", "").replace(", HATCH", ""),
            Form::Dxf,
        );
        let mut lines = entities(&made, "LINE");
        lines.retain(|rows| {
            rows.iter()
                .any(|(code, value)| code == "8" && value == "CENTER")
        });
        lines.len()
    };
    let pair = format!(
        "{WEB}part pair {{\n  web = web {{}}\n  post = block {{ length = 5 mm, width = 5 mm, height = 5 mm }}\n  join post on web.base.top {{ right = 5 mm, front = 5 mm }}\n  cad = {{ views = [\"section\", \"top\"] }}\n}}\n"
    );
    assert_ne!(middles("lone_web", WEB), 0);
    assert_eq!(middles("web_pair", &pair), 1);
}

#[test]
fn a_rib_cut_along_its_plane_keeps_its_face_bare() {
    let corners = |text: &str, name: &str| {
        let hatches = entities(&drawn(name, text, Form::Dxf), "HATCH");
        hatches.iter().map(face).sum::<f64>()
    };
    let usual = corners(&WEB.replace(", HATCH", ""), "bare");
    let asked = WEB
        .replace(", HATCH", "")
        .replace("50 mm]] }", "50 mm]], cad = { hatch = true } }");
    assert!((usual - corners(&asked, "filled")).abs() > 0.5);
}
