use std::fs;
use std::process::Command;
use std::thread;

fn run(args: &[&str]) -> (bool, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let text = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(text).unwrap())
}

fn verify(name: &str, uses: &str, text: &str) -> (bool, String) {
    let path = crate::place::own(module_path!()).join(format!("{name}.arcl"));
    let shelf: String = uses
        .split(' ')
        .map(|file| format!("use std/{file}\n"))
        .collect();
    fs::write(&path, format!("arc 0.1.0\n\n{shelf}\n{text}")).unwrap();
    run(&["verify", path.to_str().unwrap()])
}

fn fits(name: &str, uses: &str, text: &str) {
    let (pass, said) = verify(name, uses, text);
    assert!(said.contains(" 0 clashes"), "{text}\n{said}");
    assert!(
        pass || said.contains("strength not proven"),
        "{text}\n{said}"
    );
}

fn fits_all(name: &str, cases: &[String]) {
    let part = cases.len().div_ceil(6).max(1);
    let failed: Vec<String> = thread::scope(|scope| {
        let runs: Vec<_> = cases
            .chunks(part)
            .enumerate()
            .map(|(at, some)| {
                scope.spawn(move || {
                    some.iter()
                        .enumerate()
                        .filter_map(|(nth, text)| {
                            let name = format!("{name}{at}x{nth}");
                            let (pass, said) = verify(&name, "casing gearbox", text);
                            let short = said.lines().take(5).collect::<Vec<_>>().join("\n");
                            let wrong = !said.contains(" 0 clashes")
                                || (!pass && !said.contains("strength not proven"));
                            wrong.then(|| format!("{text}{short}"))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        runs.into_iter()
            .flat_map(|run| run.join().unwrap())
            .collect()
    });
    assert!(
        failed.is_empty(),
        "{} of {}\n{}",
        failed.len(),
        cases.len(),
        failed.join("\n")
    );
}

fn housed(row: (u32, u32, &str, u32, bool), most: u32, shafts: usize) -> String {
    let (centre, outside, size, end_d, taper) = row;
    let room = centre * 7 / 10;
    let inside = room.min(most);
    let places: String = ["first", "second", "third"]
        .iter()
        .zip([0, centre, centre * 2])
        .take(shafts)
        .map(|(place, at)| {
            format!("{place} = {{ at = {at} mm, outside = {outside} mm, room = {room} mm }}, ")
        })
        .collect();
    format!(
        "part t {{
  size = casing_size {{ {places}inside = {inside} mm }}
  box = split_housing {{ size = size }}
  one = gear_shaft {{ housing = size, size = \"{size}\", taper = {taper}, hub = {hub} mm, hub_d = {seat} mm, drive = \"back\", keys = 0, end_d = {end_d} mm, end_length = 80 mm }}
  join one.shaft.back on box.base.bore_one {{ at = one.start }}
  hub = tube {{ d = {room} mm, bore = fit({seat} mm, \"H7\"), length = {hub} mm }}
  join hub on one.shaft.back {{ at = one.hub_at - one.start }}
}}
",
        hub = inside / 2,
        seat = outside * 7 / 10,
    )
}

fn value(name: &str, path: &str) -> f64 {
    let file = crate::place::own(module_path!()).join(format!("{name}.arcl"));
    let (_, said) = run(&["read", file.to_str().unwrap(), path]);
    let first = said.lines().next().unwrap();
    let number = first.split(" = ").nth(1).unwrap();
    number.split(' ').next().unwrap().parse().unwrap()
}

#[test]
fn a_shaft_is_sized_by_its_loads_or_says_what_holds() {
    let plan = |more: &str| {
        format!(
            "part t {{
  push = mesh_load {{ torque = 1800 Nm, pitch_d = 400 mm, driven = true, clockwise = true }}
  plan = shaft_plan {{ inside = 140 mm, hub = 90 mm, one = push.load, torque = 1800 Nm, speed = 60 rpm, hours = 20000 h, drive = \"front\"{more} }}
  check plan.bearings.life >= 20000 h, \"too short\"
  body = block {{ length = 1 mm, width = 1 mm, height = 1 mm }}
}}
"
        )
    };
    let shelf = "casing gearbox sizing";
    fits("sized", shelf, &plan(""));
    fits("belted", shelf, &plan(", end_up = 6 kN"));
    for (name, more, wanted) in [
        (
            "weak",
            ", bearing = \"6206\"",
            "the shaft breaks at the seat",
        ),
        (
            "keyed",
            ", hub_d = 80 mm, form = \"key\", keys = 1",
            "carries this torque",
        ),
        ("crowded", ", hub_most = 60 mm", "no room for a seat"),
    ] {
        let (pass, said) = verify(name, shelf, &plan(more));
        assert!(!pass && said.contains(wanted), "{name}\n{said}");
    }
}

#[test]
fn gears_never_run_dry_in_silence() {
    let text = "part dry {
  size = casing_size { first = { at = 0 mm, outside = 62 mm, room = 45 mm }, second = { at = 140 mm, outside = 85 mm, room = 110 mm }, inside = 90 mm, fluid = false }
  box = split_housing { size = size }
}
";
    let (pass, said) = verify("dry", "casing gearbox", text);
    assert!(!pass && said.contains("write in dry"), "{said}");
}

#[test]
fn the_kit_holds_over_its_range() {
    let grid = [
        (80, 47, "6204", 16, false),
        (100, 52, "6205", 20, false),
        (125, 72, "30207", 28, true),
        (160, 90, "32308", 32, true),
        (200, 110, "6310", 40, false),
        (250, 150, "6412", 48, false),
        (315, 130, "30215", 60, true),
        (400, 160, "6218", 72, false),
        (600, 270, "30230", 95, true),
    ];
    let cases: Vec<String> = grid
        .iter()
        .flat_map(|row| (1..=3).map(|shafts| housed(*row, 280, shafts)))
        .collect();
    fits_all("grid", &cases);
}

#[test]
#[ignore = "every bearing of both tables, about two minutes"]
fn the_kit_takes_every_bearing() {
    let tables = [
        (
            include_str!("../../../../std/parts/bearing.arcl"),
            "part bearing_size",
            false,
        ),
        (
            include_str!("../../../../std/parts/roller.arcl"),
            "part taper_bearing_size",
            true,
        ),
    ];
    let mut cases = Vec::new();
    for (file, part, taper) in tables {
        let table = file.split(part).nth(1).unwrap();
        let table = table.split("\n}").next().unwrap();
        for row in table.lines().filter(|row| row.contains("{ name = ")) {
            let size = row.split('"').nth(1).unwrap();
            let value = |key: &str| -> u32 {
                let rest = row.split(&format!("{key} = ")).nth(1).unwrap();
                rest.split(' ').next().unwrap().parse().unwrap()
            };
            let (bore, outside) = (value(" d"), value("outside"));
            for centre in [outside + outside / 4 + 40, 2 * outside + 60] {
                for shafts in 1..=3 {
                    let row = (centre, outside, size, bore * 4 / 5, taper);
                    cases.push(housed(row, 160, shafts));
                }
            }
        }
    }
    assert!(cases.len() > 400);
    fits_all("every", &cases);
}

#[test]
fn a_wheel_under_the_post_of_a_worm_is_refused() {
    let text = "part t {
  plan = worm_plan { module = 10 mm, teeth = 40, pair = \"30212\", far = \"6308\", side = 80 mm }
  size = casing_size {
    first = { at = 0 mm, outside = 130 mm, room = 230 mm }, second = { at = 440 mm, outside = 160 mm, room = 372 mm }
    beside = { from = 128 mm, wide = 100 mm }, cross = plan.place, inside = 270 mm, wall = 12 mm
  }
  box = split_housing { size = size }
}
";
    let shelf = "casing gearbox wormgear";
    let (pass, said) = verify("under", shelf, text);
    assert!(!pass && said.contains("run into the post"), "{said}");
    fits(
        "beside",
        shelf,
        &text.replace("from = 128 mm", "from = 160 mm"),
    );
}

#[test]
fn a_long_shaft_is_made_stiff_or_refused() {
    let plan = |more: &str| {
        format!(
            "part t {{
  push = mesh_load {{ torque = 150 Nm, pitch_d = 100 mm, driven = true, clockwise = true }}
  plan = shaft_plan {{ inside = 600 mm, from = 280 mm, hub = 60 mm, one = push.load, torque = 150 Nm, speed = 1450 rpm, hours = 10000 h{more} }}
  body = block {{ length = 1 mm, width = 1 mm, height = 1 mm }}
}}
"
        )
    };
    fits("stiff", "sizing", &plan(""));
    fits("soft", "sizing", &plan(", sag_most = 0.5 mm"));
    assert!(value("stiff", "t.plan.bearings.d") > value("soft", "t.plan.bearings.d"));
    let (pass, said) = verify(
        "thin",
        "sizing",
        &plan(", bearing = \"6308\", hub_d = 45 mm"),
    );
    assert!(
        !pass && said.contains("sags too far under its wheels"),
        "{said}"
    );
}

#[test]
fn sag_and_slope_agree_with_a_numeric_integration() {
    let text = "part t {
  flat = shaft_loads { span = 300 mm, loads = [{ n = 1, at = 90 mm, up = -5 kN, side = 0 N, turn = 80 Nm }, { n = 2, at = 200 mm, up = 9 kN, side = 0 N }] }
  bent = shaft_bend { span = 300 mm, at_one = 90 mm, hub = 60 mm, collar = 10 mm, next_hub = 140 mm, seat_d = 50 mm, one_d = 60 mm, next_d = 58 mm
    cuts = { up_start = flat.start.up, up_one = flat.first.up, up_one_turn = 80 Nm, up_next = flat.second.up, up_next_turn = 0 Nm, up_end = flat.end.up
      side_start = 0 Nm, side_one = 0 Nm, side_one_turn = 0 Nm, side_next = 0 Nm, side_next_turn = 0 Nm, side_end = 0 Nm } }
  body = block { length = 1 mm, width = 1 mm, height = 1 mm }
}
";
    fits("bent", "sizing strength", text);
    for (path, wanted) in [
        ("slope_back", 0.000_124_392),
        ("sag_one", 0.012_471_4),
        ("slope_one", 0.000_159_391),
        ("sag_next", 0.021_440_9),
        ("slope_next", 0.000_072_522),
        ("slope_front", 0.000_295_991),
    ] {
        let found = value("bent", &format!("t.bent.{path}"));
        assert!((found / wanted - 1.0).abs() < 1e-4, "{path} {found}");
    }
}

#[test]
fn a_shared_ratio_lands_within_its_limit_and_holds() {
    for (ratio, torque, speed) in [
        (8, 120, 960),
        (14, 900, 1450),
        (25, 3000, 720),
        (31, 60, 960),
    ] {
        let text = format!(
            "part t {{
  a = gear_split {{ ratio = {ratio}, torque = {torque} Nm, speed = {speed} rpm, hours = 15000 h }}
  fast = gear_strength {{ torque = a.mid_torque / (a.fast_ratio * 0.96), module = a.fast_module, teeth = a.fast_small, mate_teeth = a.fast_large, width = a.fast_width, hardness = 250, load_factor = 1.4 }}
  slow = gear_strength {{ torque = a.mid_torque, module = a.slow_module, teeth = a.slow_small, mate_teeth = a.slow_large, width = a.slow_width, hardness = 250, load_factor = 1.4, turns = {speed} rpm / a.fast_ratio * 15000 h / (1 turn) }}
  check abs(a.gives / {ratio} - 1) <= 0.03, \"off\"
  body = block {{ length = 1 mm, width = 1 mm, height = 1 mm }}
}}
"
        );
        fits(&format!("pairs{ratio}"), "split drive", &text);
    }
    for (ratio, torque) in [(20, 400), (48, 6300), (90, 800)] {
        let text = format!(
            "part t {{
  a = worm_split {{ ratio = {ratio}, torque = {torque} Nm, speed = 1450 rpm, hours = 15000 h }}
  worm = worm_strength {{ torque = a.mid_torque, speed = 1450 rpm, hours = 15000 h, module = a.worm_module, teeth = a.teeth, starts = a.starts, q = a.q }}
  gear = gear_strength {{ torque = a.mid_torque, module = a.module, teeth = a.small_teeth, mate_teeth = a.large_teeth, width = a.width, hardness = 250, load_factor = 1.4, turns = 1450 rpm / a.worm_ratio * 15000 h / (1 turn) }}
  check abs(a.gives / {ratio} - 1) <= 0.03, \"off\"
  body = block {{ length = 1 mm, width = 1 mm, height = 1 mm }}
}}
"
        );
        fits(&format!("worm{ratio}"), "split drive worm", &text);
    }
    for asked in [
        "gear_split { ratio = 24.73, within = 0.00001,",
        "gear_split { ratio = 60,",
        "worm_split { ratio = 400,",
    ] {
        let text = format!(
            "part t {{
  a = {asked} torque = 777 Nm, speed = 960 rpm, hours = 15000 h }}
  body = block {{ length = 1 mm, width = 1 mm, height = 1 mm }}
}}
"
        );
        let (pass, said) = verify("missed", "split", &text);
        assert!(
            !pass && said.contains("holds this within the error allowed"),
            "{asked}\n{said}"
        );
    }
}

