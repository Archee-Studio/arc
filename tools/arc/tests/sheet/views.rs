use std::path::PathBuf;
use std::process::Command;

use arc::{Drawn, Form, Record};

fn folder(name: &str, text: &str) -> PathBuf {
    let folder = crate::place::own(module_path!()).join(format!("views_{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("{name}.arcl"));
    std::fs::write(file, format!("arc 0.1.0\n\n{text}")).unwrap();
    folder
}

fn drawn(name: &str, text: &str, form: Form) -> Drawn {
    let record = Record::read(&folder(name, text)).unwrap();
    record.draw(&format!("{name}.arcl"), None, form).unwrap()
}

fn words(name: &str, text: &str) -> Vec<String> {
    let svg = String::from_utf8(drawn(name, text, Form::Svg).bytes).unwrap();
    svg.split("</text>")
        .filter_map(|part| part.rsplit_once('>'))
        .map(|(_, text)| text.to_owned())
        .collect()
}

fn levels(name: &str, text: &str) -> Vec<(f64, f64)> {
    let dxf = String::from_utf8(drawn(name, text, Form::Dxf).bytes).unwrap();
    let body = dxf.split("ENTITIES").nth(1).unwrap();
    let rows: Vec<&str> = body.lines().map(str::trim).collect();
    let pairs = rows[1..].as_chunks::<2>().0;
    let mut out = Vec::new();
    for one in pairs.chunk_by(|_, next| next[0] != "0") {
        let get = |code: &str| one.iter().find(|pair| pair[0] == code).map(|pair| pair[1]);
        let number = |code: &str| get(code).unwrap().parse::<f64>().unwrap();
        if one[0][1] == "LINE" && get("8") == Some("OUTLINE") {
            let long = number("11") - number("10");
            if (number("21") - number("20")).abs() < 1e-6 {
                out.push((long.abs(), number("20")));
            }
        }
    }
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    out
}

fn has(words: &[String], wanted: &str) -> bool {
    words.iter().any(|word| word == wanted)
}

const PIPE: &str = "part pipe {\n  body = tube { d = 40 mm, bore = 20 mm, length = 60 mm }\n  cad = { views = [\"half\"] }\n}\n";

#[test]
fn a_half_section_opens_one_side_of_the_axis() {
    let found = levels("pipe", PIPE);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found.iter().all(|(long, _)| (long - 60.0).abs() < 1e-3));
    let low = found[0].1;
    for ((_, y), wanted) in found.iter().zip([0.0, 10.0, 40.0]) {
        assert!((y - low - wanted).abs() < 1e-3, "{found:?}");
    }
}

#[test]
fn a_stepped_section_passes_through_both_holes() {
    let text = "use std/hole\n\npart step {\n  base = block { length = 120 mm, width = 70 mm, height = 30 mm }\n  one = hole { d = 12 mm, depth = 30 mm }\n  join one in base.top { at = 30 mm, across = 15 mm }\n  two = hole { d = 10 mm, depth = 30 mm }\n  join two in base.top { at = 85 mm, across = -15 mm }\n  cad = { views = [\"section\", \"top\"], section_path = [[0 mm, 15 mm], [58 mm, 15 mm], [58 mm, -15 mm], [120 mm, -15 mm]] }\n}\n";
    let found = words("step", text);
    assert!(has(&found, "A-A"));
    assert_eq!(found.iter().filter(|word| *word == "A").count(), 2);
    let svg = String::from_utf8(drawn("step", text, Form::Svg).bytes).unwrap();
    let plain = text.replace(
        ", section_path = [[0 mm, 15 mm], [58 mm, 15 mm], [58 mm, -15 mm], [120 mm, -15 mm]]",
        "",
    );
    let other = String::from_utf8(drawn("step", &plain, Form::Svg).bytes).unwrap();
    assert_ne!(svg, other);
    let wrong = text.replace("[58 mm, -15 mm],", "[60 mm, -15 mm],");
    let notes = drawn("step", &wrong, Form::Svg).notes;
    assert!(notes[0].0.contains("every second step runs along"));
}

#[test]
fn a_spot_is_laid_open_and_the_rest_stays_whole() {
    let text = "part pin {\n  body = cylinder { d = 40 mm, length = 80 mm }\n  bore = cylinder { d = 10 mm, length = 20 mm, cut = true }\n  join bore in body.start\n  cad = { views = [\"front\"], hidden = false, open = { of = \"bore\" } }\n}\n";
    let inside = |found: &[(f64, f64)]| {
        found
            .iter()
            .filter(|(long, _)| (long - 20.0).abs() < 1e-3)
            .count()
    };
    assert_eq!(inside(&levels("pin", text)), 2);
    let shut = text.replace(", open = { of = \"bore\" }", "");
    assert_eq!(inside(&levels("pin", &shut)), 0);
}

#[test]
fn a_long_part_is_broken_short_and_keeps_its_sizes() {
    let text = "part rod {\n  body = cylinder { d = 40 mm, length = 1000 mm }\n  cad = { views = [\"front\"], short = [100 mm, 900 mm] }\n}\n";
    let made = drawn("rod", text, Form::Svg);
    assert_eq!(made.notes, []);
    assert!((made.sheet.scale - 1.0).abs() < 1e-9);
    assert!(has(&words("rod", text), "1000"));
    let found = levels("rod", text);
    let whole: f64 = found.iter().map(|(long, _)| long).sum();
    assert!((whole - 400.0).abs() < 1e-2, "{found:?}");
}

#[test]
fn holes_placed_by_x_and_y_get_those_distances_and_one_note() {
    let hole = |name: &str, turn: f64| {
        format!(
            "  {name} = hole {{ d = 4 mm, depth = 20 mm }}\n  join {name} in base.end {{ across = 15.264 mm, around = {turn} deg }}\n"
        )
    };
    let holes = [("a", 58.39), ("b", 121.61), ("c", 238.39), ("d", 301.61)]
        .map(|(name, turn)| hole(name, turn))
        .concat();
    let text = format!(
        "use std/hole\n\npart chest {{\n  base = block {{ length = 20 mm, width = 40 mm, height = 40 mm }}\n{holes}  cad = {{ views = [\"right\", \"front\"] }}\n}}\n"
    );
    let found = words("chest", &text);
    for wanted in ["4x \u{2300}4", "16", "26"] {
        assert!(has(&found, wanted), "{wanted} in {found:?}");
    }
    assert!(!has(&found, "15.264"));
}

#[test]
fn a_slant_gets_its_angle_and_a_bend_keeps_its_lines_short() {
    let slit = "part slit {\n  ring = tube { d = 32 mm, bore = 25 mm, length = 12 mm }\n  cut = extrude { length = 12 mm, cut = true, outline = [[12 mm, -1 mm], [17 mm, -1 mm + 5 mm * tan(30 deg)], [17 mm, 1 mm + 5 mm * tan(30 deg)], [12 mm, 1 mm]] }\n  join cut in ring.end { at = 0 mm, across = 0 mm }\n  cad = { views = [\"front\", \"right\"] }\n}\n";
    let found = words("slit", slit);
    assert!(has(&found, "30\u{b0}") && has(&found, "2"), "{found:?}");
    assert!(!has(&found, "2.887") && !has(&found, "4.887"));
    let bent = "part wire {\n  body = sweep { path = [[0 mm, 0 mm, 0 mm], [6.5 mm, 0 mm, 0 mm], [39.3 mm, -2.64 mm, 0 mm], [44 mm, -2.64 mm, 0 mm]], d = 3 mm, bend = 100 mm }\n  cad = { views = [\"front\", \"top\"] }\n}\n";
    let found = words("wire", bent);
    for wanted in ["R100", "32.8", "2.64"] {
        assert!(has(&found, wanted), "{wanted} in {found:?}");
    }
    assert!(drawn("wire", bent, Form::Svg).sheet.scale > 1.5);
}

#[test]
fn a_hole_of_the_tap_drill_is_called_with_it() {
    let text = "part tap {\n  body = cylinder { d = 60 mm, length = 30 mm }\n  bore = cylinder { d = 8.5 mm, length = 20 mm, cut = true, cad = { thread = { size = \"M10\", length = 15 mm } } }\n  join bore in body.start\n  cad = { views = [\"section\", \"left\"], roughness = \"Ra 3.2\", general = \"ISO 2768-mK\" }\n}\n";
    let found = words("tap", text);
    for wanted in [
        "M10-15/\u{2300}8.5x20",
        "Ra 3.2",
        "General tolerances ISO 2768-mK",
    ] {
        assert!(has(&found, wanted), "{wanted} in {found:?}");
    }
}

#[test]
fn parts_draws_the_assembly_and_each_different_made_part() {
    let text = "use std/key\n\npart stand {\n  base = foot { d = 80 mm }\n  one = post {}\n  two = post {}\n  join one on base { at = 10 mm }\n  join two on one { at = 50 mm }\n  wedge = key { d = 30 mm, length = 20 mm }\n  join wedge on two { at = 60 mm }\n}\n\npart foot {\n  in d: length\n  body = cylinder { d = d, length = 10 mm }\n}\n\npart post {\n  body = cylinder { d = 30 mm, length = 50 mm }\n}\n";
    let folder = folder("stand", text);
    let out = folder.join("out");
    let run = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg("render")
        .arg(folder.join("stand.arcl"))
        .args(["--parts", "--to", "svg", "--out"])
        .arg(&out)
        .output()
        .unwrap();
    let said = String::from_utf8(run.stdout).unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(said.contains("2 different made parts"), "{said}");
    assert!(said.contains("bought parts, not drawn: key"), "{said}");
    for name in ["stand.svg", "stand.base.svg", "stand.one.svg"] {
        assert!(out.join(name).exists(), "{name}: {said}");
    }
    assert!(!out.join("stand.two.svg").exists());
}

const BOX: &str = "part pot {\n  body = block { length = 120 mm, width = 80 mm, height = 60 mm }\n  hole = cylinder { d = 12 mm, length = 60 mm, cut = true }\n  join hole in body.top { at = 60 mm, across = 0 mm }\n  cad = { views = [\"front\", \"left\"], hidden = false, open = [{ of = \"hole\", view = \"left\", outline = [[-20 mm, -40 mm], [14 mm, -40 mm], [2 mm, 0 mm], [25 mm, 40 mm], [-20 mm, 40 mm]] }] }\n}\n";

fn hatches(sheet: &arc_cad::Sheet) -> usize {
    let items = sheet.items.iter();
    items
        .filter(|item| matches!(item, arc_cad::Item::Hatch(_)))
        .count()
}

#[test]
fn a_free_line_opens_one_chosen_view() {
    let made = drawn("pot", BOX, Form::Svg);
    assert_eq!(made.notes, []);
    assert_eq!(hatches(&made.sheet), 1);
    let gone = drawn(
        "pot_gone",
        &BOX.replace("view = \"left\"", "view = \"top\""),
        Form::Svg,
    );
    assert_eq!(hatches(&gone.sheet), 0);
    assert!(gone.notes[0].0.contains("the view `top` is not drawn"));
}

#[test]
fn one_wrong_name_leaves_the_others() {
    let text = BOX.replace(
        "open = [",
        "centres = [\"hole\", \"zzz\"], open = [{ of = \"hull\" }, ",
    );
    let made = drawn("pot_wrong", &text, Form::Svg);
    assert_eq!(hatches(&made.sheet), 1);
    let notes: Vec<&str> = made.notes.iter().map(|note| note.0.as_str()).collect();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0].contains("`hull`") && notes[1].contains("`zzz`"));
}

