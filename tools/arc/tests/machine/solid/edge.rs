use std::f64::consts::PI;
use std::fs;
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

fn path(name: &str) -> String {
    let path = crate::place::own(module_path!()).join(name);
    path.to_str().unwrap().to_owned()
}

fn written(name: &str, body: &str) -> String {
    let path = path(&format!("{name}.arcl"));
    fs::write(&path, format!("arc 0.1.0\n\n{body}")).unwrap();
    path
}

fn part(name: &str, body: &str) -> String {
    written(name, &format!("part {name} {{\n  {body}\n}}\n"))
}

fn volume(file: &str) -> f64 {
    let (pass, text) = run(&["read", file, "--json", "--deep"]);
    assert!(pass, "{text}");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    let row = rows.iter().find(|row| row["name"] == "volume").unwrap();
    row["value"].as_f64().unwrap() * 1000.0
}

fn ring(r: f64, along: f64, deep: f64) -> f64 {
    let frustum = PI * along * (r * r + r * (r - deep) + (r - deep) * (r - deep)) / 3.0;
    PI * r * r * along - frustum
}

fn mouth(r: f64, along: f64, deep: f64) -> f64 {
    let frustum = PI * along * (r * r + r * (r + deep) + (r + deep) * (r + deep)) / 3.0;
    frustum - PI * r * r * along
}

fn near(name: &str, body: &str, wanted: f64) {
    let found = volume(&part(name, body));
    assert!(
        (found / wanted - 1.0).abs() < 2e-4,
        "{name} {found} {wanted}"
    );
}

#[test]
fn a_chamfer_takes_the_volume_of_its_two_sizes() {
    let slope = |angle: f64| angle.to_radians().tan();
    near(
        "edge_tube",
        "body = tube { d = 60 mm, bore = 30 mm, length = 50 mm, start_chamfer = [5 mm, 15 deg], end_chamfer = [4 mm, 2 mm], start_mouth = [2 mm, 30 deg], end_mouth = 1 mm }",
        PI * (900.0 - 225.0) * 50.0
            - ring(30.0, 5.0, 5.0 * slope(15.0))
            - ring(30.0, 4.0, 2.0)
            - mouth(15.0, 2.0, 2.0 * slope(30.0))
            - mouth(15.0, 1.0, 1.0),
    );
    near(
        "edge_weld",
        "body = block { length = 60 mm, width = 40 mm, height = 10 mm, chamfer = [8 mm, 30 deg], corners = [\"right top\"] }",
        24000.0 - 40.0 * 8.0 * 8.0 * slope(30.0) / 2.0,
    );
    near(
        "edge_all",
        "body = block { length = 60 mm, width = 40 mm, height = 10 mm, chamfer = [3 mm, 2 mm] }",
        24000.0 - 4.0 * 60.0 * 3.0,
    );
    near(
        "edge_cap",
        "body = block { length = 20 mm, width = 40 mm, height = 30 mm, start_chamfer = [3 mm, 2 mm] }",
        24000.0 - 3.0 * (1200.0 - (1200.0 + 36.0 * 26.0 + 4.0 * 38.0 * 28.0) / 6.0),
    );
    near(
        "edge_skew",
        "body = extrude { length = 10 mm, outline = [{ at = [0 mm, 0 mm], chamfer = [4 mm, 30 deg] }, [30 mm, 0 mm], [30 mm, 30 mm], [0 mm, 30 mm]] }",
        9000.0 - 10.0 * 4.0 * 4.0 * slope(30.0) / 2.0,
    );
    near(
        "edge_spin",
        "body = revolve { outline = [[0 mm, 0 mm], { at = [0 mm, 10 mm], chamfer = [2 mm, 30 deg] }, [30 mm, 10 mm], [30 mm, 0 mm]] }",
        PI * 3000.0 - ring(10.0, 2.0, 2.0 * slope(30.0)),
    );
}

#[test]
fn a_chamfer_that_is_none_says_how_to_write_one() {
    for (name, value) in [
        ("edge_steep", "[2 mm, 95 deg]"),
        ("edge_one", "[2 mm]"),
        ("edge_less", "[2 mm, -1 mm]"),
    ] {
        let body = format!("body = cylinder {{ d = 20 mm, length = 9 mm, end_chamfer = {value} }}");
        let (pass, text) = run(&["verify", &part(name, &body)]);
        assert!(!pass && text.contains("[3 mm, 15 deg]"), "{text}");
    }
}

