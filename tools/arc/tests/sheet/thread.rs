use arc::{Drawn, Form, Record};

fn drawn(name: &str, text: &str, form: Form) -> Drawn {
    let folder = crate::place::own(module_path!()).join(format!("thread_{name}"));
    std::fs::create_dir_all(&folder).unwrap();
    let file = format!("{name}.arcl");
    std::fs::write(folder.join(&file), format!("arc 0.1.0\n\n{text}")).unwrap();
    let record = Record::read(&folder).unwrap();
    record.draw(&file, None, form).unwrap()
}

fn lines(bytes: &[u8], layer: &str, kind: &str) -> Vec<Vec<(String, f64)>> {
    let text = std::str::from_utf8(bytes).unwrap();
    let text: Vec<&str> = text.lines().map(str::trim).collect();
    let pairs = text.as_chunks::<2>().0;
    pairs
        .split(|pair| pair[0] == "0")
        .zip(pairs.iter().filter(|pair| pair[0] == "0"))
        .map(|(_, head)| head)
        .zip(pairs.split(|pair| pair[0] == "0").skip(1))
        .filter(|(head, body)| {
            head[1] == kind && body.iter().any(|pair| pair[0] == "8" && pair[1] == layer)
        })
        .map(|(_, body)| {
            let numbers = body.iter();
            numbers
                .filter_map(|pair| Some((pair[0].to_owned(), pair[1].parse().ok()?)))
                .collect()
        })
        .collect()
}

fn value(entity: &[(String, f64)], code: &str) -> f64 {
    entity.iter().find(|(known, _)| known == code).unwrap().1
}

const TAP: &str = "part tap {\n  body = cylinder { d = 60 mm, length = 30 mm }\n  bore = cylinder { d = 10 mm, length = 20 mm, cut = true, cad = { thread = { size = \"M10\", length = 15 mm } } }\n  join bore in body.start\n  cad = { views = [\"section\", \"left\"] }\n}\n";

#[test]
fn a_blind_thread_has_a_thin_major_line_a_drill_point_and_a_call_out() {
    let made = drawn("tap", TAP, Form::Dxf);
    assert_eq!(made.notes, []);
    let thin = lines(&made.bytes, "THIN", "LINE");
    assert_eq!(thin.len(), 2);
    for line in &thin {
        assert!(((value(line, "11") - value(line, "10")).abs() - 15.0).abs() < 1e-3);
    }
    let gap = (value(&thin[0], "20") - value(&thin[1], "20")).abs();
    assert!((gap - 10.0).abs() < 1e-3, "{gap}");
    let rings = lines(&made.bytes, "THIN", "ARC");
    assert_eq!(rings.len(), 1);
    assert!((value(&rings[0], "40") - 5.0).abs() < 1e-6);
    let sweep = (value(&rings[0], "51") - value(&rings[0], "50")).rem_euclid(360.0);
    assert!((sweep - 270.0).abs() < 1e-3);
    let bore = lines(&made.bytes, "OUTLINE", "CIRCLE");
    let minor = (10.0 - 1.082_531_755 * 1.5) / 2.0;
    assert!(
        bore.iter()
            .any(|ring| (value(ring, "40") - minor).abs() < 1e-6)
    );
    let deep = minor / 60.0_f64.to_radians().tan();
    let slope = lines(&made.bytes, "OUTLINE", "LINE");
    assert!(slope.iter().any(|line| {
        let along = (value(line, "11") - value(line, "10")).abs();
        let up = (value(line, "21") - value(line, "20")).abs();
        (along - deep).abs() < 1e-3 && (up - minor).abs() < 1e-3
    }));
    let svg = String::from_utf8(drawn("tap", TAP, Form::Svg).bytes).unwrap();
    assert!(svg.contains(">M10-15/\u{2300}8.5x20</text>"));
}

#[test]
fn a_thread_is_written_with_its_class_hand_starts_and_depth() {
    let sheet = |name: &str, thread: &str| {
        let hint = "{ size = \"M10\", length = 15 mm }";
        let text = TAP.replace(hint, thread);
        drawn(
            name,
            &text.replace("part tap", &format!("part {name}")),
            Form::Svg,
        )
    };
    for (name, thread, wanted) in [
        (
            "fine",
            "{ size = \"M10\", pitch = 1 mm, class = \"6H\", hand = \"left\", length = 15 mm }",
            "M10x1-6H-LH-15/\u{2300}9x20",
        ),
        (
            "starts",
            "{ size = \"M10\", pitch = 1 mm, starts = 2, length = 15 mm }",
            "M10xPh2P1-15/\u{2300}9x20",
        ),
        ("deep", "\"M10\"", "M10-20"),
    ] {
        let made = sheet(name, thread);
        assert_eq!(made.notes, [], "{name}");
        let svg = String::from_utf8(made.bytes).unwrap();
        assert!(svg.contains(&format!(">{wanted}</text>")), "{wanted}");
    }
    let made = sheet(
        "wrong_class",
        "{ size = \"M10\", class = \"6g\", length = 15 mm }",
    );
    assert!(made.notes[0].0.contains("6g is not a tolerance class"));
}

