use std::fs;
use std::process::Command;

const MACHINE: &str = r#"arc 0.1.0

part case {
  name = "Case"
  body = block { length = 240 mm, width = 120 mm, height = 160 mm }
  one = cylinder { d = 50 mm, length = 130 mm, cut = true }
  two = cylinder { d = 50 mm, length = 130 mm, cut = true }
  high = cylinder { d = 40 mm, length = 250 mm, cut = true }
  join one in body.front { left = 70 mm, bottom = 40 mm }
  join two in body.front { left = 170 mm, bottom = 40 mm }
  join high in body.left { centred = true, bottom = 120 mm }
  feet = cylinder { d = 9 mm, length = 20 mm, cut = true }
  join feet in body.bottom { left = 20 mm, right = 20 mm, front = 15 mm, back = 15 mm }
}

part bar {
  name = "Bar"
  in size = 30 mm
  in long = 160 mm
  body = cylinder { d = size, length = long }
}

part ring {
  in label: text
  in out = 50 mm
  in bore = 30 mm
  in long = 20 mm
  name = label
  body = tube { d = out, bore = bore, length = long }
}

part line {
  in out = 50 mm
  in size = 30 mm
  in long = 160 mm
  in mark: text
  bar = bar { size = size, long = long }
  near = ring { label = "Near " + mark, out = out, bore = size }
  mid = ring { label = "Mid " + mark, out = out, bore = size, long = 30 mm }
  far = ring { label = "Far " + mark, out = out, bore = size }
  join near on bar.body { at = 0 mm }
  join mid on bar.body { at = 45 mm }
  join far on bar.body { at = 100 mm }
}

part machine {
  case = case {}
  one = line { mark = "one" }
  two = line { mark = "two" }
  high = line { mark = "high", out = 40 mm, size = 20 mm, long = 270 mm }
  join one.bar on case.one { at = 0 mm }
  join two.bar on case.two { at = 0 mm }
  join high.bar on case.high { at = 0 mm }
  cad = { views = [VIEWS], scale = 0.2, sheet = "A2" }
}
"#;

fn arc(args: &[&str]) -> (i32, String) {
    let run = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    let said = String::from_utf8([run.stdout, run.stderr].concat()).unwrap();
    (run.status.code().unwrap(), said)
}

fn sized(drawn: &str, value: f64) -> bool {
    let text = fs::read_to_string(drawn).unwrap();
    let rows: Vec<&str> = text.lines().map(str::trim).collect();
    rows.windows(2).any(|pair| {
        pair[0] == "42"
            && pair[1]
                .parse::<f64>()
                .is_ok_and(|own| (own - value).abs() < 1e-3)
    })
}

#[test]
fn an_end_that_sticks_out_shows_its_size_however_far_it_runs_inside() {
    let (_, code, said) = sheet("tail", "\"section\", \"front\"");
    assert_eq!(code, 0, "{said}");
    let folder = crate::place::own(module_path!()).join("cut_tail");
    let drawn = folder.join("machine.dxf");
    assert!(sized(drawn.to_str().unwrap(), 20.0));
    assert!(sized(drawn.to_str().unwrap(), 30.0));
}

fn sheet(name: &str, views: &str) -> (String, i32, String) {
    let folder = crate::place::own(module_path!()).join(format!("cut_{name}"));
    fs::create_dir_all(&folder).unwrap();
    let spot = |name: &str| folder.join(name).to_str().unwrap().to_owned();
    let (file, out) = (spot("machine.arcl"), spot("machine.dxf"));
    fs::write(&file, MACHINE.replace("VIEWS", views)).unwrap();
    let (code, drawn) = arc(&["render", &file, "-o", &out]);
    assert_eq!(code, 0, "{drawn}");
    let (code, said) = arc(&["verify", &out]);
    (drawn, code, said)
}

#[test]
fn a_typed_section_is_cut_along_the_most_shafts_and_numbers_every_part() {
    let (drawn, code, said) = sheet("along", "\"section\", \"front\"");
    assert!(
        drawn.contains("as `section_top`: that shows 2 turning axes"),
        "{drawn}"
    );
    assert!(
        drawn.contains("1:1 fits it too: write cad.scale = 1,"),
        "{drawn}"
    );
    assert!(!drawn.contains("have no number"), "{drawn}");
    assert!(code == 0 && !said.contains("loose size"), "{said}");
}

#[test]
fn a_part_hidden_in_every_view_still_gets_its_number() {
    let (drawn, _, said) = sheet("hidden", "\"front\"");
    assert!(!drawn.contains("have no number"), "{drawn}");
    assert!(!said.contains("have no number on a view"), "{said}");
}

