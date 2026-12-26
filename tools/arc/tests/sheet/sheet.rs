use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use arc::{Drawn, Form, Record};

static FOLDERS: AtomicUsize = AtomicUsize::new(0);

fn drawn(name: &str, text: &str, form: Form) -> Drawn {
    let own = FOLDERS.fetch_add(1, Ordering::Relaxed);
    let folder = crate::place::own(module_path!()).join(format!("sheet_{name}_{own}"));
    std::fs::create_dir_all(&folder).unwrap();
    let file = format!("{name}.arcl");
    std::fs::write(folder.join(&file), format!("arc 0.1.0\n\n{text}")).unwrap();
    let record = Record::read(&folder).unwrap();
    record.draw(&file, None, form).unwrap()
}

fn svg(name: &str, text: &str) -> String {
    let drawn = drawn(name, text, Form::Svg);
    assert_eq!(drawn.notes, [], "{name}");
    String::from_utf8(drawn.bytes).unwrap()
}

fn words(svg: &str) -> Vec<&str> {
    svg.split("</text>")
        .filter_map(|part| part.rsplit_once('>'))
        .map(|(_, text)| text)
        .collect()
}

#[test]
fn limits_stand_beside_the_fit_when_asked() {
    let part = |hint: &str| {
        format!(
            "part pin {{\n  cad = {{ {hint} }}\n  body = cylinder {{ d = 40 mm k6, length = 80 mm, cad = {{ tolerances = {{ length = [0.2 mm, -0.1 mm] }} }} }}\n}}\n"
        )
    };
    let asked = svg("pin", &part("limits = true"));
    let asked = words(&asked);
    for wanted in ["\u{2300}40 k6 ", "+0.018", "+0.002", "80 ", "+0.2", "-0.1"] {
        assert!(asked.contains(&wanted), "{wanted} in {asked:?}");
    }
    let plain = svg("pin", &part("limits = false"));
    assert!(words(&plain).contains(&"\u{2300}40 k6"));
}

#[test]
fn an_unknown_fit_is_said_and_no_number_is_made_up() {
    let text = "part pin {\n  cad = { limits = true }\n  body = cylinder { d = 40 mm x6, length = 80 mm }\n}\n";
    let drawn = drawn("odd", text, Form::Svg);
    assert!(
        drawn.notes[0]
            .0
            .contains("ISO 286 has no limits here for 40 mm x6")
    );
    let text = String::from_utf8(drawn.bytes).unwrap();
    assert!(words(&text).contains(&"\u{2300}40 x6"));
}

#[test]
fn a_turned_outline_shows_every_step() {
    let text = "part rod {\n  body = revolve {\n    outline = [[0 mm, 0 mm], [0 mm, 18 mm], [2 mm, 20 mm], [40 mm, 20 mm], [40 mm, 18.5 mm], [43 mm, 18.5 mm], [43 mm, 25 mm], [90 mm, 25 mm], [90 mm, 15 mm], [120 mm, 15 mm], [120 mm, 10 mm], [150 mm, 10 mm], [150 mm, 0 mm]]\n  }\n}\n";
    let sheet = svg("rod", text);
    let found = words(&sheet);
    for wanted in [
        "40",
        "3",
        "47",
        "150",
        "\u{2300}40",
        "\u{2300}37",
        "\u{2300}50",
        "\u{2300}30",
        "\u{2300}20",
    ] {
        assert!(found.contains(&wanted), "{wanted} in {found:?}");
    }
    assert_eq!(found.iter().filter(|text| **text == "30").count(), 2);
}

const SIGNS: [&str; 14] = [
    "straightness",
    "flatness",
    "roundness",
    "cylindricity",
    "line profile",
    "surface profile",
    "parallelism",
    "perpendicularity",
    "angularity",
    "position",
    "concentricity",
    "symmetry",
    "run-out",
    "total run-out",
];