#[test]
fn a_thread_of_the_wrong_size_is_said_and_not_drawn() {
    let text = TAP.replace("M10", "M12");
    let made = drawn("wrong", &text.replace("part tap", "part wrong"), Form::Svg);
    assert_eq!(made.notes.len(), 1);
    assert!(made.notes[0].0.contains("M12 needs d = 12 mm here"));
}

#[test]
fn a_screw_in_its_hole_covers_the_thread_of_the_hole() {
    let text = "part joint {\n  plate = slab {}\n  pin = rod {}\n  join pin.body.start in plate.body.start\n  cad = { views = [\"section\", \"left\"] }\n}\n\npart rod {\n  body = cylinder { d = 12 mm, length = 15 mm, cad = { thread = \"M12\" } }\n  cad = { whole = true }\n}\n\npart slab {\n  body = cylinder { d = 70 mm, length = 40 mm }\n  tap = cylinder { d = 12 mm, length = 30 mm, cut = true, cad = { thread = \"M12\" } }\n  join tap in body.start\n}\n";
    let made = drawn("joint", text, Form::Dxf);
    assert_eq!(made.notes, []);
    let thin = lines(&made.bytes, "THIN", "LINE");
    let minor = 12.0 - 1.082_531_755 * 1.75;
    let mut found: Vec<(f64, f64)> = thin
        .iter()
        .map(|line| {
            let long = (value(line, "11") - value(line, "10")).abs();
            (long, value(line, "20"))
        })
        .collect();
    found.sort_by(|a, b| a.1.total_cmp(&b.1));
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(found.iter().all(|(long, _)| (long - 15.0).abs() < 1e-3));
    assert!((found[3].1 - found[0].1 - 12.0).abs() < 1e-3);
    assert!((found[2].1 - found[1].1 - minor).abs() < 1e-3);
    assert!(std::str::from_utf8(&made.bytes).unwrap().contains("HATCH"));
}

#[test]
fn a_trapezoidal_nut_on_its_screw_shows_the_root_of_each() {
    let text = "use std/lead\n\npart feed {\n  screw = lead_screw { size = \"Tr20x4\", length = 100 mm }\n  nut = lead_flange_nut { size = \"Tr20x4\" }\n  join nut on screw.body { at = 30 mm }\n  cad = { views = [\"front\"] }\n}\n";
    let made = drawn("feed", text, Form::Dxf);
    assert_eq!(made.notes, []);
    let thin = lines(&made.bytes, "THIN", "LINE");
    let heights: Vec<f64> = thin.iter().map(|line| value(line, "20")).collect();
    let high = heights.iter().copied().fold(f64::MIN, f64::max);
    let low = heights.iter().copied().fold(f64::MAX, f64::min);
    assert!((high - low - 15.5).abs() < 1e-3, "{heights:?}");
    let text = "use std/lead\n\npart nut {\n  body = lead_flange_nut { size = \"Tr20x4\" }\n  cad = { views = [\"left\"] }\n}\n";
    let nut = drawn("nut", text, Form::Dxf);
    let rings = lines(&nut.bytes, "OUTLINE", "CIRCLE");
    assert!(
        rings
            .iter()
            .any(|ring| (value(ring, "40") - 8.0).abs() < 1e-6)
    );
    assert!(std::str::from_utf8(&nut.bytes).unwrap().contains("Tr20x4"));
}