#[test]
fn leaders_that_cross_fail_the_sheet() {
    let (_, code, said) = sheet("crossed", "\"section\", \"front\"");
    assert!(code == 0 && !said.contains("crossed leaders"), "{said}");
    let folder = crate::place::own(module_path!()).join("cut_crossed");
    let text = fs::read_to_string(folder.join("machine.dxf")).unwrap();
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let tips: Vec<usize> = (0..lines.len())
        .filter(|at| lines[*at] == "LEADER")
        .map(|at| {
            at + lines[at..]
                .iter()
                .position(|line| line.trim() == "10")
                .unwrap()
                + 1
        })
        .collect();
    let value = |at: usize| text.lines().nth(at).unwrap().trim().parse::<f64>().unwrap();
    let front: Vec<usize> = {
        let top = tips.iter().map(|at| value(at + 2)).fold(f64::MIN, f64::max);
        tips.iter()
            .copied()
            .filter(|at| value(at + 2) > top - 45.0)
            .collect()
    };
    let low = front
        .iter()
        .copied()
        .min_by(|a, b| value(*a).total_cmp(&value(*b)));
    let high = front
        .iter()
        .copied()
        .max_by(|a, b| value(*a).total_cmp(&value(*b)));
    let (low, high) = (low.unwrap(), high.unwrap());
    lines.swap(low, high);
    lines.swap(low + 2, high + 2);
    let out = folder.join("bad.dxf");
    lines.push(String::new());
    fs::write(&out, lines.join("\n")).unwrap();
    let (code, said) = arc(&["verify", out.to_str().unwrap()]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("the leaders of these part numbers cross:"),
        "{said}"
    );
}

fn loop_has(ring: &[(arc_cad::P2, f64)], p: arc_cad::P2) -> bool {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .filter(|((a, _), (b, _))| {
            (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x).mul_add((p.y - a.y) / (b.y - a.y), a.x)
        })
        .count()
        % 2
        == 1
}

fn compose_sheet(name: &str, text: &str) -> (arc_cad::Sheet, Vec<arc_cad::Note>) {
    let dir = crate::place::own(module_path!()).join(format!("cut_{name}"));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(format!("{name}.arcl")), text).unwrap();
    let made = arc::Record::read(&dir)
        .unwrap()
        .draw(&format!("{name}.arcl"), None, arc::Form::Svg)
        .unwrap();
    (made.sheet, made.notes)
}