fn pairs(bytes: &[u8]) -> Vec<(String, String)> {
    let text = std::str::from_utf8(bytes).unwrap();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let pairs = lines.as_chunks::<2>().0.iter();
    pairs.map(|[a, b]| ((*a).into(), (*b).into())).collect()
}

fn count(pairs: &[(String, String)], kind: &str) -> usize {
    pairs
        .iter()
        .filter(|(code, value)| code == "0" && value == kind)
        .count()
}

#[test]
fn every_tolerance_is_a_frame_a_cad_program_can_edit() {
    for name in SIGNS {
        let is_form = matches!(
            name,
            "straightness" | "flatness" | "roundness" | "cylindricity"
        );
        let no_mat = matches!(
            name,
            "flatness" | "roundness" | "cylindricity" | "run-out" | "total run-out"
        );
        let mat_arg = if no_mat { "" } else { ", material = \"most\"" };
        let to_arg = if is_form { "" } else { ", to = \"A\"" };
        let text = format!(
            "part pin {{\n  body = cylinder {{\n    d = 60 mm, length = 90 mm\n    cad = {{ marks = [{{ datum = \"A\", face = \"end\" }}, {{ tolerance = \"{name}\", value = 0.02 mm, round = true{mat_arg}{to_arg} }}] }}\n  }}\n}}\n"
        );
        let made = drawn("frame", &text, Form::Dxf);
        assert_eq!(made.notes, [], "{name}");
        let pairs = pairs(&made.bytes);
        assert_eq!(count(&pairs, "TOLERANCE"), 1, "{name}");
        assert_eq!(count(&pairs, "LEADER"), 1, "{name}");
        let frame = pairs.iter().find(|(_, value)| value.contains("\\Fgdt;"));
        let (_, frame) = frame.unwrap();
        let expected_mat = if no_mat { "" } else { "{\\Fgdt;m}" };
        let expected_to = if is_form { "" } else { "%%v%%vA" };
        let expected = format!("%%v{{\\Fgdt;n}}0.02{expected_mat}{expected_to}");
        assert!(frame.ends_with(&expected), "{name}: {frame}");
    }
}