#[test]
fn the_sheet_writes_each_chamfer_once() {
    let file = part(
        "edge_sheet",
        "cad = { views = [\"section\"], edges = [-0.3 mm, 0.3 mm] }\n  body = tube { d = 60 mm, bore = 30 mm, length = 50 mm, start_chamfer = [5 mm, 15 deg], end_chamfer = [5 mm, 15 deg], start_mouth = [2 mm, 30 deg], end_mouth = 1 mm }",
    );
    let out = path("edge_sheet.dxf");
    let (pass, text) = run(&["render", &file, "-o", &out]);
    assert!(pass, "{text}");
    let sheet = fs::read_to_string(&out).unwrap();
    for wanted in [
        "2x 5 x 15%%d",
        "2 x 30%%d",
        "1 x 45%%d",
        "Edges ISO 13715: outer -0.3, inner +0.3",
    ] {
        assert!(sheet.contains(wanted), "{wanted}");
    }
}

#[test]
fn chamfers_come_back_from_a_drawing() {
    let file = part(
        "edge_back",
        "cad = { views = [\"section\"] }\n  body = cylinder { d = 60 mm, length = 50 mm, start_chamfer = [5 mm, 15 deg], end_chamfer = 2 mm }\n  bore = cylinder { d = 30 mm, length = 50 mm, start_chamfer = [2 mm, 30 deg], end_chamfer = 1 mm, cut = true }\n  join bore on body",
    );
    let (sheet, back) = (path("edge_back.dxf"), path("edge_read.arcl"));
    let (pass, text) = run(&["render", &file, "-o", &sheet]);
    assert!(pass, "{text}");
    let (pass, text) = run(&["read", &sheet, "-o", &back]);
    assert!(pass, "{text}");
    let found = fs::read_to_string(&back).unwrap();
    for wanted in [
        "start_chamfer = [5 mm, 15 deg]",
        "end_chamfer = 2 mm",
        "start_chamfer = [2 mm, 30 deg]",
        "end_chamfer = 1 mm",
    ] {
        assert!(found.contains(wanted), "{found}");
    }
    assert!((volume(&file) - volume(&back)).abs() < 0.5);
}

#[test]
fn edge_mistakes_are_noted_where_they_are() {
    let shaft = "use std/bearing\nuse std/seal\nuse std/key\n\npart shaft {\n  seat = cylinder { d = 30 mm p6, length = 40 mm, end_fillet = FILLET }\n  collar = cylinder { d = 46 mm, length = 12 mm }\n  step = cylinder { d = 42 mm, length = 20 mm, end_chamfer = STEP }\n  nose = cylinder { d = 34 mm, length = 60 mm, end_chamfer = [8 mm, 15 deg] }\n  join seat, collar, step, nose\n  slot = keyway { d = 34 mm, length = 20 mm }\n  join slot in nose.side { at = SLOT }\n  lead = cone { d = LEAD, d_end = 30 mm, length = 1 mm }\n  join seat.start on lead.end\n}\n\npart press {\n  rod = shaft {}\n  brg = bearing { size = \"6206\" }\n  join brg on rod.seat { at = 24 mm }\n  lip = seal { d = 34 mm, outside = 50 mm, width = 7 mm }\n  join lip on rod.nose { at = LIP }\n}\n";
    let filled = |name: &str, values: [&str; 5]| {
        let names = ["FILLET", "STEP", "SLOT", "LEAD", "LIP"];
        let pairs = names.into_iter().zip(values);
        let text = pairs.fold(shaft.to_owned(), |text, (name, value)| {
            text.replace(name, value)
        });
        run(&["verify", &written(name, &text)]).1
    };
    let wrong = filled("press", ["2.5 mm", "6 mm", "35 mm", "30 mm", "50 mm"]);
    for wanted in [
        "rides on the fillet",
        "more than the step",
        "a slot starts inside",
        "runs on the chamfer",
    ] {
        assert!(wrong.contains(wanted), "{wanted}\n{wrong}");
    }
    let right = filled("press", ["1 mm", "2 mm", "10 mm", "28 mm", "10 mm"]);
    for word in [
        "rides on",
        "more than the step",
        "a slot starts",
        "on the chamfer",
        "sharp",
    ] {
        assert!(!right.contains(word), "{word}\n{right}");
    }
    let (_, text) = run(&[
        "verify",
        &part(
            "edge_pin",
            "body = cylinder { d = 10 mm p6, length = 30 mm }",
        ),
    ]);
    assert!(text.contains("sharp end"), "{text}");
    let (_, text) = run(&[
        "verify",
        &part(
            "edge_hub",
            "body = tube { d = 60 mm, bore = 30 mm P7, length = 30 mm }",
        ),
    ]);
    assert!(text.contains("sharp mouth"), "{text}");
}

