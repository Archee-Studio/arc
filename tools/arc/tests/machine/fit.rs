use std::f64::consts::FRAC_PI_4;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(args: &[&str]) -> (bool, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let text = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(text).unwrap())
}

fn written(name: &str, uses: &str, body: &str) -> String {
    let path: PathBuf = crate::place::own(module_path!()).join(format!("fit_{name}.arcl"));
    let shelf: String = uses
        .split_whitespace()
        .map(|file| format!("use std/{file}\n"))
        .collect();
    fs::write(&path, format!("arc 0.1.0\n\n{shelf}\n{body}\n")).unwrap();
    path.to_str().unwrap().to_owned()
}

fn verified(name: &str, uses: &str, body: &str) -> (bool, String) {
    run(&["verify", &written(name, uses, body)])
}

fn value(file: &str, path: &str, name: &str) -> f64 {
    let (pass, text) = run(&["read", file, &format!("{path}.{name}"), "--json"]);
    assert!(pass, "{text}");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    rows[0]["value"].as_f64().unwrap()
}

#[test]
fn small_fasteners_agree_with_the_thread_and_the_hexagon_worked_by_hand() {
    let rows = [
        ("M2", 2.0, 0.4, 4.0, 1.6),
        ("M2.5", 2.5, 0.45, 5.0, 2.0),
        ("M3", 3.0, 0.5, 5.5, 2.4),
        ("M4", 4.0, 0.7, 7.0, 3.2),
    ];
    for (size, d, pitch, across, high) in rows {
        let name = size.replace('.', "_").to_lowercase();
        let body = format!(
            "part fit_{name} {{\n  nut = nut {{ size = \"{size}\" }}\n  screw = bolt {{ size = \"{size}\", length = 12 mm }}\n  join nut on screw {{ at = 8 mm }}\n}}"
        );
        let file = written(&name, "bolt", &body);
        let (pass, text) = run(&["verify", &file]);
        assert!(pass, "{text}");
        let minor = value(&file, &format!("fit_{name}.screw"), "minor_d");
        let wanted = 1.082_532_f64.mul_add(-pitch, d);
        assert!((minor - wanted).abs() < 6e-4, "{size}: {minor} {wanted}");
        let hexagon = 0.75_f64.sqrt() * across * across;
        let wanted = (hexagon - FRAC_PI_4 * d * d) * high / 1000.0;
        let found = value(&file, &format!("fit_{name}.nut"), "volume");
        assert!(
            (found / wanted - 1.0).abs() < 2e-3,
            "{size}: {found} {wanted}"
        );
    }
}

#[test]
fn every_fastener_family_has_the_small_sizes() {
    for size in ["M2", "M2.5", "M3", "M4"] {
        let long = "length = 10 mm";
        let mut calls = vec![
            format!("washer {{ size = \"{size}\" }}"),
            format!("spring_washer {{ size = \"{size}\" }}"),
        ];
        for part in [
            "stud",
            "socket_screw",
            "countersunk_screw",
            "cheese_screw",
            "grub_screw",
        ] {
            calls.push(format!("{part} {{ size = \"{size}\", {long} }}"));
        }
        if size.len() == 2 && size != "M2" {
            calls.push(format!(
                "countersunk_socket_screw {{ size = \"{size}\", {long} }}"
            ));
        }
        for (index, call) in calls.iter().enumerate() {
            let name = format!("family{index}_{}", size.replace('.', "_").to_lowercase());
            let body = format!("part fit_{name} {{\n  a = {call}\n}}");
            let (pass, text) = verified(&name, "bolt screw", &body);
            assert!(pass, "{call}\n{text}");
        }
        let body = format!(
            "part tapped {{\n  body = block {{ length = 20 mm, width = 20 mm, height = 20 mm }}\n  a = tapped_hole {{ size = \"{size}\", thread = 8 mm }}\n  b = tapped_through_hole {{ size = \"{size}\", depth = 20 mm }}\n  join a in body.end {{ at = 5 mm }}\n  join b in body.end {{ at = -5 mm }}\n}}"
        );
        let (pass, text) = verified(&format!("tap_{}", size.replace('.', "_")), "screw", &body);
        assert!(pass, "{text}");
    }
}