#[test]
fn marks_are_blocks_with_attributes_and_tied_leaders() {
    let text = "part plate {
  base = block {
    length = 120 mm, width = 80 mm, height = 30 mm
    cad = { marks = [{ datum = \"A\", face = \"bottom\" }, { ra = 3.2, machined = false, face = \"top\" }, { weld = \"fillet\", size = \"a5\", around = true, process = \"111\", face = \"end\" }] }
  }
}
";
    let made = drawn("signs", text, Form::Dxf);
    assert_eq!(made.notes, []);
    let pairs = pairs(&made.bytes);
    let titled = pairs
        .iter()
        .position(|(_, value)| value == "ENTITIES")
        .unwrap();
    let title = pairs.iter().skip(titled).filter(|(code, _)| code == "2");
    assert_eq!(title.filter(|(_, name)| name == "ARC_TITLE").count(), 1);
    assert_eq!(count(&pairs, "INSERT"), 4);
    assert_eq!(count(&pairs, "ATTRIB"), 4 + 6);
    for value in ["ARC_DATUM", "ARC_FINISH", "ARC_WELD", "Ra 3.2", "a5", "111"] {
        assert!(pairs.iter().any(|(_, found)| found == value), "{value}");
    }
    let lead = pairs
        .iter()
        .position(|(_, value)| value == "LEADER")
        .unwrap();
    let tied = pairs[lead..]
        .iter()
        .find(|(code, _)| code == "340")
        .unwrap();
    assert_ne!(tied.1, "0");
}

const LEVER: &str = "part lever {
  body = extrude { length = 8 mm, outline = [
    { at = [0 mm, 0 mm], r = 24 mm },
    { at = [115 mm, 14 mm], r = 38 mm },
    { at = [129 mm, 77 mm], r = 24 mm, fillet = 84 mm }
  ] }
  big = cylinder { d = 38 mm, length = 8 mm, cut = true }
  low = cylinder { d = 16 mm, length = 8 mm, cut = true }
  top = cylinder { d = 16 mm, length = 8 mm, cut = true }
  join big in body.end { at = 115 mm, across = 14 mm }
  join low in body.end { at = 0 mm, across = 0 mm }
  join top in body.end { at = 129 mm, across = 77 mm }
}
";

fn sorted(made: &Drawn) -> Vec<String> {
    let mut found = Vec::new();
    for item in &made.sheet.items {
        match item {
            arc_cad::Item::Dim(dim) => found.push(dim.label.clone()),
            arc_cad::Item::Radius(radius) => found.push(radius.label.clone()),
            arc_cad::Item::Words(words) => found.push(words.text.clone()),
            _ => {}
        }
    }
    found.sort();
    found
}

#[test]
fn a_flat_plate_is_seen_on_its_face_with_centres_and_radii() {
    let made = drawn("lever", LEVER, Form::Dxf);
    assert_eq!(made.notes, []);
    assert_eq!(
        sorted(&made),
        [
            "115",
            "14",
            "2x \u{2300}16",
            "38",
            "77",
            "R24",
            "R38",
            "R84",
            "t = 8",
            "\u{2300}38",
            "\u{2300}48"
        ]
    );
    let holes = made.sheet.items.iter().filter_map(|item| match item {
        arc_cad::Item::Stroke(stroke) => match stroke.path {
            arc_cad::Path2::Arc { center, radius, .. } if (radius - 8.0).abs() < 1e-6 => {
                Some(center)
            }
            _ => None,
        },
        _ => None,
    });
    let mut holes: Vec<_> = holes.collect();
    holes.sort_by(|a, b| a.x.total_cmp(&b.x));
    let (low, top) = (holes[0], holes[holes.len() - 1]);
    assert!((top.x - low.x - 129.0).abs() < 1e-6, "{low:?} {top:?}");
    assert!((top.y - low.y - 77.0).abs() < 1e-6, "{low:?} {top:?}");
}

#[test]
fn holes_on_a_circle_get_the_circle_and_its_diameter() {
    let text = "part cover {
  body = extrude { length = 6 mm, outline = around(3, [{ at = polar(60 mm, 90 deg), r = 15 mm, fillet = 90 mm }]) }
  hole = cylinder { d = 15 mm, length = 6 mm, cut = true }
  join hole in body.end { across = 60 mm, count = 3 }
}
";
    let made = drawn("cover", text, Form::Svg);
    assert_eq!(made.notes, []);
    assert_eq!(
        sorted(&made),
        ["3x R15", "3x R90", "3x \u{2300}15", "t = 6", "\u{2300}120"]
    );
}

#[test]
fn a_sheet_prints_as_vectors_and_as_a_picture() {
    let made = drawn("lever", LEVER, Form::Pdf);
    assert!(made.bytes.starts_with(b"%PDF-"));
    let (wide, high) = (
        made.sheet.width / 25.4 * 72.0,
        made.sheet.height / 25.4 * 72.0,
    );
    let text = String::from_utf8_lossy(&made.bytes);
    let media = text
        .split_once("/MediaBox [0 0 ")
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(inside, _)| inside)
        .expect("the PDF states its MediaBox");
    let numbers: Vec<f64> = media
        .split_whitespace()
        .filter_map(|number| number.parse().ok())
        .collect();
    assert_eq!(numbers.len(), 2, "{media}");
    assert!(
        (numbers[0] - wide).abs() < 0.01 && (numbers[1] - high).abs() < 0.01,
        "{numbers:?} against {wide} x {high}"
    );
    assert!(text.contains("\n0.5 w") && text.contains("\n0.25 w"));
    assert!(!text.contains("/Subtype /Image"));
    assert_eq!(made.bytes, drawn("lever", LEVER, Form::Pdf).bytes);
    let made = drawn("lever", LEVER, Form::Png);
    assert!(made.bytes.starts_with(b"\x89PNG"));
    let side = |at: usize| u32::from_be_bytes(made.bytes[at..at + 4].try_into().unwrap());
    assert_eq!(f64::from(side(16)), made.sheet.width * 8.0);
    assert_eq!(f64::from(side(20)), made.sheet.height * 8.0);
}

