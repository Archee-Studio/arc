use arc::{Drawn, Form, Record};
use arc_cad::{Ink, Item, P2, Path2};

fn drawn(name: &str, text: &str) -> Drawn {
    let test = std::thread::current();
    let test = test.name().unwrap().replace("::", "_");
    let folder = crate::place::own(module_path!()).join(format!("marks_{test}_{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    let file = format!("{name}.arcl");
    std::fs::write(folder.join(&file), format!("arc 0.1.0\n\n{text}")).unwrap();
    let record = Record::read(&folder).unwrap();
    record.draw(&file, None, Form::Svg).unwrap()
}

fn words(drawn: &Drawn) -> Vec<String> {
    std::str::from_utf8(&drawn.bytes)
        .unwrap()
        .split("</text>")
        .filter_map(|part| part.rsplit_once('>'))
        .map(|(_, text)| text.to_owned())
        .collect()
}

fn count(words: &[String], wanted: &str) -> usize {
    words.iter().filter(|word| *word == wanted).count()
}

#[test]
fn a_cut_shows_no_size_wider_than_itself() {
    let text = |at: &str| {
        format!(
            "part post {{\n  cad = {{ views = [\"section\"], sections = [{at}] }}\n  thin = cylinder {{ d = 20 mm, length = 60 mm }}\n  wide = plate {{}}\n  join wide on thin.end\n}}\n\npart plate {{\n  body = cylinder {{ d = 100 mm, length = 10 mm }}\n}}\n"
        )
    };
    let thin = drawn("post", &text("10 mm"));
    assert_eq!(count(&words(&thin), "100"), 1);
    assert!(thin.notes[0].0.contains("1 sizes fit no chosen view"));
    let wide = drawn("post", &text("65 mm"));
    assert_eq!(count(&words(&wide), "100"), 2);
    assert_eq!(wide.notes, []);
}

fn fills(drawn: &Drawn) -> usize {
    let hatch = |item: &&Item| matches!(item, Item::Hatch(_));
    drawn.sheet.items.iter().filter(hatch).count()
}

const PRESS: &str = "use std/key\n\npart press {\n  cad = { views = [\"section\"], sections = [10 mm, 40 mm] }\n  wheel = disc {}\n  pin = rod {}\n  join pin in wheel.body.side { at = 10 mm, lift = 30 mm }\n  axle = spindle {}\n  join axle on wheel { at = 0 mm }\n  wedge = key { d = 30 mm, length = 25 mm }\n  join wedge in axle.body.side { at = 30 mm, around = 90 deg, lift = wedge.proud }\n}\n\npart disc {\n  body = cylinder { d = 100 mm, length = 20 mm }\n  open = cylinder { d = 30 mm, length = 20 mm, cut = true }\n  join open on body\n  bore = cylinder { d = 10 mm, length = 30 mm, cut = true }\n  join bore in body.side { at = 10 mm }\n}\n\npart rod {\n  cad = { whole = true }\n  body = cylinder { d = 10 mm, length = 60 mm }\n}\n\npart spindle {\n  cad = { whole = true }\n  body = cylinder { d = 30 mm, length = 80 mm }\n  slot = keyway { d = 30 mm, length = 25 mm }\n  join slot in body.side { at = 30 mm, around = 90 deg }\n}\n";

#[test]
fn a_whole_piece_is_hatched_only_where_it_is_cut_across() {
    let cuts = |places: &str| {
        let text = PRESS.replace("sections = [10 mm, 40 mm]", places);
        fills(&drawn("press", &text))
    };
    assert_eq!(cuts("sections = []"), 1);
    assert_eq!(cuts("sections = [10 mm]"), 3);
    assert_eq!(cuts("sections = [40 mm]"), 3);
}

#[test]
fn a_piece_in_a_slot_that_faces_the_viewer_is_drawn_and_numbered() {
    let made = drawn("seat", &PRESS.replace("part press", "part seat"));
    assert!(
        made.notes
            .iter()
            .all(|note| !note.0.contains("have no number"))
    );
    let found = words(&made);
    for number in ["1", "2", "3", "4"] {
        assert!(count(&found, number) >= 2, "{number} in {found:?}");
    }
}

#[test]
fn a_whole_piece_is_laid_open_around_a_spot_in_a_section() {
    let text = |of: &str| {
        PRESS
            .replace("around = 90 deg, ", "")
            .replace(", around = 90 deg", "")
            .replace(
                "sections = [10 mm, 40 mm]",
                &format!("open = {{ of = \"{of}\" }}"),
            )
    };
    let shut = fills(&drawn(
        "press",
        &PRESS.replace(", sections = [10 mm, 40 mm]", ""),
    ));
    let key = drawn("press", &text("wedge"));
    assert_eq!(fills(&key), shut + 1);
    assert_eq!(fills(&drawn("press", &text("axle.slot"))), shut + 1);
    let wrong = drawn("press", &text("wheel.bore"));
    assert_eq!(fills(&wrong), shut);
    assert!(wrong.notes[0].0.contains("nothing is laid open"));
}

#[test]
fn a_half_section_can_cut_the_other_side() {
    let text = |side: &str| {
        format!(
            "part pipe {{\n  body = tube {{ d = 40 mm, bore = 20 mm, length = 60 mm }}\n  cad = {{ views = [\"half\"]{side} }}\n}}\n"
        )
    };
    let plain = drawn("pipe", &text("")).bytes;
    let lower = drawn("pipe", &text(", half = \"lower\"")).bytes;
    let upper = drawn("pipe", &text(", half = \"upper\""));
    assert_eq!(plain, lower);
    assert_ne!(plain, upper.bytes);
    assert_eq!(upper.notes, []);
    let wrong = drawn("pipe", &text(", half = \"left\""));
    assert!(wrong.notes[0].0.contains("\"upper\" or \"lower\""));
}

#[test]
fn a_worked_size_prints_two_decimals_and_a_written_one_prints_as_written() {
    let text = "part rod {\n  let z = 17\n  body = cylinder { d = 2.8125 mm * z, length = 60.125 mm }\n  neck = cylinder { d = 20 mm, length = 1 mm / 8 + 5 mm }\n  join body, neck\n}\n";
    let found = words(&drawn("rod", text));
    for (wanted, times) in [
        ("\u{2300}47.81", 1),
        ("60.125", 1),
        ("5.13", 1),
        ("65.25", 1),
    ] {
        assert_eq!(count(&found, wanted), times, "{wanted} in {found:?}");
    }
}

#[test]
fn a_part_that_only_cuts_another_gives_it_its_name_and_material() {
    let text = |extra: &str| {
        format!(
            "part pair {{\n  cad = {{ views = [\"section\"] }}\n  left = trimmed {{}}\n  right = blank {{}}\n  join right on left {{ at = 40 mm }}\n}}\n\npart trimmed {{\n  name = \"Trimmed disc\"\n  material = \"C45\"\n  disc = blank {{}}\n  bore = cylinder {{ d = 20 mm, length = 20 mm, cut = true }}\n  join bore on disc\n{extra}}}\n\npart blank {{\n  name = \"Blank\"\n  material = \"S235\"\n  body = cylinder {{ d = 60 mm, length = 20 mm }}\n}}\n"
        )
    };
    let found = words(&drawn("pair", &text("")));
    for wanted in ["Trimmed disc", "C45", "Blank", "S235"] {
        assert_eq!(count(&found, wanted), 1, "{wanted} in {found:?}");
    }
    let more = "  lid = blank {}\n  join lid on disc { at = -20 mm }\n";
    let found = words(&drawn("pair", &text(more)));
    assert_eq!(count(&found, "Trimmed disc"), 0);
    assert_eq!(count(&found, "Blank"), 1);
}

fn inks(drawn: &Drawn, wanted: Ink) -> Vec<(P2, P2)> {
    let strokes = drawn.sheet.items.iter().filter_map(|item| match item {
        Item::Stroke(stroke) if stroke.ink == wanted => Some(&stroke.path),
        _ => None,
    });
    let lines = strokes.filter_map(|path| match path {
        Path2::Line(a, b) => Some((*a, *b)),
        _ => None,
    });
    lines.collect()
}

fn mesh(views: &str, small: &str, helix: &str) -> Drawn {
    let text = format!(
        "use std/gear\n\npart mesh {{\n  cad = {{ views = [\"{views}\"], hidden = false }}\n  big = gear {{ module = 3 mm, teeth = 40, width = 30 mm, bore = 30 mm, helix = -{helix} }}\n  small = gear {{ module = 3 mm, teeth = 20, width = 34 mm, bore = 20 mm, helix = {helix} }}\n  join small on big {{ at = -2 mm, across = {small}, around = 90 deg, overlap = true }}\n}}\n"
    );
    drawn("mesh", &text)
}

#[test]
fn slanted_teeth_show_as_three_thin_lines_that_follow_the_hand() {
    let steep = |drawn: &Drawn| {
        let lines = inks(drawn, Ink::Thin).into_iter();
        let slopes = lines.map(|(a, b)| (b.y - a.y) / (b.x - a.x));
        slopes
            .filter(|slope| (slope.abs() - 20f64.to_radians().tan()).abs() < 1e-6)
            .collect::<Vec<_>>()
    };
    let gap = "(small.pitch_d + big.pitch_d) / 2";
    let slopes = steep(&mesh("front", gap, "20 deg"));
    assert_eq!(slopes.len(), 6);
    assert_eq!(slopes.iter().filter(|slope| **slope > 0.0).count(), 3);
    assert_eq!(steep(&mesh("front", gap, "0 deg")).len(), 0);
    let cut = steep(&mesh("section", gap, "20 deg"));
    assert_eq!(
        cut.len(),
        3,
        "only the wheel has room for a patch beside its bore"
    );
    assert!(cut.iter().all(|slope| slope.signum() == cut[0].signum()));
    let wrong = "part pin {\n  body = block { length = 9 mm, width = 9 mm, height = 9 mm, cad = { slant = 20 deg } }\n}\n";
    let wrong = drawn("pin", wrong);
    assert!(wrong.notes.iter().any(|note| note.0.contains("cad.slant")));
}

#[test]
fn the_larger_of_two_meshing_pieces_is_dashed_in_the_mesh() {
    for view in ["front", "section"] {
        let met = mesh(view, "(small.pitch_d + big.pitch_d) / 2", "0 deg");
        let dashed = inks(&met, Ink::Hidden);
        let level = |(a, b): &&(P2, P2)| (a.y - b.y).abs() < 1e-6;
        let tips: Vec<_> = dashed.iter().filter(level).collect();
        assert_eq!(tips.len(), 1, "{view}: {dashed:?}");
        let (a, b) = tips[0];
        let scale = met.sheet.scale;
        assert!(((a.x - b.x).abs() - 30.0 * scale).abs() < 2.0 * scale + 1e-6);
        let apart = mesh(view, "(small.tip_d + big.tip_d) / 2 + 1 mm", "0 deg");
        assert_eq!(inks(&apart, Ink::Hidden), []);
    }
}

#[test]
fn a_whole_piece_is_laid_open_in_a_numbered_cut() {
    let text = |open: &str| {
        format!(
            "part post {{\n  cad = {{ views = [\"front\"], sections = [20 mm]{open} }}\n  base = plate {{}}\n  pin = rod {{}}\n  join pin in base.body.side {{ at = 20 mm, lift = 30 mm }}\n}}\n\npart plate {{\n  body = cylinder {{ d = 80 mm, length = 40 mm }}\n  bore = cylinder {{ d = 20 mm, length = 40 mm, cut = true }}\n  join bore in body.side {{ at = 20 mm }}\n}}\n\npart rod {{\n  cad = {{ whole = true }}\n  body = cylinder {{ d = 20 mm, length = 70 mm }}\n  bore = cylinder {{ d = 8 mm, length = 70 mm, cut = true }}\n  join bore on body\n}}\n"
        )
    };
    let shut = drawn("post", &text(""));
    let open = drawn("post", &text(", open = { of = \"pin.bore\", r = 8 mm }"));
    assert!(fills(&open) > fills(&shut));
}

#[test]
fn a_slope_follows_the_face_beside_a_round_corner_and_a_taper_is_twice_the_slope() {
    let plate = drawn(
        "plate",
        "part plate {\n  body = extrude { length = 8 mm, outline = [[0 mm, 0 mm], [100 mm, 0 mm], { at = [100 mm, 60 mm], r = 30 mm, name = \"nose\" }, [0 mm, 50 mm]] }\n  cad = { views = [\"left\"], dims = [{ arc = \"body.nose\" }], marks = [{ slope = true, face = \"body.side3\" }] }\n}\n",
    );
    assert_eq!(plate.notes, []);
    assert_eq!(count(&words(&plate), "1:2.35"), 1);
    let shank = |taper: &str| {
        let text = format!(
            "part shank {{\n  nose = cone {{ d = 30 mm, d_end = 22 mm, length = 40 mm }}\n  cad = {{ marks = [{{ taper = {taper}, face = \"nose.side\" }}] }}\n}}\n"
        );
        drawn("shank", &text)
    };
    assert_eq!(count(&words(&shank("true")), "1:5"), 1);
    assert!(!shank("\"1:10\"").notes.is_empty());
}

const KEYED: &str = "part pin {
  body = cylinder { d = 45 mm, length = 200 mm }
  slot = block { length = 6 mm, width = 170 mm, height = 14 mm, cut = true }
  join slot in body.side { at = 90 mm, around = 90 deg }
}
part wheel {
  body = tube { d = 240 mm, bore = 45 mm, length = 180 mm }
}
part hub {
  a = pin {}
  w = wheel {}
  join w on a.body { at = 0 mm }
  cad = { scale = 1, views = [\"section\", \"left\"], whole = [\"a\"], dims = [{ diameter = \"a.body\", say = \"<> H7/p6\", view = \"section\" }] }
}
";

#[test]
fn a_diameter_written_across_a_long_slot_keeps_its_text_clear() {
    let made = drawn("hub", KEYED);
    let words = words(&made);
    assert_eq!(count(&words, "\u{2300}45 H7/p6"), 1, "{words:?}");
    let found = arc_cad::clashes(&made.sheet);
    assert!(found.is_empty(), "{found:#?}");
}

const COLLAR: &str = "part pin {
  body = cylinder { d = 45 mm, length = 200 mm }
  slot = block { length = 6 mm, width = 112 mm, height = 14 mm, cut = true }
  join slot in body.side { at = 60 mm, around = 90 deg }
  collar = cylinder { d = 70 mm, length = 80 mm }
  join collar on body { at = 120 mm }
}
part wheel {
  body = tube { d = 240 mm, bore = 45 mm, length = 118 mm }
}
part hub {
  a = pin {}
  w = wheel {}
  join w on a.body { at = 0 mm }
  cad = { scale = 1, views = [\"section\", \"left\"], whole = [\"a\"], dims = [{ diameter = \"a.body\", say = \"<> H7/p6\", view = \"section\", shift = { away = 50 mm } }] }
}
";

#[test]
fn a_diameter_is_never_written_where_another_one_shows() {
    let made = drawn("hub", COLLAR);
    let edges = inks(&made, Ink::Outline);
    let sizes = made.sheet.items.iter().filter_map(|item| match item {
        Item::Dim(dim) if dim.label.contains("45 H7/p6") => Some(dim),
        _ => None,
    });
    let sizes: Vec<_> = sizes.collect();
    assert_eq!(sizes.len(), 1);
    let touches = |p: P2| {
        edges.iter().any(|(a, b)| {
            let way = a.way(*b);
            let by = P2::new(p.x - a.x, p.y - a.y).dot(way);
            a.along(way, by.clamp(0.0, a.to(*b))).to(p) < 0.3
        })
    };
    assert!(touches(sizes[0].a) && touches(sizes[0].b), "{:?}", sizes[0]);
}

#[test]
fn a_mark_that_makes_no_sense_is_said() {
    for (mark, wanted) in [
        (
            "{ tolerance = \"run-out\", value = 0.02 mm }",
            "needs a datum",
        ),
        (
            "{ tolerance = \"runout\", value = 0.02 mm }",
            "there is no tolerance `runout`",
        ),
        ("{ tolerance = \"flatness\" }", "needs a value"),
        (
            "{ datum = \"A\", face = \"lid\" }",
            "the faces here are `start`",
        ),
        ("{ weld = \"glue\" }", "there is no weld `glue`"),
        (
            "{ tolerance = \"run-out\", value = 0.02 mm, to = \"C\" }",
            "points to datum C, which no mark gives",
        ),
    ] {
        let text = format!(
            "part pin {{\n  body = cylinder {{ d = 40 mm, length = 80 mm, cad = {{ marks = {mark} }} }}\n}}\n"
        );
        let notes = drawn("wrong", &text).notes;
        assert!(notes[0].0.contains(wanted), "{notes:?}");
    }
}

#[test]
fn a_datum_stands_on_the_view_where_its_face_is_an_edge() {
    let letter = |view: &str, corners: &str| {
        let text = format!(
            "part slab {{\n  cad = {{ views = [\"{view}\"], marks = [{{ face = \"body.bottom\", datum = \"A\" }}] }}\n  body = block {{ length = 80 mm, width = 50 mm, height = 12 mm{corners} }}\n}}\n"
        );
        count(&words(&drawn("slab", &text)), "A")
    };
    let round = ", round = 6 mm, corners = [\"front left\", \"back right\"]";
    for corners in ["", round] {
        for (view, seen) in [("front", 1), ("left", 1), ("top", 0)] {
            assert_eq!(letter(view, corners), seen, "{view}{corners}");
        }
    }
}

#[test]
fn a_spline_is_named_by_its_standard_and_not_by_loose_sizes() {
    let text = "use std/spline\n\npart pin {\n  cad = { views = [\"front\"], sections = [100 mm] }\n  body = cylinder { d = 102 mm, length = 140 mm }\n  teeth = spline { size = \"10x92x102\", length = 90 mm }\n  join teeth in body.end\n}\n";
    let words = words(&drawn("splined", text));
    assert_eq!(count(&words, "ISO 14 - 10x92x102"), 1, "{words:?}");
    assert_eq!(count(&words, "90"), 1, "{words:?}");
    for loose in ["6.54", "11.8", "1.2"] {
        assert_eq!(count(&words, loose), 0, "{loose}: {words:?}");
    }
}

#[test]
fn a_housing_half_shows_how_far_its_bores_stand_apart() {
    let text = "use std/casing\nuse std/shell\n\npart half {\n  size = casing_size { first = { at = 0 mm, outside = 80 mm, room = 60 mm }, second = { at = 260 mm, outside = 125 mm, room = 180 mm }, inside = 320 mm, seat = 60 mm }\n  base = casing_base { size = size }\n}\n";
    let test = "marks_half";
    let folder = crate::place::own(module_path!()).join(test);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("half.arcl"), format!("arc 0.1.0\n\n{text}")).unwrap();
    let record = Record::read(&folder).unwrap();
    let half = record
        .draw("half.arcl", Some("half.base"), Form::Svg)
        .unwrap();
    let words = words(&half);
    assert_eq!(count(&words, "260"), 1, "{words:?} {:?}", half.notes);
    let lost = half.notes.iter().any(|note| note.0.contains("left out"));
    assert!(!lost, "{:?}", half.notes);
}

#[test]
fn a_hole_right_through_a_web_has_no_size_for_where_it_starts() {
    let text = "part disc {\n  cad = { views = [\"section\", \"left\"] }\n  body = cylinder { d = 200 mm, length = 40 mm }\n  light = cylinder { d = 30 mm, length = 57 mm, cut = true, cad = { thru = true, dims = [\"d\"] } }\n  join light on body { at = -13 mm, across = 60 mm, count = 4 }\n}\n";
    let words = words(&drawn("disc", text));
    assert_eq!(count(&words, "13"), 0, "{words:?}");
    assert_eq!(count(&words, "40"), 1, "{words:?}");
}

#[test]
fn a_title_block_names_no_material_when_there_is_none() {
    let text = |own: &str| {
        format!(
            "part pin {{\n  cad = {{ standard = \"TCVN\", language = \"vi\", title = {{ project = \"P-17\" }} }}\n{own}  body = cylinder {{ d = 20 mm, length = 60 mm }}\n}}\n"
        )
    };
    let said = |own: &str| {
        let words = words(&drawn("material", &text(own)));
        words
            .iter()
            .filter(|word| word.contains("Vật liệu:"))
            .count()
    };
    assert_eq!(said("  material = \"C45\"\n"), 1);
    assert_eq!(said(""), 0);
}