#[test]
fn a_part_seen_only_in_a_local_section_has_a_balloon() {
    let text = "part core {\n  body = cylinder { d = 12 mm, length = 30 mm }\n}\n\npart case {\n  body = block { length = 120 mm, width = 80 mm, height = 60 mm }\n  room = cylinder { d = 12 mm, length = 30 mm, cut = true }\n  join room in body.top { at = 60 mm, across = 0 mm, lift = -15 mm }\n}\n\npart pair {\n  case = case {}\n  core = core {}\n  join core in case.room\n  cad = { views = [\"front\"], open = { of = \"core\" } }\n}\n";
    let found = words("pair", text);
    assert!(has(&found, "2"), "{found:?}");
    let notes = drawn("pair", text, Form::Svg).notes;
    assert!(
        !notes.iter().any(|note| note.0.contains("no balloon")),
        "{notes:?}"
    );
}

const RAMP: &str = "part ramp {\n  base = extrude { length = 60 mm, view = \"front\", outline = [[0 mm, 0 mm], [100 mm, 0 mm], [100 mm, 12 mm], [30 mm, 60 mm], [0 mm, 60 mm]] }\n  hole = cylinder { d = 10 mm, length = 14 mm, cut = true }\n  join hole in base.side3 { left = 15 mm, front = 20 mm }\n  cad = { views = [\"front\", \"top\"], AUX }\n}\n";

