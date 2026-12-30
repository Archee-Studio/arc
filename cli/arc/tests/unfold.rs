use arc_cli::{EXIT_OK, EXIT_USAGE, run_cli};
use arc_sys::fs::{Fs, MemFs};

const UNIT: &str = r#"use std.mcad.shape.{block, cylinder}

pub part Plate() {
    material = "Al6061-T6"
    base = block(length: 100 mm, width: 60 mm, height: 10 mm)
    seat = cut(cylinder(d: 8 mm, length: 10 mm))
    join seat in base.top { centred = true }
}

pub part Pin() {
    material = "C45"
    body = cylinder(d: 8 mm @ h6, length: 30 mm)
}

pub part Cap() {
    material = "C45"
    top = cylinder(d: 20 mm, length: 4 mm)
}

pub part Unit() {
    plate = Plate()
    pin = Pin()
    cap = Cap()
    join pin on plate.base.top { centred = true }
    join cap on pin.body.end { centred = true, lift = 1 mm }
}
"#;

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

const LIDDED: &str = include_str!("data/lidded.arcl");

fn unfolded() -> MemFs {
    of("unit.arcl", UNIT)
}

fn of(name: &str, source: &str) -> MemFs {
    let mut fs = MemFs::new();
    assert!(fs.write_atomic(name, source.as_bytes()).is_ok());
    let said = run_cli(&args(&["show", name, "--unfold", "-o", "pages"]), &mut fs);
    assert_eq!(said.exit_code, EXIT_OK, "{}", said.stderr);
    fs
}

fn book(fs: &MemFs) -> String {
    String::from_utf8_lossy(&fs.read("pages/pages.json").unwrap_or_default()).into_owned()
}

#[test]
fn three_parts_give_three_pages_in_the_order_they_are_placed() {
    let fs = unfolded();
    let book = book(&fs);
    assert!(book.starts_with("{\"file\":\"unit.arcl\",\"order\":\"made\","), "{book}");
    let at = |name: &str| book.find(&format!("\"path\":\"unit.{name}\"")).unwrap_or(usize::MAX);
    assert!(at("plate") < at("pin") && at("pin") < at("cap"), "{book}");
    assert_eq!(book.matches("\"picture\":").count(), 3, "{book}");
}

#[test]
fn a_lid_waits_until_what_it_hides_is_in_and_its_screws_follow_it() {
    let book = book(&of("lidded.arcl", LIDDED));
    let at = |name: &str| book.find(&format!("\"path\":\"lidded.{name}\"")).unwrap_or(usize::MAX);
    assert!(at("base") < at("wheel") && at("wheel") < at("lid"), "{book}");
    assert!(at("lid") < at("screw_l") && at("screw_l") < usize::MAX, "{book}");
}

#[test]
fn the_same_screw_twice_is_one_page_with_its_nut_and_says_where_each_stands() {
    let book = book(&of("lidded.arcl", LIDDED));
    assert_eq!(book.matches("\"picture\":").count(), 4, "{book}");
    assert!(book.contains("\"title\":\"2 x Bolt M10 x 100, each with Nut M10\""), "{book}");
    assert!(book.contains("\"path\":\"screw_l and 3 more\""), "{book}");
    assert!(book.contains("`screw_l` at (20, 0, ") && book.contains("`screw_r` at (180, 0, "), "{book}");
    assert!(book.contains("goes into the top of `body` of Housing lid"), "{book}");
    let inner = LIDDED.replace("join lid on base", "join lid.body on base");
    assert!(self::book(&of("lidded.arcl", &inner)).contains("its `body` sits on the top of `body` of Housing base"));
}

