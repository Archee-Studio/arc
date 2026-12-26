use std::fs;
use std::process::Command;

fn arc(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
}

fn spot(name: &str) -> String {
    let folder = crate::place::own(module_path!()).join("alarms");
    fs::create_dir_all(&folder).unwrap();
    folder.join(name).to_str().unwrap().to_owned()
}

fn drawn(name: &str, text: &str) -> String {
    let (file, out) = (spot(&format!("{name}.arcl")), spot(&format!("{name}.dxf")));
    fs::write(&file, text).unwrap();
    let told = arc(&["render", &file, "--to", "dxf", "-o", &out]);
    assert!(fs::exists(&out).unwrap(), "{told}");
    out
}

fn told(text: &str, kind: &str) -> bool {
    let heads = text.lines().filter_map(|line| line.split_once(". "));
    heads
        .filter_map(|(_, rest)| rest.split([',', '(']).next())
        .any(|own| own.trim() == kind)
}

const HUB: &str = "arc 0.1.0

part hub {
  cad = { views = [\"front\", \"section\"], scale = 1 }
  body = cylinder { d = 200 mm, length = 40 mm }
  dish = revolve { cut = true, outline = [[0 mm, 30 mm, 4 mm], [20 mm, 32.5 mm], [20 mm, 77.5 mm], [0 mm, 80 mm, 4 mm]] }
  join dish on body
}
";

#[test]
fn a_diameter_at_the_sharp_corner_of_a_rounded_edge_is_right() {
    let sheet = drawn("hub", HUB);
    let text = arc(&["verify", &sheet]);
    assert!(!told(&text, "size") && !told(&text, "loose size"), "{text}");
    let (ask, wrong) = (spot("hub_wrong.arql"), spot("hub_wrong.dxf"));
    let edit = "for s in size\n  where s.shown == \"\u{2300}160\"\n  check count == 1\n  set s { text = \"\u{2300}164\" }";
    fs::write(
        &ask,
        format!("arc 0.1.0\n\nchange wrong {{\n  {edit}\n}}\n"),
    )
    .unwrap();
    let text = arc(&["render", &sheet, "--change", &ask, "-o", &wrong]);
    assert!(fs::exists(&wrong).unwrap(), "{text}");
    let text = arc(&["verify", &wrong]);
    assert!(told(&text, "size"), "{text}");
}

const BOTH: &str = "arc 0.1.0

use std/hole

part both {
  cad = { views = [\"front\", \"top\", \"left\"], scale = 1 }
  body = block { length = 160 mm, width = 80 mm, height = 60 mm }
  near = tapped_hole { size = \"M8\", thread = 14 mm, depth = 20 mm }
  away = tapped_hole { size = \"M8\", thread = 14 mm, depth = 20 mm }
  join near in body.front { left = [30 mm, 130 mm], bottom = 30 mm }
  join away in body.back { left = [50 mm, 110 mm], bottom = 30 mm }
}
";

#[test]
fn holes_of_both_faces_count_together_and_a_wrong_count_is_told() {
    let sheet = drawn("both", BOTH);
    let text = arc(&["verify", &sheet]);
    assert!(!told(&text, "count"), "{text}");
    let own = fs::read_to_string(&sheet).unwrap();
    assert!(own.contains("4x M8"), "no 4x M8 on the sheet");
    for wrong in ["3x M8", "6x M8"] {
        let out = spot("both_wrong.dxf");
        fs::write(&out, own.replace("4x M8", wrong)).unwrap();
        let text = arc(&["verify", &out]);
        assert!(told(&text, "count"), "{wrong}: {text}");
    }
}

const PIN: &str = "arc 0.1.0

part pin {
  cad = { views = [\"front\", \"top\"], scale = 1 }
  body = block { length = 80 mm, width = 40 mm, height = 30 mm }
  taper = cone { d = 16 mm, d_end = 13 mm, length = 30 mm, cut = true }
  join taper in body.top { left = 30 mm, back = 15 mm }
}
";

#[test]
fn a_taper_hole_is_seen_in_the_other_view() {
    let text = arc(&["verify", &drawn("pin", PIN)]);
    assert!(!told(&text, "views disagree"), "{text}");
}

const PAIR: &str = "arc 0.1.0

use std/hole

part plate {
  body = block { length = 160 mm, width = 80 mm, height = 20 mm }
  bolt_hole = hole { d = 11 mm, depth = 20 mm }
  join bolt_hole in body.top { left = [30 mm, 120 mm], back = 25 mm }
}

part pad {
  body = block { length = 60 mm, width = 40 mm, height = 30 mm }
  bore = hole { d = 9 mm, depth = 30 mm }
  join bore in body.top { left = 22 mm, back = 15 mm }
}

part pair {
  cad = { views = [\"front\", \"top\"], scale = 1, language = \"vi\", standard = \"TCVN\" }
  plate = plate { }
  pad = pad { }
  join pad on plate.body.top { left = 50 mm, back = 20 mm }
}
";

#[test]
fn an_assembly_is_known_by_its_numbered_parts_and_needs_no_hole_sizes() {
    let sheet = drawn("pair", PAIR);
    let text = arc(&["verify", &sheet]);
    assert!(text.contains("this is an assembly"), "{text}");
    assert!(
        !told(&text, "no size") && !told(&text, "no place"),
        "{text}"
    );
    let text = arc(&["verify", &drawn("plate", PLATE)]);
    assert!(!text.contains("this is an assembly"), "{text}");
    assert!(told(&text, "no size"), "{text}");
}

const PLATE: &str = "arc 0.1.0

use std/hole

part plate {
  cad = { views = [\"front\", \"top\"], scale = 1, language = \"vi\", standard = \"TCVN\", notes = [\"R1\"], dims = [\"length\"] }
  body = block { length = 160 mm, width = 80 mm, height = 20 mm }
  bolt_hole = hole { d = 11 mm, depth = 20 mm }
  join bolt_hole in body.top { left = [30 mm, 120 mm], back = 25 mm }
}
";

fn stack(count: usize) -> String {
    let part = |at: usize| {
        let long = 20 + at;
        format!(
            "part p{at} {{\n  body = block {{ length = {long} mm, width = 20 mm, height = 10 mm }}\n}}\n\n"
        )
    };
    let made = |at: usize| format!("  q{at} = p{at} {{ }}\n");
    let join = |at: usize| {
        let under = at - 1;
        format!("  join q{at} on q{under}.body.top {{ left = 0 mm, back = 0 mm }}\n")
    };
    let parts: Vec<String> = (0..count).map(part).collect();
    let own: Vec<String> = (0..count).map(made).chain((1..count).map(join)).collect();
    format!(
        "arc 0.1.0\n\n{}part stack {{\n  cad = {{ views = [\"front\"], standard = \"TCVN\", language = \"vi\" }}\n{}}}\n",
        parts.concat(),
        own.concat()
    )
}

#[test]
fn a_parts_list_in_two_tables_is_one_list_when_a_part_has_no_balloon() {
    let own = fs::read_to_string(drawn("stack", &stack(34))).unwrap();
    let own = own.replace("\r\n", "\n");
    let (head, tail) = own.split_once("\n  0\nACAD_TABLE\n").unwrap();
    assert!(tail.contains("\n  0\nACAD_TABLE\n"), "one table");
    let head = head.replace("\n  1\n34\n", "\n  1\n33\n");
    let out = spot("stack_short.dxf");
    fs::write(&out, format!("{head}\n  0\nACAD_TABLE\n{tail}")).unwrap();
    let text = arc(&["verify", &out]);
    assert!(!told(&text, "no row"), "{text}");
    assert!(told(&text, "no balloon"), "{text}");
}

const TWICE: &str = "arc 0.1.0

use std/hole

part twice {
  cad = { views = [\"front\", \"top\"], scale = 1 }
  body = block { length = 160 mm, width = 80 mm, height = 40 mm }
  near = tapped_hole { size = \"M8\", thread = 14 mm, depth = 20 mm }
  join near in body.top { left = [30 mm, 60 mm, 100 mm, 130 mm], back = 30 mm }
}
";

#[test]
fn a_thread_said_in_two_callouts_does_not_count_its_drill_apart() {
    let sheet = drawn("twice", TWICE);
    let own = fs::read_to_string(&sheet).unwrap();
    assert!(own.contains("4x M8"), "no 4x M8 on the sheet");
    let text = arc(&["verify", &sheet]);
    assert!(!told(&text, "count"), "{text}");
    let out = spot("twice_wrong.dxf");
    fs::write(&out, own.replace("4x M8", "5x M8")).unwrap();
    let text = arc(&["verify", &out]);
    assert!(told(&text, "count"), "{text}");
}