fn texts(made: &Drawn) -> Vec<String> {
    let items = made.sheet.items.iter().chain(&made.sheet.frame);
    let words = items.flat_map(|item| match item {
        arc_cad::Item::Sign(sign) if sign.name.starts_with("ARC_T") => sign.placed(),
        own => vec![own.clone()],
    });
    let words = words.filter_map(|item| match item {
        arc_cad::Item::Words(words) => Some(words.text),
        arc_cad::Item::Dim(dim) => Some(dim.label),
        _ => None,
    });
    words.collect()
}

const GROOVED: &str = "part pin {
  cad = { details = { of = \"neck\", scale = 5 } }
  left = cylinder { d = 30 mm, length = 40 mm }
  neck = cylinder { d = 28 mm, length = 2 mm }
  right = cylinder { d = 30 mm, length = 20 mm }
  join left, neck, right
}
";

#[test]
fn a_detail_has_its_letter_its_scale_and_true_sizes() {
    let made = drawn("grooved", GROOVED, Form::Dxf);
    assert_eq!(made.notes, []);
    let found = texts(&made);
    for wanted in ["A", "A (5:1)", "2", "\u{2300}28"] {
        assert!(
            found.iter().any(|text| text == wanted),
            "{wanted} {found:?}"
        );
    }
    let wide = made.sheet.items.iter().find_map(|item| match item {
        arc_cad::Item::Dim(dim) if dim.label == "2" => {
            let (a, b) = dim.ends();
            Some(a.to(b))
        }
        _ => None,
    });
    assert!((wide.unwrap() - 10.0).abs() < 1e-6, "{wide:?}");
    let pairs = pairs(&made.bytes);
    assert!(pairs.contains(&("1".to_owned(), "2".to_owned())));
    let lost = GROOVED.replace("of = \"neck\"", "of = \"nek\"");
    let notes = drawn("lost", &lost, Form::Svg).notes;
    assert!(notes[0].0.contains("`nek`, which is not here"), "{notes:?}");
}

fn middle(made: &Drawn, high: f64) -> f64 {
    let mut ends = made.sheet.items.iter().filter_map(|item| match item {
        arc_cad::Item::Dim(dim) if (dim.value - high).abs() < 1e-9 => Some(dim.line.y),
        _ => None,
    });
    ends.next_back().unwrap()
}

#[test]
fn third_angle_puts_the_top_view_above() {
    let text = |kind: &str| {
        format!(
            "part box {{\n  cad = {{ projection = \"{kind}\", sheet = \"ANSI B\", views = [\"front\", \"top\", \"iso\"] }}\n  body = block {{ length = 90 mm, width = 50 mm, height = 30 mm }}\n}}\n"
        )
    };
    let first = drawn("first", &text("first"), Form::Svg);
    let third = drawn("third", &text("third"), Form::Svg);
    for made in [&first, &third] {
        assert_eq!(made.notes, []);
        assert!((made.sheet.width - 431.8).abs() < 1e-9);
    }
    assert!(middle(&first, 50.0) < middle(&first, 30.0));
    assert!(middle(&third, 50.0) > middle(&third, 30.0));
}

fn plate(hint: &str) -> String {
    format!(
        "part tag {{\n  body = extrude {{ length = 5 mm, outline = [{{ at = [0 mm, 0 mm], r = 30 mm }}, {{ at = [80 mm, 0 mm], r = 20 mm }}] }}\n  cad = {{ lines = [{hint}] }}\n}}\n"
    )
}

#[test]
fn a_line_on_a_face_reaches_the_sheet_at_full_size() {
    let text = plate(
        "{ outline = [[24 mm, 0 mm], { at = [0 mm, 0 mm], r = 24 mm }, [0 mm, 24 mm]], open = true, thin = true }",
    );
    let made = drawn("tag", &text, Form::Dxf);
    assert_eq!(made.notes, []);
    let pairs = pairs(&made.bytes);
    let thin = pairs
        .iter()
        .rposition(|(code, value)| code == "8" && value == "THIN")
        .unwrap();
    let after = |wanted: &str| {
        let mut rest = pairs[thin..].iter();
        let (_, value) = rest.find(|(code, _)| code == wanted).unwrap();
        value.parse::<f64>().unwrap()
    };
    for (code, wanted) in [("40", 24.0), ("50", 0.0), ("51", 90.0)] {
        let off = (after(code) - wanted + 180.0).rem_euclid(360.0) - 180.0;
        assert!(off.abs() < 1e-6, "{code}");
    }
    let bare = pairs_of(&plate(""));
    assert!(!bare.iter().any(|(_, value)| value == "THIN"));
}

fn pairs_of(text: &str) -> Vec<(String, String)> {
    pairs(&drawn("bare", text, Form::Dxf).bytes)
}

#[test]
fn an_open_line_that_starts_on_a_disc_says_how_to_fix_it() {
    let text =
        plate("{ outline = [{ at = [0 mm, 0 mm], r = 24 mm }, [0 mm, 24 mm]], open = true }");
    let made = drawn("loose", &text, Form::Svg);
    assert_eq!(made.notes.len(), 1);
    assert!(
        made.notes[0]
            .0
            .starts_with("line 1 of `tag.cad.lines` is left out: an open line must start and end")
    );
}

#[test]
fn a_plotted_sheet_prints_whole_and_as_a_close_up() {
    let made = drawn("lever", LEVER, Form::Dxf);
    let file = crate::place::own(module_path!()).join("sheet_png_lever.dxf");
    std::fs::write(&file, &made.bytes).unwrap();
    let side = |png: &[u8], at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());

    let whole = arc::sheet_png(&file, None, None).unwrap();
    assert!(whole.png.starts_with(b"\x89PNG"));
    let [wide, high] = whole.paper;
    assert!(wide > high && high > 0.0, "{:?}", whole.paper);
    assert_eq!(f64::from(side(&whole.png, 16)), (wide * 8.0).round());

    let crop = arc::Crop {
        low: arc::P2::new(0.0, 0.0),
        high: arc::P2::new(wide / 4.0, high / 4.0),
        wide: 600,
    };
    let close = arc::sheet_png(&file, None, Some(&crop)).unwrap();
    assert_eq!(side(&close.png, 16), 600);
    assert_eq!(close.name, whole.name);

    let missing = arc::sheet_png(&file, Some("no such sheet"), None).unwrap_err();
    assert!(
        missing.contains("no sheet named no such sheet"),
        "{missing}"
    );
}