#[test]
fn a_page_tells_its_join_its_material_and_what_is_typed() {
    let fs = unfolded();
    let book = book(&fs);
    assert!(book.contains("the first thing placed"), "{book}");
    assert!(book.contains("sits on unit.plate.base.top"), "{book}");
    assert!(book.contains("sits on unit.pin.body.end"), "{book}");
    assert!(book.contains("1 mm off the face"), "{book}");
    assert!(book.contains("\"by\":\"numbers typed in the design\""), "{book}");
    assert!(book.contains("\"by\":\"touching\""), "{book}");
    assert!(book.contains("\"material\":\"Al6061-T6\"") && book.contains("\"material\":\"C45\""), "{book}");
    assert!(book.contains("\"cuts\":[\"seat\"]"), "a hole is told on the page of its part: {book}");
}

#[test]
fn a_page_says_of_each_rule_whether_it_holds_fails_or_waits() {
    let rules = r#"lift = -2 mm }
    require plate.base.length >= 2 * cap.top.d, "the cap is too wide"
    require pin.body.length <= 20 mm, "the pin is too long"
"#;
    let book = book(&of("unit.arcl", &UNIT.replace("lift = 1 mm }\n", rules)));
    let page = |at: usize| book.split("{\"id\":").nth(at).unwrap_or_default();
    let wide = "plate.base.length >= 2 * cap.top.d (plate.base.length = 100 mm, cap.top.d = 20 mm)";
    assert!(page(1).contains(&format!("not decided yet: {wide}")) && page(1).contains("needs Cap, page 3"), "{book}");
    assert!(page(3).contains(&format!("holds: {wide}")), "{book}");
    assert!(page(2).contains("fails: pin.body.length <= 20 mm (pin.body.length = 30 mm)"), "{book}");
    assert!(page(2).contains("holds: runs into nothing placed so far"), "{book}");
    assert!(page(3).contains("fails: must run into nothing, but runs into Pin"), "{book}");
}

#[test]
fn a_part_rule_reading_a_later_part_holds_on_its_own_page() {
    let source = r#"use std.mcad.shape.{cylinder, tube}

pub part Rod() {
    d = 30 mm
    bore = 20 mm
    seal = 2 mm
    stem = cylinder(d: bore, length: 40 mm)
}

pub part Seal(rod: Rod) {
    body = tube(d: rod.d, bore: rod.bore, length: rod.seal)
}

pub part Unit() {
    rod = Rod()
    seal = Seal(rod: rod)
    join seal.body on rod.stem.start { centred = true }
}
"#;
    let book = book(&of("unit.arcl", source));
    let seal_page = book.split("{\"id\":").find(|page| page.contains("\"path\":\"unit.seal\"")).unwrap_or_default();
    let rod_page = book.split("{\"id\":").find(|page| page.contains("\"path\":\"unit.rod\"")).unwrap_or_default();
    let rule = "d > bore && bore > 0 mm && length > 0 mm (d = 30 mm, bore = 20 mm, length = 2 mm)";
    assert!(seal_page.contains(&format!("holds: {rule}")), "{book}");
    assert!(!seal_page.contains("not decided yet"), "{book}");
    assert!(!rod_page.contains(rule), "{book}");
}

#[test]
fn a_page_tells_the_rules_of_a_header() {
    let source = r#"use std.mcad.shape.{cylinder}

pub part Pin(d: Length) require d > 20 mm, "the pin is thin" {
    body = cylinder(d: d, length: 30 mm)
}

pub part Unit() {
    pin = Pin(d: 40 mm)
}
"#;
    let book = book(&of("unit.arcl", source));
    assert!(book.contains("holds: d > 20 mm (d = 40 mm), or else \\\"the pin is thin\\\""), "{book}");
}