#[test]
fn hidden_blind_tapped_hole_behind_cover_keeps_entry_wall_and_cone() {
    let text = "use std/bolt\nuse std/screw\n\npart boss_part {\n  body = block { length = 60 mm, width = 60 mm, height = 60 mm }\n  m10 = tapped_hole { size = \"M10\", thread = 24 mm, depth = 29 mm, cad = { hidden = true } }\n  join m10 in body.front { centred = true }\n}\n\npart gasket {\n  body = block { length = 60 mm, width = 1.5 mm, height = 60 mm }\n  hole = cylinder { d = 11 mm, length = 1.5 mm, cut = true }\n  join hole in body.front { centred = true }\n}\n\npart cover {\n  body = block { length = 60 mm, width = 12 mm, height = 60 mm }\n  hole = cylinder { d = 11 mm, length = 12 mm, cut = true }\n  join hole in body.front { centred = true }\n}\n\npart rig {\n  boss = boss_part {}\n  shim = gasket {}\n  cap = cover {}\n  screw = bolt { size = \"M10\", length = 30 mm }\n  join shim on boss.body.front { centred = true }\n  join cap on shim.body.front { centred = true }\n  join screw in cap.body.front { centred = true, lift = screw.table.head }\n  cad = { views = [\"left\"], hidden = false, auto = false }\n}\n";
    let made = drawn("hidden_blind_m10", text, Form::Dxf);
    assert_eq!(made.notes, []);
    let hidden = lines(&made.bytes, "HIDDEN", "LINE");
    let outlines = lines(&made.bytes, "OUTLINE", "LINE");
    let entry_x = outlines
        .iter()
        .filter(|line| (value(line, "10") - value(line, "11")).abs() < 1e-3)
        .filter(|line| (value(line, "21") - value(line, "20")).abs() > 50.0)
        .map(|line| value(line, "10"))
        .max_by(f64::total_cmp)
        .map(|front| front - 13.5)
        .unwrap();
    let major_walls: Vec<_> = hidden
        .iter()
        .filter(|line| {
            (value(line, "21") - value(line, "20")).abs() < 1e-3
                && (value(line, "11") - value(line, "10")).abs() > 20.0
        })
        .collect();
    assert_eq!(major_walls.len(), 2, "{hidden:?}");
    for wall in &major_walls {
        let lo = value(wall, "10").min(value(wall, "11"));
        let hi = value(wall, "10").max(value(wall, "11"));
        assert!((hi - entry_x).abs() <= 0.1, "entry gap: {hi} vs {entry_x}");
        assert!((hi - lo - 24.0).abs() <= 0.1, "thread length: {lo}..{hi}");
    }
    let minor = (10.0 - 1.082_531_755 * 1.5) / 2.0;
    let cone_dx = minor / 60.0_f64.to_radians().tan();
    let cones: Vec<_> = hidden
        .iter()
        .filter(|line| {
            let dx = (value(line, "11") - value(line, "10")).abs();
            let dy = (value(line, "21") - value(line, "20")).abs();
            (dx - cone_dx).abs() <= 0.1 && (dy - minor).abs() <= 0.1
        })
        .collect();
    assert_eq!(cones.len(), 2, "{hidden:?}");
}

#[test]
fn sibling_cad_hidden_does_not_leak_unopted_tapped_hole_brackets() {
    let text = "use std/bolt\nuse std/hole\nuse std/screw\n\npart boss_part {\n  body = block { length = 60 mm, width = 60 mm, height = 60 mm }\n  m10 = tapped_hole { size = \"M10\", thread = 24 mm, depth = 29 mm }\n  join m10 in body.front { centred = true }\n  other = hole { d = 10 mm, depth = 15 mm, cad = { hidden = true } }\n  join other in body.bottom { left = 10 mm, centred = true }\n}\n\npart gasket {\n  body = block { length = 60 mm, width = 1.5 mm, height = 60 mm }\n  hole = cylinder { d = 11 mm, length = 1.5 mm, cut = true }\n  join hole in body.front { centred = true }\n}\n\npart cover {\n  body = block { length = 60 mm, width = 12 mm, height = 60 mm }\n  hole = cylinder { d = 11 mm, length = 12 mm, cut = true }\n  join hole in body.front { centred = true }\n}\n\npart rig {\n  boss = boss_part {}\n  shim = gasket {}\n  cap = cover {}\n  screw = bolt { size = \"M10\", length = 30 mm }\n  join shim on boss.body.front { centred = true }\n  join cap on shim.body.front { centred = true }\n  join screw in cap.body.front { centred = true, lift = screw.table.head }\n  cad = { views = [\"left\"], hidden = false, auto = false }\n}\n";
    let made = drawn("unopted_m10_no_leak", text, Form::Dxf);
    assert_eq!(made.notes, []);
    let hidden = lines(&made.bytes, "HIDDEN", "LINE");
    assert_eq!(hidden.len(), 3, "{hidden:?}");
}

#[test]
fn a_hole_tapped_by_a_cam_operation_is_called_out_with_its_thread() {
    let text = "part tapped {\n  body = block { length = 40 mm, width = 40 mm, height = 40 mm }\n  m10 = thread {}\n  join m10 in body.top { centred = true }\n  cad = { views = [\"section_front\", \"top\"] }\n}\n\npart thread {\n  bore = cylinder { d = 8.5 mm, length = 24 mm, cut = true }\n  cam = { form = \"blind\", operations = [{ kind = \"tap\", method = \"cut\", lead = \"C\", diameter = 10 mm, pitch = 1.5 mm, full_depth = 18 mm, source = \"threads/tap_drill#M10 x 1.5\" }] }\n}\n";
    let svg = String::from_utf8(drawn("camtap", text, Form::Svg).bytes).unwrap();
    assert!(svg.contains(">M10"), "no thread call-out");
}