#[test]
fn a_view_square_to_a_slope_shows_its_true_size() {
    let plain = RAMP.replace("AUX", "aux = \"base.side3\"");
    let found = words("ramp", &plain);
    assert_eq!(
        found.iter().filter(|word| *word == "A").count(),
        2,
        "{found:?}"
    );
    assert!(
        ["\u{2300}10", "15", "20"]
            .iter()
            .all(|size| has(&found, size)),
        "{found:?}"
    );
    let turned = RAMP.replace(
        "AUX",
        "scale = 1, aux = { of = \"base.side3\", moved = true }",
    );
    let long = 70_f64.hypot(48.0);
    let level = levels("ramp_moved", &turned);
    assert_eq!(
        level
            .iter()
            .filter(|(own, _)| (own - long).abs() < 1e-3)
            .count(),
        2,
        "{level:?}"
    );
    assert!(has(&words("ramp_moved", &turned), "34.4\u{b0}"));
}

#[test]
fn a_round_foot_carries_its_radius_once() {
    let text = "part post {\n  base = block { length = 90 mm, width = 50 mm, height = 15 mm }\n  boss = cylinder { d = 24 mm, length = 20 mm }\n  join boss on base.top { centred = true }\n  foot = fillet { r = 4 mm, edges = [\"boss.side base.top\"] }\n  cad = { views = [\"front\", \"top\"] }\n}\n";
    let found = words("post", text);
    let said = found.iter().filter(|word| word.contains("R4")).count();
    assert_eq!(said, 1, "{found:?}");
}