#[test]
fn what_differs_from_an_older_file_is_one_page_each() {
    let old = LIDDED
        .replace("d: 60 mm, length: 20 mm", "d: 50 mm, length: 20 mm")
        .replace("    nut_r = nut(size: .M10)\n", "    knob = Wheel()\n")
        .replace("join nut_r on base.body.bottom { right = 20 mm, front = 60 mm }", "join knob on lid.body.top { centred = true }")
        .replace("join screw_l in lid.body.top { left = 20 mm", "join screw_l in lid.body.top { left = 25 mm");
    let mut fs = MemFs::new();
    assert!(fs.write_atomic("old.arcl", old.as_bytes()).is_ok());
    assert!(fs.write_atomic("now.arcl", LIDDED.as_bytes()).is_ok());
    let show = ["show", "now.arcl", "--unfold", "--since", "old.arcl", "-o", "pages"];
    let said = run_cli(&args(&show), &mut fs);
    assert_eq!(said.exit_code, EXIT_OK, "{}", said.stderr);
    let changed = book(&fs);
    assert!(changed.starts_with("{\"file\":\"now.arcl\",\"order\":\"changed\",\"since\":\"old.arcl\""), "{changed}");
    assert_eq!(changed.matches("\"picture\":").count(), 4, "{changed}");
    assert_eq!(changed.matches("Both versions are built with the standard parts of Arc").count(), 1, "{changed}");
    assert!(changed.contains("Changed: Wheel") && changed.contains("body.d: was 50 mm, now 60 mm"), "{changed}");
    assert!(changed.contains("Added: Nut M10") && changed.contains("Gone: Wheel"), "{changed}");
    assert!(changed.contains("Moved: Bolt M10 x 100") && changed.contains("moved by (-5, 0, 0) mm"), "{changed}");
    assert!(fs.write_atomic("now.arcl", LIDDED.replace("    wheel = Wheel()\n", "").replace("    join wheel in base.body.top { centred = true }\n", "").as_bytes()).is_ok());
    assert_eq!(run_cli(&args(&["show", "now.arcl", "--unfold", "-o", "pages"]), &mut fs).exit_code, EXIT_OK);
    let listed = fs.list("pages").unwrap_or_default();
    assert_eq!(listed.iter().filter(|name| name.ends_with(".png")).count(), 3, "old pictures stay: {listed:?}");
    let same = run_cli(&args(&["show", "now.arcl", "--unfold", "--since", "now.arcl", "-o", "same"]), &mut fs);
    assert!(same.stdout.contains("nothing differs from now.arcl"), "{}", same.stdout);
    let wrong = run_cli(&args(&["show", "now.arcl", "--unfold", "--since", "--no-such-version"]), &mut fs);
    assert!(wrong.exit_code != EXIT_OK && wrong.stderr.contains("--since"), "{}", wrong.stderr);
    let alone = run_cli(&args(&["show", "now.arcl", "--since", "HEAD"]), &mut fs);
    assert!(alone.stderr.contains("arc show FILE.arcl --unfold --since REV"), "{}", alone.stderr);
}

#[test]
fn each_page_has_one_picture_and_the_same_size() {
    let fs = unfolded();
    let mut sizes = Vec::new();
    for name in ["01-plate.png", "02-pin.png", "03-cap.png"] {
        let png = fs.read(&format!("pages/{name}")).unwrap_or_default();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']), "{name}");
        sizes.push(png.get(16..24).map(<[u8]>::to_vec));
    }
    assert!(sizes.iter().all(|size| size.is_some() && *size == sizes.first().cloned().flatten()));
    let again = unfolded();
    assert_eq!(fs.read("pages/02-pin.png").ok(), again.read("pages/02-pin.png").ok());
}

#[test]
fn a_wrong_use_says_what_to_do() {
    let mut fs = MemFs::new();
    assert!(fs.write_atomic("unit.arcl", UNIT.as_bytes()).is_ok());
    let none = run_cli(&args(&["show", "--unfold"]), &mut fs);
    assert_eq!(none.exit_code, EXIT_USAGE);
    assert!(none.stderr.contains("arc show FILE.arcl --unfold"), "{}", none.stderr);
    let mixed = run_cli(&args(&["show", "unit.arcl", "--unfold", "--sig"]), &mut fs);
    assert!(mixed.stderr.contains("no other show flag"), "{}", mixed.stderr);
    let stray = run_cli(&args(&["show", "unit.arcl", "-o", "x"]), &mut fs);
    assert!(stray.stderr.contains("--unfold"), "{}", stray.stderr);
}
