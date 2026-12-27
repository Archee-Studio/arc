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

const SPOT: &str = "  body = block { length = 1 mm, width = 1 mm, height = 1 mm }\n";

#[test]
fn a_shaft_on_two_bearings_fits_the_bores_it_cuts() {
    for (size, end_d) in [("6204", 16), ("6208", 35), ("6310", 45)] {
        let text = format!(
            "part wall_box {{
  in width: length
  material = \"GG20\"
  wall = cylinder {{ d = 260 mm, length = width }}
  bores = fixed_floating_bore {{ size = \"{size}\", between = 120 mm }}
  join bores.near.bore in wall.start
}}

part carried {{
  line = fixed_floating {{ size = \"{size}\", between = 120 mm, end_d = {end_d} mm, end_length = 50 mm, axial = 1 kN }}
  frame = wall_box {{ width = line.width }}
  join line.near.cap.plate on frame.bores.near.bore {{ at = -line.near.cap.thick - line.shim }}
}}
"
        );
        fits(&format!("carried{size}"), "support", &text);
    }
}

#[test]
fn a_long_hot_shaft_is_refused() {
    let text = "part hot {
  line = fixed_floating { size = \"6208\", between = 2000 mm, end_d = 35 mm, end_length = 50 mm, warmer = 200 K }
}
";
    let (pass, said) = verify("hot", "support", text);
    assert!(
        !pass && said.contains("the floating bearing would reach the cover"),
        "{said}"
    );
}

#[test]
fn a_cartridge_holds_two_bearings_under_its_cover() {
    let text = "part wall_plate {
  in over: length
  material = \"GG20\"
  wall = cylinder { d = 200 mm, length = 35 mm }
  seat = bearing_bore { outside = over, length = 35 mm }
  join seat.bore in wall.start
}

part nest {
  cup = cartridge { d = 40 mm, outside = 80 mm, deep = 44 mm }
  under = shim_pack { over = cup.over }
  front = angular_bearing { size = \"7208 AC\" }
  back = angular_bearing { size = \"7208 AC\" }
  lid = open_end { d = 40 mm, outside = 80 mm, over = cup.over, under = cup.flange + under.thickness }
  wall = wall_plate { over = cup.over }
  join under on cup.plate.end
  join front on cup.seat { at = 8 mm }
  join back on cup.seat { at = 26 mm, flip = true }
  join lid.cap.plate on cup.plate { at = -lid.cap.thick - lid.shim }
  join wall.seat.bore on cup.plate { at = cup.flange + under.thickness }
}
";
    fits("nest", "bearing support", text);
}

#[test]
fn a_stuffing_box_fits_its_housing() {
    for (index, (d, kind, rings)) in [(12, "valve", 3), (40, "pump", 4), (70, "pump", 6)]
        .into_iter()
        .enumerate()
    {
        let text = format!(
            "part shell {{
  material = \"GG20\"
  wall = cylinder {{ d = 240 mm, length = 130 mm }}
  box = packing_box {{ d = {d} mm, use = \"{kind}\", rings = {rings}, through = 130 mm }}
  join box.bore in wall.start
}}

part packed {{
  shell = shell {{}}
  rod = cylinder {{ d = {d} mm, length = 300 mm }}
  pack = stuffing_box {{ d = {d} mm, use = \"{kind}\", rings = {rings} }}
  join rod on shell.box.bore {{ at = -100 mm }}
  join pack.press.body on shell.box.bore {{ at = -pack.before }}
}}
"
        );
        fits(&format!("packed{index}"), "gland", &text);
    }
}

#[test]
fn a_bronze_rim_is_judged_warm() {
    let wheel = |torque: u32| {
        format!(
            "part rimmed {{
  wheel = built_wheel {{ module = 5 mm, teeth = 40, starts = 2, width = 45 mm, bore = 55 mm, torque = {torque} Nm }}
}}
"
        )
    };
    fits("rimmed", "rim", &wheel(600));
    let (pass, said) = verify("slips", "rim", &wheel(4000));
    assert!(
        !pass && said.contains("the rim turns on its centre"),
        "{said}"
    );
}

#[test]
fn screws_choose_their_own_length_and_holes() {
    let text = format!(
        "part sums {{
  iron = screw_plan {{ size = \"M8\", lid = 20 mm, into = \"iron\", sunk = true, body = 40 mm }}
  light = thread_hold {{ size = \"M10\", into = \"aluminium\" }}
  through = bolt_plan {{ size = \"M12\", grip = 60 mm }}
  check iron.length == 25 mm and iron.engaged == 13.6 mm, \"length\"
  check iron.thread == 17 mm and iron.drill == 24 mm, \"depth\"
  check iron.head_d == 15 mm and iron.head_depth == 8.6 mm, \"counterbore\"
  check light.depth == 20 mm and through.length == 80 mm, \"engagement\"
{SPOT}}}
"
    );
    fits("plan", "fasten", &text);
    let thin = format!(
        "part thin {{
  plan = screw_plan {{ size = \"M8\", lid = 10 mm, body = 15 mm }}
{SPOT}}}
"
    );
    let (pass, said) = verify("thin", "fasten", &thin);
    assert!(
        !pass && said.contains("the drill comes through the body"),
        "{said}"
    );
}

#[test]
fn springs_pins_and_welds_match_the_sums_by_hand() {
    let text = format!(
        "part sums {{
  pull = pull_spring {{ wire = 2 mm, d = 16 mm, coils = 20, force = 80 N, initial = 10 N, tensile = 1760 MPa }}
  wind = turn_spring {{ wire = 3 mm, d = 24 mm, coils = 6, torque = 2 Nm, rod = 18 mm, tensile = 1600 MPa }}
  pin = pin_load {{ d = 8 mm, shaft_d = 30 mm, hub_d = 50 mm, torque = 60 Nm }}
  weld = weld_size {{ thin = 10 mm, thick = 25 mm }}
  check abs(pull.travel - 35.18 mm) < 0.01 mm and abs(pull.stress - 477.7 MPa) < 0.1 MPa, \"pull\"
  check abs(pull.hook_stress - 924 MPa) < 0.1 MPa, \"hook\"
  check abs(wind.angle - 1.1046 rad) < 0.001 rad and abs(wind.stress - 839.9 MPa) < 0.1 MPa, \"wind\"
  check abs(pin.shear - 39.79 MPa) < 0.01 MPa and pin.shaft_pressure == 50 MPa, \"pin\"
  check weld.throat == 4.5 mm and weld.length == 30 mm, \"weld\"
{SPOT}}}
"
    );
    fits("hand", "coil fasten", &text);
}

#[test]
fn a_size_that_is_not_made_is_refused() {
    for (index, (file, call)) in [
        ("ring", "circlip_size { d = 33 mm }"),
        ("ring", "inside_circlip_size { d = 81 mm }"),
        ("seal", "felt_size { d = 32 mm }"),
        ("locknut", "lock_nut { d = 31 mm }"),
        ("pin", "dowel { d = 7 mm, length = 30 mm }"),
        ("support", "seal_size { d = 41 mm }"),
    ]
    .into_iter()
    .enumerate()
    {
        let text = format!(
            "part odd {{\n  a = {call}\n{}}}\n",
            if file == "pin" || file == "locknut" {
                ""
            } else {
                SPOT
            }
        );
        let (pass, said) = verify(&format!("odd{index}"), file, &text);
        assert!(!pass && said.contains("size"), "{call}\n{said}");
    }
}

#[test]
fn a_split_housing_takes_two_or_three_shafts() {
    for (name, third) in [
        ("pair", ""),
        (
            "triple",
            "third = { at = 340 mm, outside = 130 mm, room = 160 mm }\n",
        ),
    ] {
        let text = format!(
            "part {name} {{
  size = casing_size {{
    first = {{ at = 0 mm, outside = 62 mm, room = 45 mm }}
    second = {{ at = 140 mm, outside = 85 mm, room = 110 mm }}
    {third}    inside = 90 mm
  }}
  box = split_housing {{ size = size }}
}}
"
        );
        fits(name, "casing gearbox", &text);
    }
}

const WORM_BOX: &str = r#"part helical_wheel {
  in teeth: number
  in width: length
  in bore: length
  in helix = 15.223 deg
  name = "Helical gear 5 x " + teeth
  material = "40Cr"
  body = gear { module = 5 mm, teeth = teeth, width = width, bore = bore, helix = helix, chamfer = 2 mm }
  slot = hub_keyway { d = bore, length = width }
  join slot on body.rim
}

part full {
  name = "Worm and helical gear reducer"
  plan = worm_plan { module = 10 mm, teeth = 40, starts = 2, pair = "32310", far = "6310", side = 185 mm }
  size = casing_size {
    first = { at = 0 mm, outside = 140 mm, room = 215 mm }
    second = { at = 315 mm, outside = 180 mm, room = 238 mm }
    cross = plan.place, inside = 260 mm, seat = 75 mm, beside = { from = 10 mm, wide = 100 mm }
  }
  box = split_housing { size = size }
  hold = worm_hold { module = 10 mm, teeth = 40, starts = 2, torque = 2071 Nm, speed = 290 rpm, hours = 12000 h, end_pull = 1 kN given "a coupling", own_pair = "32310", own_far = "6310" }
  one = worm_line { housing = size, plan = plan, wheel = two.next_side, sized = hold.sized }
  two = gear_shaft { housing = size, size = "30216", taper = true, hub = 105 mm, hub_d = 90 mm, next = 90 mm, collar = 25 mm, from = 10 mm }
  three = gear_shaft { housing = size, size = "6220", hub = 100 mm, hub_d = 125 mm, from = 10 mm, drive = "back", end_d = 90 mm, end_length = 210 mm }
  join one.cup.plate on box.lid.cross_boss { at = -one.reach }
  join two.shaft.back on box.base.bore_one { at = two.start }
  join three.shaft.back on box.base.bore_two { at = three.start }
  pinion = helical_wheel { teeth = 29, width = 105 mm, bore = 90 mm }
  gear = helical_wheel { teeth = 92, width = 100 mm, bore = 125 mm, helix = -15.223 deg }
  wheel = built_wheel { module = 10 mm, teeth = 40, starts = 2, width = 90 mm, bore = 90 mm, torque = 2071 Nm }
  join pinion on two.shaft.one { at = -2 mm }
  join gear on three.shaft.one { at = -2 mm, overlap = [pinion, gear] }
  join wheel on two.shaft.two { overlap = [one.shaft, wheel] }
}
"#;

#[test]
fn a_worm_over_a_gear_pair_fits_its_housing() {
    let text = WORM_BOX;
    fits("full", "casing gear gearbox key rim wormgear", text);
    let moved = text.replace("side = 185 mm", "side = 180 mm");
    let (pass, said) = verify("full", "casing gear gearbox key rim wormgear", &moved);
    assert!(
        !pass && said.contains("does not stand over the middle of its wheel"),
        "{said}"
    );
}

#[test]
fn covers_that_meet_are_refused() {
    let text = "part tight {
  size = casing_size { first = { at = 0 mm, outside = 80 mm, room = 45 mm }, second = { at = 100 mm, outside = 85 mm, room = 80 mm }, inside = 90 mm }
  box = split_housing { size = size }
}
";
    let (pass, said) = verify("tight", "casing gearbox", text);
    assert!(
        !pass && said.contains("covers of the first two shafts run into each other"),
        "{said}"
    );
}

#[test]
fn count_zero_leaves_a_thing_and_all_on_it_out() {
    let made = |count: u32| {
        format!(
            "part maybe {{
  in count = {count}
  material = \"S235\"
  plate = block {{ length = 80 mm, width = 80 mm, height = 10 mm }}
  boss = cylinder {{ d = 30 mm, length = 20 mm }}
  join boss on plate.top {{ count = count }}
  bore = hole {{ d = 10 mm, depth = 20 mm }}
  join bore in boss.end
}}
"
        )
    };
    let volume = |count: u32| {
        let name = format!("maybe{count}");
        let (pass, said) = verify(&name, "hole", &made(count));
        assert!(pass, "{said}");
        let path = crate::place::own(module_path!()).join(format!("{name}.arcl"));
        run(&["read", path.to_str().unwrap()]).1
    };
    assert!(volume(0).contains("volume = 64 cm^3"), "{}", volume(0));
    assert!(!volume(1).contains("volume = 64 cm^3"));
}