fn thin_strokes(sheet: &arc_cad::Sheet) -> Vec<&arc_cad::Path2> {
    sheet
        .items
        .iter()
        .filter_map(|item| match item {
            arc_cad::Item::Stroke(stroke) if stroke.ink == arc_cad::Ink::Thin => Some(&stroke.path),
            _ => None,
        })
        .collect()
}

#[test]
fn open_half_section_keeps_axis_straight_and_waves_interior_break() {
    let full = "part sleeve {\n  body = tube { d = 40 mm, bore = 20 mm, length = 60 mm }\n  cad = { views = [\"front\"], hidden = false, open = [{ of = \"body\", view = \"front\", outline = [[-35 mm, 0 mm], [35 mm, 0 mm], [35 mm, 25 mm], [-35 mm, 25 mm]] }] }\n}\n";
    let made = drawn("sleeve_half", full, Form::Svg);
    assert_eq!(made.notes, []);
    assert_eq!(hatches(&made.sheet), 1);
    assert_eq!(thin_strokes(&made.sheet).len(), 0);
    let partial = "part sleeve {\n  body = tube { d = 40 mm, bore = 20 mm, length = 60 mm }\n  cad = { views = [\"front\"], hidden = false, open = [{ of = \"body\", view = \"front\", outline = [[-35 mm, 0 mm], [5 mm, 0 mm], [5 mm, 25 mm], [-35 mm, 25 mm]] }] }\n}\n";
    let part = drawn("sleeve_part", partial, Form::Svg);
    assert_eq!(part.notes, []);
    assert_eq!(hatches(&part.sheet), 1);
    let thin = thin_strokes(&part.sheet);
    assert!(!thin.is_empty());
    let wavy = thin.iter().any(|path| match path {
        arc_cad::Path2::Poly(pts) if pts.len() > 2 => {
            let first = pts[0];
            let last = pts[pts.len() - 1];
            let left = first.way(last).left();
            pts.iter()
                .map(|p| {
                    arc_cad::P2::new(p.x - first.x, p.y - first.y)
                        .dot(left)
                        .abs()
                })
                .fold(0.0, f64::max)
                > 0.1
        }
        _ => false,
    });
    assert!(wavy, "{thin:?}");
    let end = "part sleeve {\n  body = tube { d = 40 mm, bore = 20 mm, length = 60 mm }\n  cad = { views = [\"left\"], hidden = false, open = [{ of = \"body\", view = \"left\", outline = [[0 mm, -25 mm], [25 mm, -25 mm], [25 mm, 25 mm], [0 mm, 25 mm]] }] }\n}\n";
    let side = drawn("sleeve_end", end, Form::Svg);
    assert_eq!(side.notes, []);
    assert_eq!(hatches(&side.sheet), 1);
    assert_eq!(thin_strokes(&side.sheet).len(), 0);
}

