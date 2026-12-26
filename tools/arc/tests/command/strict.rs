use std::fs;
use std::process::Command;

fn verify(name: &str, body: &str) -> (bool, String) {
    let path = crate::place::own(module_path!()).join(format!("{name}.arcl"));
    fs::write(&path, format!("arc 0.1.0\n\npart {name} {{\n{body}\n}}\n")).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .arg("verify")
        .arg(&path)
        .output()
        .unwrap();
    let text = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(text).unwrap())
}

fn holds(name: &str, body: &str) -> String {
    let (pass, text) = verify(name, body);
    assert!(pass || text.contains("strength not proven"), "{text}");
    text
}

#[test]
fn overlap_passes_teeth_and_press_fits_and_lists_the_rest_first() {
    let washer = "  near = taper_bearing { size = \"30212\" }
  washer = tab_washer { d = 56 mm }
  join washer on near.inner { at = -1.5 mm, overlap = [washer, near] }";
    let text = holds("hidden", washer);
    let first = text
        .lines()
        .find(|line| !line.starts_with("sums:") && !line.starts_with("  "))
        .unwrap();
    assert!(
        first.contains("only `overlap` lets hidden.near and hidden.washer share space, 0.1 mm"),
        "{text}"
    );
    assert!(
        text.contains("0 clashes and 1 more that `overlap` hides"),
        "{text}"
    );
    let (pass, text) = verify("shown", &washer.replace(", overlap = [washer, near]", ""));
    assert!(
        !pass && text.contains("fix: move or resize one\n"),
        "{text}"
    );

    let pair = |apart: &str, more: &str| {
        format!(
            "  pinion = gear {{ module = 8 mm, teeth = 19, width = 100 mm, bore = 85 mm, chamfer = 2 mm, material = \"40Cr\" }}
  wheel = gear {{ module = 8 mm, teeth = 91, width = 100 mm, bore = 100 mm }}
  join wheel on pinion {{ across = {apart}{more} }}"
        )
    };
    let meant = ", overlap = [pinion, wheel]";
    let text = holds("mesh", &pair("440 mm", meant));
    assert!(text.contains(" 0 clashes, "), "{text}");
    let (pass, text) = verify("bare", &pair("440 mm", ""));
    assert!(
        !pass && text.contains("`overlap = [a, b]`; else move"),
        "{text}"
    );
    let (_, text) = verify("close", &pair("410 mm", meant));
    assert!(text.contains("1 more that `overlap` hides"), "{text}");

    let press = |d: &str| {
        format!(
            "  shaft = pressed {{}}\n  hub = hub {{}}\n  join hub on shaft {{ at = 5 mm, overlap = true }}\n}}\n\npart pressed {{\n  body = cylinder {{ d = {d} mm, length = 60 mm }}\n}}\n\npart hub {{\n  body = tube {{ d = 80 mm, bore = 50 mm, length = 20 mm }}"
        )
    };
    assert!(!holds("tight", &press("50.08")).contains("hides"));
    assert!(holds("wedged", &press("50.4")).contains("1 more that `overlap` hides"));
}