fn tapped(drill: &str, screw: &str, deep: &str) -> String {
    format!(
        "part PART {{\n  plate = slab {{}}\n  pin = socket_screw {{ size = \"{screw}\", length = 10 mm }}\n  join pin.shank.start in plate.body.start {{ lift = {deep} }}\n}}\n\npart slab {{\n  body = block {{ length = 20 mm, width = 20 mm, height = 20 mm }}\n  bore = {drill}\n  join bore in body.start\n}}"
    )
}

#[test]
fn a_screw_shares_only_the_thread_ring_with_its_own_hole() {
    let plain = |d: &str| format!("cylinder {{ d = {d} mm, length = 15 mm, cut = true }}");
    let hint = |size: &str| {
        format!(
            "cylinder {{ d = 2.5 mm, length = 15 mm, cut = true, cad = {{ thread = {{ {size} }} }} }}"
        )
    };
    let full = "size = \"M3\"";
    let short = "size = \"M3\", length = 6 mm";
    let fine = "size = \"M3\", pitch = 0.35 mm";
    let ready = "tapped_hole { size = \"M3\", thread = 12 mm }";
    let shallow = "tapped_hole { size = \"M3\", thread = 6 mm, depth = 14 mm }";
    let rows = [
        ("drill", plain("2.5"), "M3", "0 mm", true),
        ("hint", hint(full), "M3", "0 mm", true),
        ("shoulder", hint(full), "M3", "-1 mm", false),
        ("short_in", hint(short), "M3", "4 mm", true),
        ("ready", ready.to_owned(), "M3", "0 mm", true),
        ("small", plain("2.5"), "M4", "0 mm", false),
        ("tight", plain("2.4"), "M3", "0 mm", false),
        ("between", plain("2.8"), "M3", "0 mm", false),
        ("short", hint(short), "M3", "0 mm", false),
        ("fine", hint(fine), "M3", "0 mm", false),
        ("shallow", shallow.to_owned(), "M3", "0 mm", false),
    ];
    for (name, drill, screw, deep, good) in rows {
        let body = tapped(&drill, screw, deep).replace("PART", &format!("fit_ring_{name}"));
        let (pass, text) = verified(&format!("ring_{name}"), "screw", &body);
        assert_eq!(pass, good, "{name}\n{text}");
        assert_eq!(
            text.contains("are in the same place"),
            !good,
            "{name}\n{text}"
        );
    }
    let body = tapped(&plain("2.5"), "M3", "0 mm")
        .replace("PART", "fit_ring_off")
        .replace("lift = 0 mm", "at = 0.2 mm");
    let (pass, text) = verified("ring_off", "screw", &body);
    assert!(!pass, "{text}");
}

#[test]
fn a_hole_breaks_out_only_when_it_is_said_to_be_open() {
    let side = "outline = [[-30 mm, -30 mm], [30 mm, -30 mm], [30 mm, 30 mm], [-30 mm, 30 mm]]";
    let rows = [
        ("middle", "at = 10 mm, across = 30 mm", true, ""),
        ("corner", "at = 10 mm", false, "breaks out of"),
        (
            "beyond",
            "at = 10 mm, across = -2 mm",
            false,
            "breaks out of",
        ),
        ("open", "at = 10 mm, open = true", true, ""),
        (
            "half",
            "at = 0 mm, across = 30 mm",
            true,
            "half of this hole is outside",
        ),
        (
            "thin",
            "at = 4.05 mm, across = 30 mm",
            true,
            "0.05 mm of wall",
        ),
        ("wall", "at = 6 mm, across = 30 mm", true, ""),
    ];
    for (name, place, holds, told) in rows {
        let body = format!(
            "part fit_rim_{name} {{\n  body = extrude {{ length = 20 mm, {side} }}\n  h = hole {{ d = 8 mm, depth = 12 mm }}\n  join h in body.side1 {{ {place} }}\n}}"
        );
        let (pass, text) = verified(&format!("rim_{name}"), "hole", &body);
        assert_eq!(pass, holds, "{name}\n{text}");
        assert!(text.contains(told), "{name}\n{text}");
        let quiet = ["breaks out of", "outside its part", "of wall is left"]
            .iter()
            .all(|words| !text.contains(words));
        assert_eq!(quiet, told.is_empty(), "{name}\n{text}");
        assert!(holds || text.contains("open = true"), "{name}\n{text}");
    }
}