#[test]
fn an_undercut_stands_at_its_shoulder_and_is_marked() {
    let shaft = |name: &str, join: &str| {
        written(
            name,
            &format!(
                "use std/undercut\n\npart {name} {{\n  cad = {{ views = [\"section\"] }}\n  seat = cylinder {{ d = 30 mm, length = 40 mm }}\n  collar = cylinder {{ d = 42 mm, length = 12 mm }}\n  join seat, collar\n  relief = undercut {{ d = seat.d }}\n  join {join} on collar.start\n}}\n"
            ),
        )
    };
    let good = shaft("edge_relief", "relief.runout");
    let (pass, text) = run(&["verify", &good]);
    assert!(pass && !text.contains("note:"), "{text}");
    let out = path("edge_relief.dxf");
    assert!(run(&["render", &good, "-o", &out]).0);
    let sheet = fs::read_to_string(&out).unwrap();
    assert!(sheet.contains("DIN 509 - F 0.6 x 0.3"));
    let (_, text) = run(&["verify", &shaft("edge_loose", "relief")]);
    assert!(text.contains("does not start at a shoulder"), "{text}");
}

#[test]
fn equal_undercuts_are_marked_once_with_their_count() {
    let shaft = written(
        "edge_reliefs",
        "use std/undercut\n\npart edge_reliefs {\n  cad = { views = [\"section\"] }\n  seat = cylinder { d = 30 mm, length = 40 mm }\n  collar = cylinder { d = 42 mm, length = 12 mm }\n  tail = cylinder { d = 30 mm, length = 40 mm }\n  join seat, collar, tail\n  near = undercut { d = seat.d }\n  far = undercut { d = tail.d }\n  join near.runout on collar.start\n  join far.runout on collar.end\n}\n",
    );
    let out = path("edge_reliefs.dxf");
    let (pass, text) = run(&["render", &shaft, "-o", &out]);
    assert!(pass, "{text}");
    let sheet = fs::read_to_string(&out).unwrap();
    let written = sheet.matches("DIN 509 - F 0.6 x 0.3").count();
    let counted = sheet.matches("2x DIN 509 - F 0.6 x 0.3").count();
    assert!(written > 0 && counted == written, "{counted} of {written}");
}

#[test]
fn a_worked_out_empty_list_rounds_nothing() {
    let body = |edges: &str| {
        format!(
            "body = block {{ length = 40 mm, width = 30 mm, height = 20 mm }}\n  rounds = fillet {{ r = 3 mm{edges} }}"
        )
    };
    let (fine, text) = run(&[
        "verify",
        &part(
            "edge_none",
            &body(", edges = if(1 > 2, [\"body vertical outer\"], [])"),
        ),
    ]);
    assert!(fine, "{text}");
    let (fine, text) = run(&["verify", &part("edge_unsaid", &body(""))]);
    assert!(!fine, "{text}");
}

#[test]
fn a_boss_flush_with_a_round_side_exports_to_step() {
    let boss = |d: f64| {
        format!(
            "let high = {d} mm / 2\n  let low = 0.55 * high\n  let a = 17 deg\n  body = cylinder {{ d = {d} mm, length = 40 mm }}\n  jaw = extrude {{\n    outline = [\n      [-low * sin(a), low * cos(a)], [0 mm, low / cos(a), low], [low * sin(a), low * cos(a)],\n      [high * sin(a), high * cos(a)], [0 mm, high / cos(a), high], [-high * sin(a), high * cos(a)]\n    ]\n    length = 19 mm\n  }}\n  join jaw on body {{ at = 40 mm }}"
        )
    };
    for (index, d) in [27.2, 35.1, 44.5, 53.8, 64.5, 84.1, 95.3, 114.3]
        .iter()
        .enumerate()
    {
        let file = part(&format!("flush{index}"), &boss(*d));
        let step = path(&format!("flush{index}.step"));
        let (pass, text) = run(&["render", &file, "--to", "step", "-o", &step]);
        assert!(pass, "{d}\n{text}");
        let made = fs::read_to_string(&step).unwrap();
        assert_eq!(made.matches("MANIFOLD_SOLID_BREP").count(), 1, "{d}");
        assert_eq!(made.matches("CLOSED_SHELL").count(), 1, "{d}");
    }
}
