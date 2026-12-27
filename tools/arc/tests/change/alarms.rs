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

const KEYED: &str = "arc 0.1.0

use std/gear
use std/key

part keyed {
  body = gear { module = 4 mm, teeth = 80, width = 60 mm, bore = 80 mm @ H7 }
  slot = hub_keyway { d = 80 mm, length = 60 mm }
  join slot on body.rim
}
";

#[test]
fn a_chamfer_round_a_bore_cut_by_a_keyway_has_its_size_from_the_chamfer_note() {
    let sheet = drawn("keyed", KEYED);
    let text = arc(&["verify", &sheet]);
    assert!(!told(&text, "no size"), "{text}");
    let (ask, bare) = (spot("keyed_bare.arql"), spot("keyed_bare.dxf"));
    let edit = "for t in text\n  where has(t.text, \"x 45\")\n  delete t";
    fs::write(&ask, format!("arc 0.1.0\n\nchange bare {{\n  {edit}\n}}\n")).unwrap();
    let text = arc(&["render", &sheet, "--change", &ask, "-o", &bare]);
    assert!(fs::exists(&bare).unwrap(), "{text}");
    let text = arc(&["verify", &bare]);
    assert!(told(&text, "no size"), "{text}");
}

fn relieved(cut: &str) -> String {
    format!(
        "arc 0.1.0

use std/undercut

part shaft {{
  cad = {{ views = [\"front\"], scale = 1 }}
  left = cylinder {{ d = 40 mm, length = 40 mm, end_fillet = 1 mm }}
  hub = cylinder {{ d = 50 mm, length = 65 mm, end_fillet = 1 mm }}
  collar = cylinder {{ d = 62 mm, length = 12 mm }}
  right = cylinder {{ d = 40 mm, length = 40 mm, start_fillet = 1 mm }}
  join left, hub, collar, right
{cut}}}
"
    )
}

#[test]
fn a_fillet_an_undercut_took_away_is_not_counted_with_the_others() {
    let cut =
        "  relief = undercut { d = 40 mm, form = \"F\" }\n  join relief.runout on hub.start\n";
    let sheet = drawn("relieved", &relieved(cut));
    let own = fs::read_to_string(&sheet).unwrap();
    assert!(own.contains("2x R1") && !own.contains("3x R1"), "R1 count");
    let text = arc(&["verify", &sheet]);
    assert!(!told(&text, "count"), "{text}");
    let own = fs::read_to_string(drawn("filleted", &relieved(""))).unwrap();
    assert!(own.contains("3x R1"), "R1 count without the undercut");
}

const WRAPPED: &str = "arc 0.1.0

use std/bevel
use std/key

part wrapped {
  body = bevel_gear { module = 4 mm, teeth = 24, mate = 60, width = 30 mm, bore = 40 mm @ H7 }
  way = hub_keyway { d = 40 mm, length = body.opening.length }
  join way on body.opening
}
";

#[test]
fn a_part_round_one_std_part_gives_each_of_its_sizes_once() {
    let sheet = drawn("wrapped", WRAPPED);
    let text = arc(&["verify", &sheet]);
    assert!(!told(&text, "given twice"), "{text}");
    let text = arc(&["read", &sheet, "dims"]);
    assert!(text.contains("\u{2300}64"), "{text}");
}

fn posts(high: &str) -> String {
    format!(
        "arc 0.1.0

part posts {{
  cad = {{ views = [\"front\", \"top\"], scale = 1 }}
  body = block {{ length = 160 mm, width = 60 mm, height = 12 mm }}
  one = block {{ length = 20 mm, width = 60 mm, height = 30 mm }}
  two = block {{ length = 20 mm, width = 60 mm, height = {high} mm }}
  mid = block {{ length = 20 mm, width = 60 mm, height = 50 mm }}
  join mid on body.top {{ left = 60 mm, back = 0 mm }}
  join one on body.top {{ left = 20 mm, back = 0 mm }}
  join two on body.top {{ left = 110 mm, back = 0 mm }}
}}
"
    )
}

#[test]
fn two_heights_a_hair_apart_get_one_size() {
    let text = arc(&["verify", &drawn("posts", &posts("30.02"))]);
    assert!(!told(&text, "given twice"), "{text}");
    let own = fs::read_to_string(drawn("posts_apart", &posts("30.2"))).unwrap();
    assert!(own.contains("30.2"), "two heights 0.2 mm apart");
}

const RIG: &str = "arc 0.1.0

part base {
  body = block { length = 200 mm, width = 120 mm, height = 80 mm }
}

part foot {
  body = block { length = 33 mm, width = 90 mm, height = 60 mm }
}

part arm {
  body = block { length = 120 mm, width = 40 mm, height = 30 mm }
}

part rig {
  cad = { views = [\"front\", \"section_top\"], scale = 0.5 }
  base = base { }
  foot = foot { }
  arm = arm { }
  join foot on base.body.left { bottom = 0 mm, back = 15 mm }
  join arm on base.body.top { left = 130 mm, back = 40 mm }
}
";

#[test]
fn a_section_of_a_machine_inside_a_sized_view_needs_no_overall_size() {
    let sheet = drawn("rig", RIG);
    let text = arc(&["verify", &sheet]);
    assert!(text.contains("this is an assembly"), "{text}");
    assert!(!told(&text, "no size"), "{text}");
    let (ask, bare) = (spot("rig_bare.arql"), spot("rig_bare.dxf"));
    let edit = "for s in size\n  where s.value == 283 mm\n  delete s";
    fs::write(&ask, format!("arc 0.1.0\n\nchange bare {{\n  {edit}\n}}\n")).unwrap();
    let text = arc(&["render", &sheet, "--change", &ask, "-o", &bare]);
    assert!(fs::exists(&bare).unwrap(), "{text}");
    let text = arc(&["verify", &bare]);
    assert!(told(&text, "no size"), "{text}");
}

const CUP: &str = "arc 0.1.0

use std/support

part cup {
  cad = { scale = 0.5, general = \"ISO 2768-mK\" }
  cap = seal_cap { d = 55 mm, outside = 120 mm, seal_d = 32 mm, inset = 15 mm, over = 150 mm }
}
";

#[test]
fn a_diameter_no_circle_shows_is_not_given_at_another_circle() {
    let sheet = drawn("cup", CUP);
    let text = arc(&["verify", &sheet]);
    assert!(!told(&text, "size") && !told(&text, "no size"), "{text}");
    let text = arc(&["read", &sheet, "dims"]);
    assert!(text.contains("⌀101.8"), "{text}");
}