#[test]
fn a_sheet_opens_as_a_scene_and_a_snapshot_that_agree() {
    let made = drawn("lever", LEVER, Form::Dxf);
    let file = crate::place::own(module_path!()).join("sheet_scene_lever.dxf");
    std::fs::write(&file, &made.bytes).unwrap();

    let opened = arc::sheet_scene(&file, None).unwrap();
    let mut json = Vec::new();
    brotli::BrotliDecompress(&mut opened.scene.as_slice(), &mut json).unwrap();
    let scene: serde_json::Value = serde_json::from_slice(&json).unwrap();
    assert_eq!(scene["v"], 1);
    assert_eq!(scene["ly"], opened.name.as_str());

    let sheet = arc_geom::sheet::open_snapshot(&opened.snapshot).unwrap();
    assert_eq!(sheet.entities().count(), opened.items);
    let handles = |items: &serde_json::Value| {
        items
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["h"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let on_sheet = handles(&scene["e"]);
    assert!(!on_sheet.is_empty());
    let kept: Vec<String> = sheet
        .items
        .iter()
        .map(|item| item.look.handle.clone())
        .collect();
    assert_eq!(on_sheet, kept);
    let ids: std::collections::HashSet<u64> = sheet.entities().map(|item| item.id).collect();
    assert_eq!(ids.len(), opened.items);

    let missing = arc::sheet_scene(&file, Some("no such sheet"))
        .err()
        .unwrap();
    assert!(
        missing.contains("no sheet named no such sheet"),
        "{missing}"
    );
}

#[test]
fn dual_branch_ra_exports_two_leaders_tied_to_one_finish_block() {
    let text = "part grooved {
  body = block { length = 60 mm, width = 40 mm, height = 30 mm }
  slot = block { length = 10 mm, width = 40 mm, height = 16 mm, cut = true }
  join slot in body.top { at = 30 mm }
  cad = {
    views = [\"front\", \"top\", \"left\"]
    marks = [{ ra = 1.6, machined = true, faces = [\"slot.top\", \"slot.bottom\"] }]
  }
}
";
    let made = drawn("dual_ra", text, Form::Dxf);
    assert_eq!(made.notes, [], "{:?}", made.notes);
    let finishes: Vec<_> = made
        .sheet
        .items
        .iter()
        .filter_map(|item| match item {
            arc_cad::Item::Sign(sign) if sign.name == "ARC_FINISH" => Some(sign.as_ref()),
            _ => None,
        })
        .collect();
    assert_eq!(finishes.len(), 1);
    let sign = finishes[0];
    assert_eq!(sign.leads.len(), 2);
    assert!(sign.leads[0].points[1].to(sign.leads[1].points[1]) < 1e-6);
    let pairs = pairs(&made.bytes);
    assert_eq!(count(&pairs, "LEADER"), 2);
    assert!(pairs.iter().any(|(_, found)| found == "Ra 1.6"));
    let entities = pairs
        .iter()
        .position(|(_, value)| value == "ENTITIES")
        .unwrap();
    let entity_pairs = &pairs[entities..];
    let finish_inserts = entity_pairs
        .iter()
        .filter(|(code, val)| code == "2" && val == "ARC_FINISH")
        .count();
    assert_eq!(finish_inserts, 1);
    let tied: Vec<&str> = entity_pairs
        .iter()
        .enumerate()
        .filter(|(_, (code, val))| code == "0" && val == "LEADER")
        .map(|(idx, _)| {
            entity_pairs[idx..]
                .iter()
                .find(|(c, _)| c == "340")
                .map(|(_, h)| h.as_str())
                .unwrap()
        })
        .collect();
    assert_eq!(tied.len(), 2);
    assert_eq!(tied[0], tied[1]);
    assert_ne!(tied[0], "0");
}

#[test]
fn a_vietnamese_title_block_names_the_material_and_the_units() {
    let text = "part pin {\n  material = \"C45\"\n  cad = { language = \"vi\", standard = \"TCVN\", title = { project = \"P-1\", number = \"01\" } }\n  body = cylinder { d = 40 mm, length = 80 mm }\n}\n";
    let sheet = svg("title_block", text);
    let said = words(&sheet);
    assert!(
        said.iter()
            .any(|word| word.contains("Vật liệu") && word.contains("C45")),
        "{said:?}"
    );
    assert!(said.iter().any(|word| word.contains("Đơn vị")), "{said:?}");
    assert!(said.iter().any(|word| word.contains("mm")), "{said:?}");
}

#[test]
fn the_reducer_sheet_keeps_its_dimensions_clear_of_each_other() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/words");
    let record = Record::read(&folder).unwrap();
    let made = record.draw("reducer.arcl", None, Form::Dxf).unwrap();
    let crowded: Vec<&str> = made
        .notes
        .iter()
        .map(|note| note.0.as_str())
        .filter(|note| note.contains("mm apart; keep") || note.contains("runs through the text"))
        .collect();
    assert!(crowded.is_empty(), "{crowded:?}");
}