#[test]
fn open_cutaway_masks_whole_fastener_shank_from_hatch() {
    let text = "arc 0.1.0\n\nuse std/bolt\n\npart housing {\n  plate = block { length = 80 mm, width = 30 mm, height = 24 mm }\n}\n\npart asm {\n  housing = housing {}\n  pin = bolt { size = \"M10\", length = 35 mm }\n  join pin in housing.plate.top { centred = true, lift = pin.table.head }\n  cad = { views = [\"front\"], hidden = false, open = [{ of = \"pin\", view = \"front\", outline = [[-22 mm, -18 mm], [22 mm, -18 mm], [22 mm, 18 mm], [-22 mm, 18 mm]] }] }\n}\n";
    let (sheet, notes) = compose_sheet("open_pin", text);
    assert_eq!(notes, []);
    let hatch_loops: Vec<&Vec<(arc_cad::P2, f64)>> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            arc_cad::Item::Hatch(h) => Some(&h.loops),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(
        hatch_loops.len() >= 2,
        "expected split hatch loops around whole pin, got {}",
        hatch_loops.len()
    );
    let (min_x, max_x, min_y, max_y) = hatch_loops.iter().flat_map(|r| r.iter()).fold(
        (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
        |(lx, hx, ly, hy), (p, _)| (lx.min(p.x), hx.max(p.x), ly.min(p.y), hy.max(p.y)),
    );
    let (cx, cy) = (f64::midpoint(min_x, max_x), f64::midpoint(min_y, max_y));
    let scale = sheet.scale;
    let pin_x = sheet
        .items
        .iter()
        .find_map(|item| match item {
            arc_cad::Item::Stroke(s) if s.ink == arc_cad::Ink::Center => match s.path {
                arc_cad::Path2::Line(a, b)
                    if (a.x - b.x).abs() < 1e-3 && (a.x - cx).abs() < 2.0 * scale =>
                {
                    Some(a.x)
                }
                _ => None,
            },
            _ => None,
        })
        .expect("expected vertical center line for pin");
    let filled = |p: arc_cad::P2| hatch_loops.iter().filter(|r| loop_has(r, p)).count() % 2 == 1;
    assert!(filled(arc_cad::P2::new(12.0f64.mul_add(-scale, pin_x), cy)));
    assert!(filled(arc_cad::P2::new(12.0f64.mul_add(scale, pin_x), cy)));
    for ix in -3..=3 {
        for iy in -4..=4 {
            let p = arc_cad::P2::new(
                (f64::from(ix) * scale).mul_add(1.2, pin_x),
                (f64::from(iy) * scale).mul_add(2.0, cy),
            );
            assert!(!filled(p), "hatch crosses whole pin shank at ({ix}, {iy})");
        }
    }
    let shank_outlines = sheet
        .items
        .iter()
        .filter(|item| {
            matches!(
                item,
                arc_cad::Item::Stroke(s)
                    if s.ink == arc_cad::Ink::Outline
                        && matches!(
                            s.path,
                            arc_cad::Path2::Line(a, b)
                                if (a.x - b.x).abs() < 1e-3
                                    && (a.y - b.y).abs() > 20.0 * scale
                                    && ((a.x - pin_x).abs() - 5.0 * scale).abs() < 0.2 * scale
                        )
            )
        })
        .count();
    assert!(
        shank_outlines >= 2,
        "expected both whole pin shank outline edges, got {shank_outlines}"
    );
}

#[test]
fn open_cutaway_masks_taper_pin_with_zero_crossing_hatch_lines() {
    let text = "arc 0.1.0\n\npart housing {\n  plate = block { length = 80 mm, width = 30 mm, height = 24 mm }\n}\n\npart pin {\n  body = cone { d = 10 mm, d_end = 8 mm, length = 34 mm }\n  cad = { whole = true }\n}\n\npart asm {\n  housing = housing {}\n  pin = pin {}\n  join pin in housing.plate.top { centred = true, lift = 5 mm }\n  cad = { views = [\"front\"], hidden = false, open = [{ of = \"pin\", view = \"front\", outline = [[-22 mm, -18 mm], [22 mm, -18 mm], [22 mm, 18 mm], [-22 mm, 18 mm]] }] }\n}\n";
    let (sheet, notes) = compose_sheet("open_taper_pin", text);
    assert_eq!(notes, []);
    let hatch_loops: Vec<&Vec<(arc_cad::P2, f64)>> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            arc_cad::Item::Hatch(h) => Some(&h.loops),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(hatch_loops.len() >= 2, "got {}", hatch_loops.len());
    let (min_x, max_x, min_y, max_y) = hatch_loops.iter().flat_map(|r| r.iter()).fold(
        (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
        |(lx, hx, ly, hy), (p, _)| (lx.min(p.x), hx.max(p.x), ly.min(p.y), hy.max(p.y)),
    );
    let (cx, cy) = (f64::midpoint(min_x, max_x), f64::midpoint(min_y, max_y));
    let scale = sheet.scale;
    let filled = |p: arc_cad::P2| hatch_loops.iter().filter(|r| loop_has(r, p)).count() % 2 == 1;
    assert!(filled(arc_cad::P2::new(12.0f64.mul_add(-scale, cx), cy)));
    assert!(filled(arc_cad::P2::new(12.0f64.mul_add(scale, cx), cy)));
    for iy in -4..=4 {
        for ix in -2..=2 {
            let p = arc_cad::P2::new(
                (f64::from(ix) * scale).mul_add(1.3, cx),
                (f64::from(iy) * scale).mul_add(2.0, cy),
            );
            assert!(!filled(p), "hatch crosses taper pin shank at ({ix}, {iy})");
        }
    }
}

fn sheet_hatch_loops(sheet: &arc_cad::Sheet) -> Vec<&Vec<(arc_cad::P2, f64)>> {
    sheet
        .items
        .iter()
        .filter_map(|item| match item {
            arc_cad::Item::Hatch(h) => Some(&h.loops),
            _ => None,
        })
        .flatten()
        .collect()
}

fn hatch_filled(loops: &[&Vec<(arc_cad::P2, f64)>], p: arc_cad::P2) -> bool {
    loops.iter().filter(|r| loop_has(r, p)).count() % 2 == 1
}

#[test]
fn open_keyway_cutaway_hatches_whole_shaft_and_masks_key() {
    let text = "arc 0.1.0\n\nuse std/key\n\npart spindle {\n  cad = { whole = true }\n  body = cylinder { d = 30 mm, length = 120 mm }\n  slot = keyway { d = 30 mm, length = 40 mm }\n  join slot in body.side { at = 40 mm, around = 0 deg }\n}\n\npart asm {\n  shaft = spindle {}\n  key_out = key { d = 30 mm, length = 40 mm }\n  join key_out in shaft.body.side { at = 40 mm, around = 0 deg, lift = key_out.proud }\n  cad = { views = [\"front\"], hidden = false, open = [{ of = \"key_out\", view = \"front\", outline = [[-25 mm, -24 mm], [25 mm, -24 mm], [25 mm, 16 mm], [-25 mm, 16 mm]] }] }\n}\n";
    let (sheet, notes) = compose_sheet("open_key_shaft", text);
    assert_eq!(notes, []);
    let loops = sheet_hatch_loops(&sheet);
    assert!(
        !loops.is_empty(),
        "expected shaft hatch inside keyway cutaway"
    );
    let (min_x, max_x, min_y, max_y) = loops.iter().flat_map(|r| r.iter()).fold(
        (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
        |(lx, hx, ly, hy), (p, _)| (lx.min(p.x), hx.max(p.x), ly.min(p.y), hy.max(p.y)),
    );
    let cx = f64::midpoint(min_x, max_x);
    let scale = sheet.scale;
    assert!(
        hatch_filled(&loops, arc_cad::P2::new(cx, min_y + 6.0 * scale)),
        "expected shaft hatched below keyway"
    );
    assert!(
        !hatch_filled(&loops, arc_cad::P2::new(cx, max_y - 1.5 * scale)),
        "expected feather key unhatched inside keyway"
    );
}

#[test]
fn open_slice_hatches_whole_shaft_inside_housing_cutaway_and_masks_excluded_key() {
    let text = "arc 0.1.0\n\nuse std/key\n\npart casing {\n  body = block { length = 140 mm, width = 60 mm, height = 70 mm }\n  room = block { length = 90 mm, width = 44 mm, height = 44 mm, cut = true }\n  join room in body.top { centred = true, lift = -13 mm }\n  bore = cylinder { d = 28 mm, length = 160 mm, cut = true }\n  join bore in body.left { centred = true }\n}\n\npart spindle {\n  cad = { whole = true }\n  body = cylinder { d = 28 mm, length = 180 mm }\n  slot = keyway { d = 28 mm, length = 34 mm }\n  join slot in body.side { at = 10 mm, around = 0 deg }\n}\n\npart asm {\n  housing = casing {}\n  shaft = spindle {}\n  join shaft.body in housing.bore { at = -20 mm }\n  key_in = key { d = 28 mm, length = 34 mm }\n  join key_in in shaft.body.side { at = 10 mm, around = 0 deg, lift = key_in.proud }\n  cad = { views = [\"front\"], hidden = false, open = [{ of = \"shaft\", view = \"front\", outline = [[-75 mm, -40 mm], [75 mm, -40 mm], [75 mm, 40 mm], [-75 mm, 40 mm]] }, { of = \"shaft\", view = \"front\", outline = [[-85 mm, -16 mm], [-40 mm, -16 mm], [-40 mm, 20 mm], [-85 mm, 20 mm]], slice = [\"shaft\"], exclude = [\"key_in\"] }] }\n}\n";
    let (sheet, notes) = compose_sheet("open_slice_shaft", text);
    assert_eq!(notes, []);
    let loops = sheet_hatch_loops(&sheet);
    assert!(
        loops.len() >= 2,
        "expected housing and shaft hatches, got {}",
        loops.len()
    );
    let (min_x, max_x, min_y, max_y) = loops.iter().flat_map(|r| r.iter()).fold(
        (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
        |(lx, hx, ly, hy), (p, _)| (lx.min(p.x), hx.max(p.x), ly.min(p.y), hy.max(p.y)),
    );
    let scale = sheet.scale;
    let shaft_mid_y = f64::midpoint(min_y, max_y);
    let right_shaft_pt = arc_cad::P2::new(max_x - 30.0 * scale, shaft_mid_y);
    assert!(
        !hatch_filled(&loops, right_shaft_pt),
        "expected whole shaft unhatched inside giant housing cutaway"
    );
    let left_shaft_pt = arc_cad::P2::new(min_x + 25.0 * scale, shaft_mid_y - 4.0 * scale);
    assert!(
        hatch_filled(&loops, left_shaft_pt),
        "expected shaft hatched inside local slice cutaway"
    );
    let key_pt = arc_cad::P2::new(min_x + 25.0 * scale, shaft_mid_y + 12.5 * scale);
    assert!(
        !hatch_filled(&loops, key_pt),
        "expected excluded key unhatched"
    );
    assert!(
        hatch_filled(
            &loops,
            arc_cad::P2::new(max_x - 10.0 * scale, min_y + 6.0 * scale)
        ),
        "expected housing wall hatched inside giant housing cutaway"
    );
}

#[test]
fn open_half_right_cuts_cap_left_view_without_coordinates() {
    let text = "arc 0.1.0\n\npart breather {\n  body = cylinder { d = 40 mm, length = 30 mm }\n  bore = cylinder { d = 16 mm, length = 22 mm, cut = true }\n  join bore in body.start { at = -1 mm }\n}\n\npart asm {\n  cap = breather {}\n  cad = { views = [\"left\"], hidden = false, dims = false, open = [{ of = \"cap\", view = \"left\", half = \"right\" }] }\n}\n";
    let (sheet, notes) = compose_sheet("open_half_cap_left", text);
    assert_eq!(notes, []);
    let loops = sheet_hatch_loops(&sheet);
    assert!(
        !loops.is_empty(),
        "expected right-half section hatch on cap"
    );
    let outlines: Vec<&arc_cad::Path2> = sheet
        .items
        .iter()
        .filter_map(|item| match item {
            arc_cad::Item::Stroke(s) if s.ink == arc_cad::Ink::Outline => Some(&s.path),
            _ => None,
        })
        .collect();
    let (min_x, max_x, min_y, max_y) = outlines
        .iter()
        .flat_map(|path| match path {
            arc_cad::Path2::Line(a, b) => vec![*a, *b],
            arc_cad::Path2::Poly(pts) => pts.clone(),
            arc_cad::Path2::Arc { center, radius, .. } => vec![
                center.shift(-*radius, -*radius),
                center.shift(*radius, *radius),
            ],
            arc_cad::Path2::Ellipse { .. } | arc_cad::Path2::Bend(_) => {
                vec![path.at(0.0), path.at(0.5), path.at(1.0)]
            }
        })
        .fold(
            (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
            |(lx, hx, ly, hy), p| (lx.min(p.x), hx.max(p.x), ly.min(p.y), hy.max(p.y)),
        );
    let (cx, cy) = (f64::midpoint(min_x, max_x), f64::midpoint(min_y, max_y));
    let scale = sheet.scale;
    assert!(
        hatch_filled(&loops, arc_cad::P2::new(14.0f64.mul_add(scale, cx), cy)),
        "expected right-half cap wall hatched"
    );
    assert!(
        !hatch_filled(&loops, arc_cad::P2::new(3.0f64.mul_add(scale, cx), cy)),
        "expected right-half cap bore unhatched"
    );
    assert!(
        !hatch_filled(&loops, arc_cad::P2::new(14.0f64.mul_add(-scale, cx), cy)),
        "expected left half unhatched"
    );
}

fn keyed(name: &str, next: &str) -> (Vec<String>, usize) {
    let text = format!(
        "arc 0.1.0\n\nuse std/key\n\npart {name} {{\n  cad = {{ views = [\"front\"], whole = true, kind = \"turned\", marks = [{{ tolerance = \"symmetry\", value = 0.02 mm, to = \"A\", face = \"next.pocket.side1\" }}, {{ datum = \"A\", face = \"one.side\" }}] }}\n  one = cylinder {{ d = 40 mm, length = 60 mm }}\n  two = cylinder {{ d = {next}, length = 60 mm }}\n  join two on one.end\n  slot = keyway {{ d = 40 mm, length = 40 mm }}\n  join slot in one.side {{ at = 10 mm, count = 2 }}\n  next = keyway {{ d = {next}, length = 40 mm, by = 40 mm }}\n  join next in two.side {{ at = 10 mm }}\n}}\n"
    );
    let (sheet, _) = compose_sheet(name, &text);
    let labels = sheet.items.iter().filter_map(|item| match item {
        arc_cad::Item::Dim(dim) => Some(dim.label.clone()),
        _ => None,
    });
    let labels: Vec<String> = labels.collect();
    let wide = labels
        .iter()
        .filter(|text| text.starts_with("12 N9"))
        .count();
    (labels, wide)
}

#[test]
fn every_section_carries_the_width_and_depth_of_its_own_slot() {
    let (labels, wide) = keyed("stepped", "30 mm");
    assert_eq!(wide, 2, "{labels:?}");
    let (labels, wide) = keyed("level", "40 mm");
    assert_eq!(wide, 2, "{labels:?}");
    for depth in ["30", "35"] {
        assert!(
            labels.iter().any(|text| text.starts_with(depth)),
            "{depth}: {labels:?}"
        );
    }
}