fn hidden_lines(name: &str, text: &str) -> usize {
    let dxf = String::from_utf8(drawn(name, text, Form::Dxf).bytes).unwrap();
    let body = dxf.split("ENTITIES").nth(1).unwrap();
    let rows: Vec<&str> = body.lines().map(str::trim).collect();
    let pairs = rows[1..].as_chunks::<2>().0;
    pairs
        .chunk_by(|_, next| next[0] != "0")
        .filter(|one| {
            one.iter()
                .find(|pair| pair[0] == "8")
                .is_some_and(|pair| pair[1] == "HIDDEN")
        })
        .count()
}

#[test]
fn a_child_solid_with_cad_hidden_shows_dashed_lines_when_root_hidden_is_false() {
    let plain = "part box {\n  cad = { views = [\"front\"], hidden = false }\n  cover = block { length = 100 mm, width = 20 mm, height = 60 mm }\n  boss = cylinder { d = 20 mm, length = 10 mm }\n  join boss on cover.back { centred = true }\n}\n";
    let opted = plain.replace(
        "boss = cylinder { d = 20 mm, length = 10 mm }",
        "boss = cylinder { d = 20 mm, length = 10 mm, cad = { hidden = true } }",
    );
    assert_eq!(hidden_lines("child_solid_off", plain), 0);
    assert!(hidden_lines("child_solid_on", &opted) > 0);
}

#[test]
fn a_cut_or_parent_with_cad_hidden_shows_dashed_bore_lines_when_root_hidden_is_false() {
    let single_two = "part plate {\n  cad = { views = [\"top\"], hidden = false }\n  body = block { length = 80 mm, width = 30 mm, height = 40 mm }\n  kept = cylinder { d = 12 mm, length = 30 mm, cut = true, cad = { hidden = true } }\n  skip = cylinder { d = 12 mm, length = 30 mm, cut = true }\n  join kept in body.front { left = 20 mm, bottom = 20 mm }\n  join skip in body.front { left = 60 mm, bottom = 20 mm }\n}\n";
    let single_all = single_two.replace(", cad = { hidden = true }", "");
    let opted_count = hidden_lines("cut_opted_on", single_two);
    let default_count = hidden_lines("cut_default_all", &single_all);
    assert!(
        opted_count > 0 && opted_count * 2 == default_count,
        "{opted_count} {default_count}"
    );

    let asm_plain = "part lug {\n  body = block { length = 30 mm, width = 20 mm, height = 30 mm }\n  eye = cylinder { d = 12 mm, length = 20 mm, cut = true }\n  join eye in body.front { centred = true }\n}\n\npart rig {\n  cad = { views = [\"front\"], hidden = false }\n  cover = block { length = 100 mm, width = 10 mm, height = 60 mm }\n  lug = lug {}\n  join lug on cover.back { centred = true }\n}\n";
    let asm_parent_opt =
        asm_plain.replace("part lug {\n", "part lug {\n  cad = { hidden = true }\n");
    let asm_cut_opt = asm_plain.replace(
        "eye = cylinder { d = 12 mm, length = 20 mm, cut = true }",
        "eye = cylinder { d = 12 mm, length = 20 mm, cut = true, cad = { hidden = true } }",
    );
    assert_eq!(hidden_lines("asm_lug_off", asm_plain), 0);
    let parent_count = hidden_lines("asm_lug_parent_on", &asm_parent_opt);
    let cut_count = hidden_lines("asm_lug_cut_on", &asm_cut_opt);
    assert!(
        parent_count > cut_count && cut_count > 0,
        "{parent_count} {cut_count}"
    );
}