#[test]
fn plain_words_find_the_block() {
    for (words, wanted) in [
        ("stuffing box", "stuffing_box"),
        ("packing gland", "stuffing_box"),
        ("fixed floating bearing", "fixed_floating"),
        ("bearing cartridge", "cartridge"),
        ("bronze rim", "built_wheel"),
        ("thread engagement", "thread_hold"),
        ("shim", "shim_pack"),
        ("extension spring", "pull_spring"),
        ("torsion spring", "turn_spring"),
        ("shear pin", "pin_load"),
        ("thermal expansion", "shaft_growth"),
        ("end plate", "end_plate"),
        ("gearbox housing", "split_housing"),
        ("oil ring", "oil_ring"),
    ] {
        let asked: Vec<&str> = std::iter::once("search").chain(words.split(' ')).collect();
        let (pass, said) = run(&asked);
        let found = said
            .lines()
            .any(|line| line.starts_with(&format!("{wanted} {{")));
        assert!(pass && found, "{words}: {said}");
    }
}

#[test]
fn a_worm_shaft_holds_a_far_bearing_wider_than_its_pair_or_near_its_root() {
    for (index, (pair, far)) in [("32308", "6212"), ("32308", "6213"), ("32308", "6214")]
        .into_iter()
        .enumerate()
    {
        let text = WORM_BOX.replace("32310", pair).replace("6310", far);
        let name = format!("held{index}");
        let (_, said) = verify(&name, "casing gear gearbox key rim wormgear", &text);
        assert!(said.contains(" 0 clashes"), "{pair} {far}\n{said}");
        assert!(!said.contains("has no stop"), "{pair} {far}\n{said}");
    }
}