#[test]
fn a_hole_much_deeper_than_its_plate_is_noted() {
    for (depth, noted) in [("10 mm", false), ("11 mm", false), ("25 mm", true)] {
        let name = format!("deep_{}", depth.trim_end_matches(" mm"));
        let body = format!(
            "part fit_{name} {{\n  body = block {{ length = 60 mm, width = 40 mm, height = 10 mm }}\n  h = hole {{ d = 6 mm, depth = {depth} }}\n  join h in body.top {{ centred = true }}\n}}"
        );
        let (pass, text) = verified(&name, "hole", &body);
        assert!(pass, "{text}");
        assert_eq!(text.contains("deep in 10 mm of material"), noted, "{text}");
    }
}

#[test]
fn a_nut_needs_the_thread_of_a_bolt() {
    let rows = [
        ("whole", "M16", "60 mm", ""),
        ("short", "M16", "46 mm", "of the thread of"),
        ("free", "M16", "30 mm", "is on no thread"),
        ("other", "M14", "60 mm", "does not fit the thread of"),
    ];
    for (name, size, length, told) in rows {
        let body = format!(
            "part fit_nut_{name} {{\n  plate = block {{ length = 80 mm, width = 80 mm, height = 40 mm }}\n  h = hole {{ d = 17.5 mm, depth = 40 mm }}\n  join h in plate.top {{ centred = true }}\n  screw = bolt {{ size = \"M16\", length = {length} }}\n  join screw in plate.top {{ centred = true, lift = screw.table.head }}\n  lock = nut {{ size = \"{size}\" }}\n  join lock on plate.bottom {{ centred = true }}\n}}"
        );
        let (pass, text) = verified(&format!("nut_{name}"), "hole bolt", &body);
        assert_eq!(pass, told.is_empty(), "{name}\n{text}");
        assert!(text.contains(told), "{name}\n{text}");
    }
}

#[test]
fn a_bearing_fits_the_shaft_it_sits_on() {
    for (name, seat, loose) in [("snug", "50 mm", false), ("loose", "49 mm", true)] {
        let body = format!(
            "part fit_seat_{name} {{\n  shaft = cylinder {{ d = {seat}, length = 60 mm }}\n  ball = bearing {{ size = \"6210\" }}\n  join ball on shaft {{ at = 10 mm }}\n}}"
        );
        let (_, text) = verified(&format!("seat_{name}"), "bearing", &body);
        assert_eq!(text.contains("is loose on"), loose, "{name}\n{text}");
    }
}

#[test]
fn a_solid_sunk_right_through_its_host_is_noted() {
    let rows = [
        ("through", "in col.side { at = 50 mm }", true),
        ("outside", "on col.side { at = 50 mm }", false),
        ("head", "in col.side { at = 50 mm, lift = 55 mm }", false),
    ];
    for (name, place, noted) in rows {
        let body = format!(
            "part fit_sunk_{name} {{\n  col = cylinder {{ d = 40 mm, length = 100 mm }}\n  leg = cylinder {{ d = 10 mm, length = 60 mm }}\n  join leg {place}\n}}"
        );
        let (pass, text) = verified(&format!("sunk_{name}"), "", &body);
        assert!(pass, "{text}");
        assert_eq!(text.contains("right through"), noted, "{name}\n{text}");
        assert!(!noted || text.contains("fit_sunk_through.arcl:6"), "{text}");
    }
}