#[test]
fn open_polygon_on_revolved_axis_keeps_surrounding_housing_lines() {
    let text = "part asm {\n  base = block { length = 120 mm, width = 80 mm, height = 100 mm }\n  cap = cylinder { d = 30 mm, length = 30 mm }\n  join cap on base.top { centred = true }\n  cad = { views = [\"left\"], hidden = false, open = [{ of = \"cap\", view = \"left\", at = 0 mm, outline = [[0 mm, -20 mm], [20 mm, -20 mm], [20 mm, 25 mm], [0 mm, 25 mm]] }] }\n}\n";
    let made = drawn("axis_open_lines", text, Form::Svg);
    assert_eq!(made.notes, []);
    let lines = made
        .sheet
        .items
        .iter()
        .filter(|item| {
            matches!(
                item,
                arc_cad::Item::Stroke(s)
                    if s.ink == arc_cad::Ink::Outline && matches!(s.path, arc_cad::Path2::Line(..))
            )
        })
        .count();
    assert!(lines >= 4, "expected housing lines to survive, got {lines}");
}

#[test]
fn assembly_hidden_false_leaks_zero_hidden_strokes_and_tightens_dense_pens() {
    let text = "use std/bolt\nuse std/screw\nuse std/bearing\n\npart block_base {\n  body = block { length = 120 mm, width = 80 mm, height = 80 mm }\n  bore = cylinder { d = 62 mm, length = 30 mm, cut = true }\n  join bore in body.front { centred = true }\n  tap = tapped_hole { size = \"M8\", thread = 18 mm, depth = 22 mm }\n  join tap in body.top { left = 20 mm, centred = true }\n}\n\npart lid {\n  body = block { length = 120 mm, width = 80 mm, height = 10 mm }\n  hole = cylinder { d = 9 mm, length = 10 mm, cut = true }\n  join hole in body.top { left = 20 mm, centred = true }\n}\n\npart rig {\n  base = block_base {}\n  top = lid {}\n  join top on base.body.top { centred = true }\n  fastener = bolt { size = \"M8\", length = 25 mm }\n  join fastener in top.body.top { left = 20 mm, centred = true, lift = fastener.table.head }\n  brg = bearing { size = \"6206\" }\n  join brg in base.bore\n  cad = { views = [\"front\", \"left\", \"half\"], scale = 0.5, hidden = false, auto = false }\n}\n";
    assert_eq!(hidden_lines("asm_hidden_false_zero", text), 0);
    let made = drawn("asm_hidden_false_pens", text, Form::Svg);
    assert!((made.sheet.look.pen(arc_cad::Ink::Outline).width - 0.35).abs() < 1e-6);
    assert!((made.sheet.look.pen(arc_cad::Ink::Thin).width - 0.18).abs() < 1e-6);
    assert!((made.sheet.look.pen(arc_cad::Ink::Frame).width - 0.50).abs() < 1e-6);
}