#[test]
fn library_parts_need_no_use_and_made_parts_take_a_material() {
    let body = "  pinion = gear { module = 8 mm, teeth = 19, width = 100 mm, bore = 85 mm, chamfer = 2 mm, material = \"40Cr\" }
  pinion_slot = hub_keyway { d = 85 mm, length = 100 mm }
  join pinion_slot on pinion.rim
  rim = bronze_rim { module = 10 mm, teeth = 40, starts = 4, shift = 0.25, width = 80 mm, material = \"brass\" }
  join rim on pinion { at = 300 mm }
  check pinion.material == \"40Cr\" and rim.material == \"brass\"";
    holds("made", body);
    let (pass, text) = verify("typed", &body.replace("\"40Cr\" }", "40 mm }"));
    assert!(
        !pass && text.contains("`material` needs text, got length"),
        "{text}"
    );
    holds(
        "own",
        "  wheel = gear {}\n}\n\npart gear {\n  body = cylinder { d = 20 mm, length = 5 mm }",
    );
}

#[test]
fn a_row_may_leave_out_what_the_library_can_fill_in_and_the_problem_names_its_code() {
    let body = |two: &str| {
        format!(
            "  loads = shaft_loads {{ span = 345 mm, loads = [
    {{ n = 1, at = 75 mm, up = 2.51626 kN, side = 6.84915 kN, turn = 560.446 Nm }},
    {{ n = 2, {two}up = -6.55356 kN, side = -18.0241 kN }}
  ] }}
  cycle = load_cycle {{ power = 3, steps = [
    {{ n = 1, load = 8 kN, time = 28 s }},
    {{ n = 2, load = 5 kN, time = 20 s }},
  ] }}
  same = load_cycle {{ power = 3, steps = [
    {{ n = 1, load = 8 kN, time = 28 s, speed = 45 rpm }},
    {{ n = 2, load = 5 kN, time = 20 s, speed = 45 rpm }},
  ] }}
  check cycle.load == same.load
  check loads.moment > 0 Nm"
        )
    };
    let whole = body("at = 263 mm, ");
    holds("rows", &whole);
    let (pass, text) = verify("short", &body(""));
    assert!(
        !pass
            && text.contains("short.arcl:6:5 [E0306] item 2 of `loads` has no `at`")
            && text.contains("add at = ... to it; it has n, up, side"),
        "{text}"
    );
    let (pass, text) = verify("slip", &whole.replace("turn =", "trun ="));
    assert!(!pass && text.contains("did you mean `turn`?"), "{text}");
    let part = whole.replace("time = 20 s, speed = 45 rpm", "time = 20 s");
    let (pass, text) = verify("part", &part);
    assert!(
        !pass && text.contains("give every step with a load its speed"),
        "{text}"
    );
}

#[test]
fn a_plain_number_worked_out_is_an_angle_in_radians() {
    let body = |angle: &str| {
        format!(
            "  in chain_teeth = 11\n  sprocket_d = 31.75 mm / sin({angle})\n  check abs(sprocket_d - 112.696 mm) < 0.01 mm"
        )
    };
    holds("chain", &body("pi / chain_teeth"));
    holds("degrees", &body("180 deg / chain_teeth"));
    let (pass, text) = verify("bald", &body("20"));
    assert!(
        !pass && text.contains("write sin(20 deg) for degrees or sin(20 rad) for radians"),
        "{text}"
    );
}

#[test]
fn the_line_offered_for_a_join_is_the_line_that_works() {
    let body = |join: &str| {
        format!(
            "  in centre = 60 mm
  wall = block {{ length = 200 mm, width = 20 mm, height = 90 mm }}
  h = hole {{ d = 5 mm, depth = 20 mm }}
  join {join}
  box = box {{}}
  join box on wall {{ left = 300 mm, front = 0 mm, bottom = 0 mm }}
}}

part box {{
  body = block {{ length = 200 mm, width = 20 mm, height = 90 mm }}"
        )
    };
    for (index, join) in [
        "h in box.front { across = centre, lift = 0 mm }",
        "h in wall { left = 5 mm, at = [5 mm, 15 mm], across = 10 mm }",
        "h in wall.top { centred = true, around = 30 deg, count = 2, pitch = [20 mm, 0 mm] }",
        "h in wall.top { left = 10 mm, centre = [10 mm, 5 mm], count = 4 }",
        "h in wall.front { at = 5 mm, flip = true, left = 9 mm, top = 9 mm }",
    ]
    .iter()
    .enumerate()
    {
        let (pass, text) = verify(&format!("asked{index}"), &body(join));
        assert!(!pass, "{text}");
        let line = text.split("fix: write `join ").nth(1);
        let line = line.and_then(|rest| rest.split('`').next());
        holds(&format!("told{index}"), &body(line.expect(&text)));
    }
}

#[test]
fn every_bearing_size_in_the_table_stands_up() {
    let ball = ["6403", "6409", "6414", "6416"];
    let taper = [
        "30219", "30221", "30222", "30224", "30226", "30228", "30230",
    ];
    let balls = ball.map(|size| ("bearing", size));
    for (part, size) in balls
        .into_iter()
        .chain(taper.map(|size| ("taper_bearing", size)))
    {
        holds(
            &format!("size{size}"),
            &format!(
                "  body = {part} {{ size = \"{size}\" }}\n  rated = bearing_rating {{ size = \"{size}\" }}"
            ),
        );
    }
}