#[test]
fn helical_trial_and_worm_split_match_pitch_diameter_and_stay_compact() {
    let text = "part t {
  spur = gear_try { torque = 400 Nm, ratio = 4, hardness = 250 }
  helical = gear_try { torque = 400 Nm, ratio = 4, hardness = 250, helix = 15 deg }
  row_zero = gear_row { module = 4 mm, room = 180 mm, ratio = 4, torque = 400 Nm, broad = 0.3, hardness = 250, turns = 100000000, load_factor = 1.4 }
  row_hel = gear_row { module = 4 mm, room = 180 mm, ratio = 4, torque = 400 Nm, broad = 0.3, hardness = 250, turns = 100000000, load_factor = 1.4, helix = 15 deg }
  pair_hel = gear_strength { torque = 400 Nm, module = helical.module, teeth = helical.teeth, mate_teeth = helical.mate_teeth, width = helical.width, hardness = 250, load_factor = 1.4, helix = 15 deg }
  w_try = worm_gear_try { ratio = 40, torque = 1200 Nm, speed = 1450 rpm, hours = 15000 h, starts = 2, teeth = 32, q = 8, peak = 1.5, metal = \"CuSn10P mould\", hardness = 250, broad = 0.3, within = 0.03, helix = 15 deg }
  ws_spur = worm_split { ratio = 40, torque = 1200 Nm, speed = 1450 rpm, hours = 15000 h }
  ws_hel = worm_split { ratio = 40, torque = 1200 Nm, speed = 1450 rpm, hours = 15000 h, helix = 15 deg }
  check spur.holds and helical.holds, \"trial holds\"
  check abs(helical.centre - helical.module * (helical.teeth + helical.mate_teeth) / (2 * cos(15 deg))) < 0.001 mm, \"helical centre\"
  check abs(row_zero.centre - row_zero.module * (row_zero.teeth + row_zero.mate) / 2) < 0.001 mm, \"spur row centre\"
  check abs(row_hel.centre - row_hel.module * (row_hel.teeth + row_hel.mate) / (2 * cos(15 deg))) < 0.001 mm, \"helical row centre\"
  check abs(pair_hel.pitch_d - helical.module * helical.teeth / cos(15 deg)) < 0.001 mm, \"helical pitch_d\"
  check helical.centre < spur.centre, \"helical is more compact\"
  check abs(ws_hel.centre - ws_hel.module * (ws_hel.small_teeth + ws_hel.large_teeth) / (2 * cos(15 deg))) < 0.001 mm, \"worm_split helical centre\"
  check w_try.gear.centre > 0 mm and ws_spur.found and ws_hel.found, \"worm split holds\"
  body = block { length = 1 mm, width = 1 mm, height = 1 mm }
}
";
    fits("helical_trials", "split trial drive worm", text);
}

