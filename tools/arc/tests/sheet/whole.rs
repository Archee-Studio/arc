use std::fmt::Write as _;
use std::fs;
use std::process::Command;

use arc::{Form, Record};
use arc_cad::{Item, Lack};

const DESIGN: &str = "arc 0.1.0

part shaft {
  in speed = 1 rpm
  in torque = 1 Nm
  material = \"steel\"
  body = block { length = 100 mm, width = 60 mm, height = 60 mm }
  room = block { length = 40 mm, width = 40 mm, height = 40 mm, cut = true }
  join room in body.top { centred = true, lift = -10 mm }
}

part plug {
  material = \"steel\"
  body = block { length = 10 mm, width = 10 mm, height = 10 mm }
}

part drive {
  in power = 4 kW
  in speed = 1440 rpm
  in ratio = 3
  name = \"Drive\"
  cad = { views = [\"front\", \"top\"] }
  torque = power / speed * 1 rad
  fast = shaft { speed = speed, torque = torque }
  slow = shaft { speed = speed / ratio, torque = torque * ratio }
  join slow on fast.body.top { at = 50 mm }
  inner = plug {}
  join inner in fast.room.bottom { centred = true }
}
";

fn spot(name: &str) -> String {
    let path = crate::place::own(module_path!()).join(name);
    path.to_str().unwrap().to_owned()
}

fn arc(args: &[&str]) -> String {
    let run = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    String::from_utf8([run.stdout, run.stderr].concat()).unwrap()
}

fn drawn(name: &str, text: &str) -> (String, String) {
    let file = spot(&format!("{name}.arcl"));
    let out = spot(&format!("{name}.dxf"));
    fs::write(&file, text).unwrap();
    let said = arc(&["render", &file, "-o", &out]);
    (said, fs::read_to_string(&out).unwrap())
}

#[test]
fn the_shaft_table_follows_the_design() {
    let (_, sheet) = drawn("whole_three", DESIGN);
    assert!(sheet.contains("480 rpm"), "the slow shaft runs at a third");
    assert!(sheet.contains("79.58 Nm"));
    let (_, sheet) = drawn(
        "whole_four",
        &DESIGN.replace("in ratio = 3", "in ratio = 4"),
    );
    assert!(sheet.contains("360 rpm"), "the table follows a new ratio");
    assert!(!sheet.contains("480 rpm"));
}

#[test]
fn requirements_come_by_default_and_drop_one_by_one() {
    let (_, sheet) = drawn("whole_notes", DESIGN);
    assert!(sheet.contains("Run in without load"));
    assert!(sheet.contains("bearing play"));
    let less = DESIGN.replace(
        "cad = { views = [\"front\", \"top\"] }",
        "cad = { views = [\"front\", \"top\"], requirements = { run = false }, shafts = false }",
    );
    let (_, sheet) = drawn("whole_less", &less);
    assert!(!sheet.contains("Run in without load"));
    assert!(sheet.contains("bearing play"));
    assert!(!sheet.contains("480 rpm"));
}

#[test]
fn the_requirements_give_the_casting_radii_of_each_cast_part() {
    let (_, sheet) = drawn("whole_plain", DESIGN);
    assert!(!sheet.contains("Unmarked casting radii"));
    let cast = DESIGN.replace(
        "part plug {\n  material = \"steel\"",
        "part plug {\n  name = \"Plug\"\n  material = \"GG20\"\n  cad = { kind = \"cast\", cast = \"R4, draft 1.5\u{b0}\" }",
    );
    assert_ne!(cast, DESIGN);
    let (_, sheet) = drawn("whole_cast", &cast);
    assert!(
        sheet.contains("Unmarked casting radii (Plug): R4, draft 1.5"),
        "{sheet}"
    );
}

#[test]
fn a_part_no_view_shows_still_gets_its_number() {
    let (said, _) = drawn("whole_hidden", DESIGN);
    assert!(!said.contains("no chosen view shows"), "{said}");
}

#[test]
fn verify_names_what_the_sheet_still_lacks_in_one_block() {
    let file = spot("whole_verify.arcl");
    fs::write(&file, DESIGN).unwrap();
    let said = arc(&["verify", &file]);
    assert!(said.contains("sheets: "), "{said}");
    assert!(said.contains("no oil level marked"), "{said}");
    let dry = DESIGN.replace("cad = { views", "cad = { oil = false, views");
    fs::write(&file, dry).unwrap();
    let said = arc(&["verify", &file]);
    assert!(!said.contains("oil level"), "{said}");
}

const GEARS: &str = "arc 0.1.0

use std/gear
use std/key
use std/gearbox
use std/fasten

part wheel {
  in bore: length
  material = \"C45\"
  body = gear { module = 4 mm, teeth = 30, width = 40 mm, bore = fit(bore, \"H7\") }
  slot = hub_keyway { d = bore, length = 40 mm }
  join slot on body.rim
}

part train {
  material = \"steel\"
  cad = { standard = \"TCVN\", language = \"vi\", general = \"ISO 2768-mK\", roughness = \"Ra 6.3\", title = { project = \"P-17\" }, SHEETS }
  sum = gear_strength { torque = 100 Nm, module = 4 mm, teeth = 30, mate_teeth = 60, width = 40 mm, hardness = 250 }
  axle = cylinder { d = 30 mm k6, length = 90 mm }
  pinion = wheel { bore = 30 mm }
  join pinion on axle { at = 10 mm }
  ring = oil_ring { bore = 30 mm, hub_d = 40 mm, outside = 60 mm, length = 12 mm }
  join ring on axle { at = 52 mm }
  stop = circlip { d = 30 mm }
  join stop on axle { at = 70 mm, overlap = true }
}
";

fn part(name: &str, sheets: &str) -> (String, String) {
    let file = spot(&format!("{name}.arcl"));
    let out = spot(&format!("{name}.dxf"));
    let text = GEARS.replace(", SHEETS", sheets);
    fs::write(
        &file,
        text.replace("use std/fasten", "use std/drive\nuse std/ring"),
    )
    .unwrap();
    let said = arc(&["render", &file, "--part", "train.pinion", "-o", &out]);
    (said, fs::read_to_string(&out).unwrap_or_default())
}

#[test]
fn a_gear_drawn_alone_is_complete_from_what_the_design_holds() {
    let (said, sheet) = part("whole_gear", "");
    for wanted in [
        "Thông số răng",
        "P-17",
        "H7",
        "+0,021",
        "JS9",
        "ISO 2768-mK",
        "250 HB",
        "Ra 0,8",
    ] {
        assert!(sheet.contains(wanted), "{wanted}: {said}");
    }
    let file = spot("whole_gear.arcl");
    let said = arc(&["verify", &file, "--part", "train.pinion"]);
    assert!(said.contains("no accuracy grade"), "{said}");
}

#[test]
fn a_hint_for_one_sheet_wins_and_is_written_once() {
    let sheets = ", sheets = [{ of = \"pinion\", heat = \"300 HB\", accuracy = \"7-C\" }]";
    let (said, sheet) = part("whole_row", sheets);
    assert!(sheet.contains("300 HB"), "{said}");
    assert!(!sheet.contains("250 HB"), "{said}");
    let sheet = sheet.replace("\r\n", "\n");
    let drawn = sheet.split("\nOBJECTS").next().unwrap();
    let shown = drawn.split("\n  0\n").filter(|own| own.contains("7-C"));
    let shown: Vec<&str> = shown.filter_map(|own| own.lines().next()).collect();
    assert_eq!(shown, ["TEXT", "ACAD_TABLE"], "{said}");
}

#[test]
fn every_made_part_is_drawn_and_the_same_as_alone() {
    let (_, alone) = part("whole_all", "");
    let file = spot("whole_all.arcl");
    let out = spot("whole_all_out");
    let said = arc(&["render", &file, "--parts", "-o", &out]);
    let sheet = fs::read_to_string(format!("{out}/whole_all.pinion.dxf")).unwrap();
    assert_eq!(sheet, alone);
    assert!(said.contains("whole_all.ring.dxf"), "{said}");
    assert!(said.contains("not drawn: circlip"), "{said}");
    assert!(said.contains("no accuracy grade"), "{said}");
}

#[test]
fn a_part_sheet_is_numbered_after_the_assembly() {
    let file = spot("whole_number.arcl");
    let out = spot("whole_number.dxf");
    let text = GEARS
        .replace(
            "project = \"P-17\"",
            "project = \"P-17\", number = \"HG-17-07-00\"",
        )
        .replace(", SHEETS", "");
    fs::write(
        &file,
        text.replace("use std/fasten", "use std/drive\nuse std/ring"),
    )
    .unwrap();
    let said = arc(&["render", &file, "--part", "train.pinion", "-o", &out]);
    let sheet = fs::read_to_string(&out).unwrap_or_default();
    assert!(sheet.contains("HG-17-07-0"), "{said}");
    assert!(!sheet.contains("HG-17-07-00"), "{said}");
    let said = arc(&["verify", &file, "--part", "train.pinion"]);
    assert!(!said.contains("no drawing number"), "{said}");
}

#[test]
fn rows_of_your_own_keep_the_units_of_the_standard() {
    let hints = "cad = { standard = \"TCVN\", shafts = [{ speed = speed, torque = torque }, { speed = speed / 2, torque = torque * 2 }], views";
    let (said, sheet) = drawn("whole_units", &DESIGN.replace("cad = { views", hints));
    assert!(sheet.contains("N·mm") || sheet.contains("N*mm"), "{said}");
}

#[test]
fn two_slots_across_a_bore_are_sized_over_both() {
    let text = "arc 0.1.0\n\nuse std/key\n\npart hub {\n  material = \"C45\"\n  body = tube { d = 155 mm, bore = 95 mm H7, length = 60 mm }\n  slot = hub_keyway { d = 95 mm, length = 60 mm }\n  join slot on body { count = 2 }\n}\n";
    let (said, sheet) = drawn("whole_twins", text);
    assert!(sheet.contains("105.8"), "{said}");
    assert!(sheet.contains("+0.4"), "{said}");
}

const SPINDLE: &str = "arc 0.1.0

part post {
  name = \"Post 8 x 4\"
  material = \"C45\"
  seat = cylinder { d = 50 mm k6, length = 95 mm }
  near = cylinder { d = 64 mm, length = 88 mm }
  core = cylinder { d = 116 mm, length = 136 mm }
  neck = cylinder { d = 64 mm, length = 79 mm }
  far = cylinder { d = 50 mm k6, length = 32 mm }
  nut = cylinder { d = 48 mm, length = 20 mm, cad = { thread = { size = \"M48\", pitch = 1.5 mm } } }
  end = cylinder { d = 28 mm k6, length = 80 mm }
  join end, nut, seat, near, core, neck, far
}

part pair {
  material = \"steel\"
  cad = { standard = \"TCVN\", general = \"ISO 2768-mK\", roughness = \"Ra 6.3\", sheets = [{ of = \"one\", cast = \"R2.5, draft 1.5\u{b0}\", kind = \"cast\", notes = [\"Class 8.8, 20.12.2026\"], scale = 0.4 }] }
  base = block { length = 20 mm, width = 900 mm, height = 900 mm }
  one = post {}
  two = post {}
  join one on base { across = -200 mm }
  join two on base { across = 200 mm }
}
";

fn post(name: &str, text: &str) -> (String, String) {
    let file = spot(&format!("{name}.arcl"));
    let out = spot(&format!("{name}.dxf"));
    fs::write(&file, text).unwrap();
    let said = arc(&["render", &file, "--part", "pair.one", "-o", &out]);
    (said, fs::read_to_string(&out).unwrap_or_default())
}

#[test]
fn numbers_take_the_comma_and_designations_keep_their_point() {
    let (said, sheet) = post("whole_comma", SPINDLE);
    for wanted in [
        "Ra 6,3",
        "Ra 0,8",
        "1:2,5",
        "R2,5",
        "1,5%%d",
        "M48x1.5",
        "Class 8.8",
        "20.12.2026",
    ] {
        assert!(sheet.contains(wanted), "{wanted}: {said}");
    }
}

#[test]
fn the_title_block_counts_and_weighs_the_part() {
    let (said, sheet) = post("whole_count", SPINDLE);
    let held = |sheet: &str, text: &str| sheet.lines().any(|line| line.trim() == text);
    assert!(held(&sheet, "2") && held(&sheet, "18,1 kg"), "{said}");
    let bare = SPINDLE.replace("  material = \"C45\"\n", "");
    let (said, sheet) = post("whole_bare", &bare);
    assert!(!sheet.contains(" kg"), "{said}");
}

fn seats(sheet: &str) -> Vec<(f64, f64)> {
    let read = |entity: &str, code: &str| {
        let lines: Vec<&str> = entity.lines().map(str::trim).collect();
        let found = lines.chunks(2).find(|pair| pair[0] == code);
        found.map(|pair| pair[1].parse::<f64>().unwrap())
    };
    let parts = sheet.split("\nDIMENSION\r\n").skip(1);
    let parts = parts.map(|part| part.split("\r\n  0\r\n").next().unwrap());
    let fitted = parts.filter(|part| part.contains("k6"));
    let found = fitted.map(|part| (read(part, "42").unwrap(), read(part, "10").unwrap()));
    let mut found: Vec<(f64, f64)> = found.collect();
    found.sort_by(|a, b| a.1.total_cmp(&b.1));
    found
}

#[test]
fn every_fitted_seat_carries_its_own_diameter() {
    for scale in [0.2, 0.4, 0.5] {
        let text = SPINDLE.replace("scale = 0.4", &format!("scale = {scale}"));
        let (said, sheet) = post("whole_seats", &text);
        let found = seats(&sheet);
        let sizes: Vec<f64> = found.iter().map(|(size, _)| size.round()).collect();
        assert_eq!(sizes, [28.0, 50.0, 50.0], "{scale}: {found:?} {said}");
        let apart = found[2].1 - found[1].1;
        assert!(apart >= 303.0, "{scale}: {found:?}");
    }
}

#[test]
fn one_stretch_in_two_solids_is_sized_once() {
    let two = "seat = cylinder { d = 50 mm k6, length = 60 mm }\n  rest = cylinder { d = 50 mm k6, length = 35 mm }";
    let text = SPINDLE
        .replace("seat = cylinder { d = 50 mm k6, length = 95 mm }", two)
        .replace("nut, seat,", "nut, seat, rest,");
    let (said, sheet) = post("whole_stretch", &text);
    assert_eq!(seats(&sheet).len(), 3, "{said}");
}

#[test]
fn a_size_in_a_name_is_not_broken() {
    let long = SPINDLE.replace("Post 8 x 4", "Worm post 8 x 4");
    let (said, sheet) = post("whole_name", &long);
    assert!(sheet.contains("8 x 4"), "{said}");
}

const SEATED: &str = "arc 0.1.0\n\npart ring {\n  in d = 40 mm\n  body = cylinder { d = d + 30 mm, length = 20 mm }\n  bore = cylinder { d = d, length = 20 mm, cut = true }\n  join bore in body.end\n}\npart bar {\n  in d = 40 mm\n  seat = cylinder { d = fit(d, \"k6\"), length = 60 mm }\n}\n";

struct Dice(u64);

impl Dice {
    fn roll(&mut self, low: u32, high: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + u32::try_from(self.0 % u64::from(high - low + 1)).unwrap()
    }
}

fn stand(dice: &mut Dice) -> (String, Vec<String>) {
    let [length, width, height] = [[900, 300, 40], [300, 100, 500], [600, 200, 200]]
        [usize::try_from(dice.roll(0, 2)).unwrap()];
    let views = ["\"front\", \"left\"", "\"front\"", "\"section\", \"top\""];
    let views = views[usize::try_from(dice.roll(0, 2)).unwrap()];
    let paper = ["", ", sheet = \"A4\", scale = 0.25"][usize::try_from(dice.roll(0, 1)).unwrap()];
    let mut text = format!(
        "{SEATED}part base {{\n  body = block {{ length = {length} mm, width = {width} mm, height = {height} mm }}\n}}\npart stand {{\n  cad = {{ views = [{views}]{paper} }}\n  base = base {{}}\n"
    );
    let mut owed = Vec::new();
    for index in 0..dice.roll(2, 3) {
        let d = 30 + 10 * index + dice.roll(0, 9);
        let at = (index + 1) * length / 4;
        write!(text, "  b{index} = bar {{ d = {d} mm }}\n  join b{index}.seat.start on base.body.top {{ at = {at} mm, across = 0 mm }}\n  r{index} = ring {{ d = {d} mm }}\n  join r{index}.body on b{index}.seat {{ at = 20 mm }}\n").unwrap();
        owed.push(format!("\u{2300}{d} k6"));
    }
    text.push_str("}\n");
    (text, owed)
}

#[test]
fn every_owed_seat_is_on_the_sheet_or_in_its_report() {
    let mut dice = Dice(0x0bed_5eed);
    let (mut drawn, mut told) = (0, 0);
    for round in 0..16 {
        let (text, owed) = stand(&mut dice);
        let record = Record::new([("stand.arcl".to_owned(), text.clone())].into());
        let made = record.draw("stand.arcl", None, Form::Svg).unwrap();
        let labels = made.sheet.items.iter().filter_map(|item| match item {
            Item::Dim(dim) => Some(dim.label.as_str()),
            Item::Radius(radius) => Some(radius.label.as_str()),
            _ => None,
        });
        let labels: Vec<&str> = labels.collect();
        let fits = made.sheet.owed.iter().filter(|gap| gap.lack == Lack::Fit);
        let fits: Vec<&str> = fits.map(|gap| gap.what.as_str()).collect();
        for label in &owed {
            let stands = labels.iter().any(|known| known.contains(label.as_str()));
            let named = fits
                .iter()
                .filter(|what| what.starts_with(&format!("{label} ")))
                .count();
            assert!(
                usize::from(stands) + named == 1,
                "{round} {label}: drawn {stands}, reported {named}\n{fits:?}\n{text}"
            );
            drawn += u32::from(stands);
            told += u32::from(named == 1);
        }
        for what in &fits {
            assert!(
                owed.iter()
                    .any(|label| what.starts_with(&format!("{label} "))),
                "{what}"
            );
        }
    }
    assert!(drawn > 4 && told > 4, "{drawn} drawn, {told} reported");
}

#[test]
fn verify_reports_the_owed_of_every_sheet() {
    let mut dice = Dice(0x0bed_5eed);
    let file = spot("whole_owed.arcl");
    for _ in 0..6 {
        let (text, _) = stand(&mut dice);
        fs::write(&file, &text).unwrap();
        let record = Record::new([("stand.arcl".to_owned(), text)].into());
        let made = record.draw("stand.arcl", None, Form::Svg).unwrap();
        let json = arc(&["verify", &file, "--json"]);
        let json = json.lines().find(|line| line.starts_with('{')).unwrap();
        let report: serde_json::Value = serde_json::from_str(json).unwrap();
        let sheets = report["sheets"].as_array().cloned().unwrap_or_default();
        let first = sheets.first().map(|sheet| sheet["owed"].clone());
        let listed: Vec<String> = first
            .and_then(|owed| owed.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .map(|gap| gap["what"].as_str().unwrap().to_owned())
            .collect();
        for gap in &made.sheet.owed {
            assert!(listed.contains(&gap.what), "{} not in {listed:?}", gap.what);
        }
        let said = arc(&["verify", &file]);
        let filed = said.contains("all of them are in");
        for gap in &made.sheet.owed {
            assert!(filed || said.contains(&gap.what), "{}\n{said}", gap.what);
        }
        assert!(said.contains("sheets: "), "{said}");
    }
}