#[test]
fn a_chamfer_widens_a_round_cut() {
    let body = "part fit_mouth {\n  body = block { length = 20 mm, width = 20 mm, height = 20 mm }\n  bore = cylinder { d = 6 mm, length = 20 mm, cut = true, start_chamfer = 1 mm, end_chamfer = 1 mm }\n  join bore in body.start\n}";
    let file = written("mouth", "", body);
    let straight = 9.0 * 20.0;
    let mouth = (16.0 + 12.0 + 9.0) / 3.0 - 9.0;
    let wanted = std::f64::consts::PI.mul_add(-2.0_f64.mul_add(mouth, straight), 8000.0) / 1000.0;
    let found = value(&file, "fit_mouth", "volume");
    assert!((found / wanted - 1.0).abs() < 1e-4, "{found} {wanted}");
}

#[test]
fn a_folder_says_the_same_notes_as_its_files() {
    let folder = crate::place::own(module_path!()).join("fit_folder");
    fs::create_dir_all(&folder).unwrap();
    let text = "arc 0.1.0\n\nuse std/hole\n\npart plate {\n  body = extrude { length = 20 mm, outline = [[0 mm, 0 mm], [60 mm, 0 mm], [60 mm, 60 mm], [0 mm, 60 mm]] }\n  h = hole { d = 8 mm, depth = 12 mm }\n  join h in body.side1 { at = 10 mm }\n}\n";
    fs::write(folder.join("plate.arcl"), text).unwrap();
    let (pass, said) = run(&["verify", folder.to_str().unwrap()]);
    assert!(!pass, "{said}");
    assert!(said.contains("breaks out of"), "{said}");
}

fn spots(name: &str, place: &str) -> Vec<[f64; 2]> {
    let body = format!(
        "part fit_{name} {{\n  body = extrude {{ length = 8 mm, outline = [[-90 mm, -90 mm], [90 mm, -90 mm], [90 mm, 90 mm], [-90 mm, 90 mm]] }}\n  h = cylinder {{ d = 6 mm, length = 8 mm, cut = true }}\n  join h in body.end {place}\n}}"
    );
    let (pass, text) = run(&["verify", &written(name, "", &body), "--json"]);
    assert!(pass, "{text}");
    let seen: serde_json::Value = serde_json::from_str(&text).unwrap();
    let poses = &seen["design"]["root"]["nodes"][1]["poses"];
    let poses = poses.as_array().unwrap().iter();
    poses
        .map(|pose| ["y", "z"].map(|way| pose["at"][way].as_f64().unwrap()))
        .collect()
}

fn same(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    a.len() == b.len()
        && a.iter()
            .flatten()
            .zip(b.iter().flatten())
            .all(|(a, b)| (a - b).abs() < 1e-9)
}

#[test]
fn a_ring_has_one_zero_and_turns_about_its_centre() {
    let plain = spots("ring_plain", "{ across = 20 mm, count = 5 }");
    let zero = spots("ring_zero", "{ across = 20 mm, around = 0 deg, count = 5 }");
    assert!(same(&plain, &zero), "{plain:?} {zero:?}");
    let moved = spots(
        "ring_moved",
        "{ centre = [30 mm, -40 mm], across = 20 mm, count = 5 }",
    );
    let first = moved[0];
    let alone = spots("ring_alone", "{ at = 30 mm, across = -20 mm }");
    assert!(same(&[first], &alone), "{moved:?} {alone:?}");
    let shift = [first[0] - plain[0][0], first[1] - plain[0][1]];
    let back: Vec<[f64; 2]> = moved
        .iter()
        .map(|[y, z]| [y - shift[0], z - shift[1]])
        .collect();
    assert!(same(&back, &plain), "{back:?} {plain:?}");
}