#[test]
fn casing_size_rounds_outer_envelope_to_whole_mm() {
    let text = "part t {
  size = casing_size {
    first = { at = 0 mm, outside = 100 mm, room = 90 mm }
    second = { at = 280 mm, outside = 160 mm, room = 220 mm }
    inside = 160 mm
    seat = 60 mm
  }
  let span = size.right - size.left
  check abs(span / 1 mm - round(span / 1 mm, 1)) < 0.0001, \"right - left whole mm\"
  check abs(size.left / 1 mm - round(size.left / 1 mm, 1)) < 0.0001, \"left whole mm\"
  check abs(size.right / 1 mm - round(size.right / 1 mm, 1)) < 0.0001, \"right whole mm\"
  check abs(size.foot_in / 1 mm - round(size.foot_in / 1 mm, 1)) < 0.0001, \"foot_in whole mm\"
  check abs(size.rim_side / 1 mm - round(size.rim_side / 1 mm, 1)) < 0.0001, \"rim_side whole mm\"
  check abs(size.tall_from / 1 mm - round(size.tall_from / 1 mm, 1)) < 0.0001, \"tall_from whole mm\"
  check abs(size.tall_to / 1 mm - round(size.tall_to / 1 mm, 1)) < 0.0001, \"tall_to whole mm\"
  body = block { length = 1 mm, width = 1 mm, height = 1 mm }
}
";
    fits("casing_whole_mm", "casing", text);
}

#[test]
fn gear_shaft_keeps_oil_ring_compact_and_adds_spacer_for_wide_span() {
    let wide = "part hub {
  in d: length
  in bore: length
  in length: length
  body = tube { d = d, bore = fit(bore, \"H7\"), length = length }
}

part t {
  size = casing_size { first = { at = 0 mm, outside = 80 mm, room = 60 mm }, second = { at = 220 mm, outside = 110 mm, room = 140 mm }, inside = 280 mm, seat = 52 mm }
  box = split_housing { size = size }
  fast = gear_shaft { housing = size, size = \"6208\", hub = 60 mm, hub_d = 46 mm, from = 15 mm, keys = 0 }
  mid = gear_shaft { housing = size, size = \"6212\", hub = 80 mm, hub_d = 68 mm, next = 80 mm, next_d = 68 mm, from = 15 mm, collar = 20 mm, keys = 0, next_keys = 0 }
  join fast.shaft.back on box.base.bore_one { at = fast.start }
  join mid.shaft.back on box.base.bore_two { at = mid.start }
  pinion = hub { d = 90 mm, bore = 46 mm, length = 60 mm }
  wheel_a = hub { d = 160 mm, bore = 68 mm, length = 80 mm }
  wheel_b = hub { d = 120 mm, bore = 68 mm, length = 80 mm }
  join pinion on fast.shaft.one { at = -2 mm }
  join wheel_a on mid.shaft.one { at = -2 mm }
  join wheel_b on mid.shaft.two
  check fast.ring_front.length <= 22 mm, \"wide ring stays compact\"
  check fast.spacer_front.length > 150 mm, \"spacer fills wide gap\"
  check mid.ring_back.length <= 35 mm and mid.ring_front.length <= 35 mm, \"mid rings stay compact\"
}
";
    fits("wide_spacer", "casing gearbox", wide);
}

#[test]
fn a_shaft_is_worked_out_on_the_span_it_is_built_with() {
    let built = |room: &str| {
        format!(
            "part t {{
  push = mesh_load {{ torque = 600 Nm, pitch_d = 240 mm, driven = true, clockwise = true }}
  plan = shaft_plan {{ inside = 140 mm, hub = 60 mm, one = push.load, torque = 600 Nm, speed = 120 rpm, hours = 12000 h }}
  size = casing_size {{ first = {{ at = 0 mm, outside = plan.outside, room = 130 mm }}, second = {{ at = 200 mm, outside = plan.outside, room = 80 mm }}, inside = {room}, wall = 9 mm, wide = plan.width }}
  line = gear_shaft {{ housing = size, sized = plan.sized }}
  check abs(line.span - plan.span) < 0.1 mm, \"two spans\"
}}
"
        )
    };
    let shelf = "casing gearbox sizing";
    fits("span", shelf, &built("plan.sized.inside"));
    let (pass, text) = verify("stretched", shelf, &built("170 mm"));
    assert!(
        !pass && text.contains("do not stand as far apart as in the sums"),
        "{text}"
    );
}