#[test]
fn the_free_shaft_of_a_motor_is_no_loose_screw() {
    for frame in ["56", "90L", "200L"] {
        let body = format!(
            "part stand {{\n  drive = foot_motor {{ frame = \"{frame}\" }}\n  plate = block {{ length = 600 mm, width = 500 mm, height = 12 mm }}\n  join plate on drive.feet {{ around = 180 deg, lift = -(plate.height + drive.feet.height) / 2 }}\n}}"
        );
        let (pass, text) = verified(&format!("motor_{frame}"), "motor", &body);
        assert!(pass, "{frame}\n{text}");
        assert!(!text.contains("rests on nothing"), "{frame}\n{text}");
    }
}

#[test]
fn a_screw_beside_its_hole_is_a_fault() {
    let plates = "part slab {\n  body = block { length = 20 mm, width = 60 mm, height = 60 mm }\n  h = tapped_through_hole { size = \"M8\", depth = 20 mm }\n  join h in body.end\n}\n\n";
    let rows = [
        (
            "sunk",
            "join screw in base.body.end { lift = screw.head }",
            true,
            "",
        ),
        (
            "upright",
            "join screw.cap on base.body.end",
            false,
            "goes through nothing",
        ),
        (
            "apart",
            "join screw on base.body.end { lift = 30 mm }",
            true,
            "touches nothing",
        ),
        (
            "proud",
            "join screw in base.body.end { lift = screw.head + 5 mm }",
            true,
            "rests on nothing",
        ),
    ];
    for (name, join, good, said) in rows {
        let body = format!(
            "{plates}part fit_screw_{name} {{\n  base = slab {{}}\n  screw = socket_screw {{ size = \"M8\", length = 16 mm }}\n  {join}\n}}"
        );
        let (pass, text) = verified(&format!("screw_{name}"), "screw", &body);
        assert_eq!(pass, good, "{name}\n{text}");
        assert!(text.contains(said), "{name}\n{text}");
        assert!(name != "sunk" || !text.contains("note:"), "{text}");
    }
}

fn classes(node: &arc::Node, out: &mut Vec<(String, String)>) {
    for fact in &node.facts {
        if let arc::Value::Number(arc::Quantity {
            base,
            fit: Some(fit),
            ..
        }) = &fact.value
        {
            let size = format!("{base:.3}");
            out.extend(fit.split('/').map(|class| (size.clone(), class.to_owned())));
        }
    }
    node.nodes.iter().for_each(|inner| classes(inner, out));
}

#[test]
fn every_fit_class_on_an_assembly_is_one_the_design_gives() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/parts");
    let record = arc::Record::read(&folder).unwrap();
    let design = record.design("gearbox.arcl", None).unwrap();
    let mut given = Vec::new();
    classes(&design.root, &mut given);
    let made = record.draw("gearbox.arcl", None, arc::Form::Svg).unwrap();
    let mut seen = 0;
    for item in &made.sheet.items {
        let arc_cad::Item::Dim(dim) = item else {
            continue;
        };
        let Some(rest) = dim.label.strip_prefix('\u{2300}') else {
            continue;
        };
        let Some((size, fit)) = rest.split_once(' ') else {
            continue;
        };
        let size = format!("{:.3}", size.replace(',', ".").parse::<f64>().unwrap());
        let class = |class: &&str| {
            class.starts_with(char::is_alphabetic) && class.ends_with(|c: char| c.is_ascii_digit())
        };
        for class in fit
            .split_whitespace()
            .next()
            .unwrap_or("")
            .split('/')
            .filter(class)
        {
            let pair = (size.clone(), class.to_owned());
            assert!(
                given.contains(&pair),
                "{}: {class} is not in the design",
                dim.label
            );
            seen += 1;
        }
    }
    assert!(seen > 5, "{seen}");
}
