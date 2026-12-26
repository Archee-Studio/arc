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

#[test]
fn a_roll_stand_without_oil_fits() {
    let text = r#"part roll {
  in d: length
  in width: length
  in bore: length
  name = "Roll " + d / 1 mm
  material = "C45"
  body = tube { d = d, bore = fit(bore, "H7"), length = width, start_chamfer = 1 mm, end_chamfer = 1 mm }
  slot = hub_keyway { d = bore, length = width }
  join slot on body
}

part stand {
  size = casing_size { first = { at = 0 mm, outside = 62 mm, room = 45 mm }, second = { at = 130 mm, outside = 62 mm, room = 45 mm }, inside = 120 mm, seat = 46 mm, fluid = false, dry = "only two rolls and their bearings, greased for life" }
  box = split_housing { size = size }
  low = gear_shaft { housing = size, size = "6206", hub = 96 mm, hub_d = 36 mm, drive = "back", end_d = 25 mm, end_length = 50 mm }
  high = gear_shaft { housing = size, size = "6206", hub = 96 mm, hub_d = 36 mm }
  join low.shaft.back on box.base.bore_one { at = low.start }
  join high.shaft.back on box.base.bore_two { at = high.start }
  left = roll { d = 80 mm, width = 96 mm, bore = 36 mm }
  join left on low.shaft.one { at = -2 mm }
  right = roll { d = 80 mm, width = 96 mm, bore = 36 mm }
  join right on high.shaft.one { at = -2 mm }
}"#;
    fits("stand", "casing gearbox key", text);
}

#[test]
fn a_conveyor_roller_fits() {
    let text = r#"part shell {
  in length: length
  in outside: length
  name = "Roller shell"
  material = "S235"
  tube = tube { d = 89 mm, bore = 81 mm, length = length }
  near = tube { d = 81 mm, bore = fit(outside, "N7"), length = 24 mm }
  far = tube { d = 81 mm, bore = fit(outside, "N7"), length = 24 mm }
  join near on tube
  join far on tube { at = length - 24 mm }
  near_groove = inside_circlip_groove { d = outside }
  far_groove = inside_circlip_groove { d = outside }
  join near_groove on near { at = 6 mm - near_groove.size.groove }
  join far_groove on far { at = 18 mm }
}

part axle {
  in d: length
  in seat: length
  in between: length
  name = "Axle"
  material = "C45"
  cad = { whole = true }
  near = cylinder { d = fit(d, "g6"), length = seat, start_chamfer = 1 mm }
  body = cylinder { d = d + 6 mm, length = between }
  far = cylinder { d = fit(d, "g6"), length = seat, end_chamfer = 1 mm }
  join near, body, far
}

part roller {
  about = "a conveyor roller: the axle stands and the shell turns, so the outer rings sit tight and the inner rings slide; circlips outside, axle shoulders inside"
  length = 600 mm
  table = bearing_size { size = "6204" }
  hold = shaft_hold { between = length - 2 * 20 mm, warmer = 10 K assumed "shell warmed by goods against its axle", play = 0.5 mm }
  way = way_in { widest = table.d + 6 mm, bore = table.outside }
  lines = lift_points { mass = 7850 kg/m^3 * length * pi / 4 * ((89 mm)^2 - (81 mm)^2 + table.d^2) }
  shell = shell { length = length, outside = table.outside }
  axle = axle { d = table.d, seat = 40 mm, between = length - 2 * 20 mm - hold.play }
  near = bearing { size = "6204" }
  far = bearing { size = "6204" }
  join near on shell.near { at = 6 mm }
  join far on shell.far { at = 18 mm - table.width }
  join axle.near on near.inner { at = table.width - 40 mm + hold.play / 2 }
  near_clip = inside_circlip { d = table.outside }
  far_clip = inside_circlip { d = table.outside }
  join near_clip on shell.near { at = 6 mm - near_clip.size.groove }
  join far_clip on shell.far { at = 18 mm }
}"#;
    fits("roller", "bearing layout ring", text);
}

#[test]
fn a_long_warm_spindle_needs_a_floating_end() {
    let text = r#"part frame {
  in size: text
  in between: length
  in length: length
  in outside: length
  name = "Bearing frame"
  cad = { whole = false }
  material = "GG20"
  body = cylinder { d = cap_size_of.flange_d + 6 mm, length = length }
  cap_size_of = cap_size { over = outside }
  seats = fixed_floating_bore { size = size, between = between }
  join seats on body
}

part pump_spindle {
  about = "a pump or fan spindle: no gears, one end fixed and one that floats because the shaft grows more than two covers allow"
  hold = shaft_hold { between = 600 mm, warmer = 50 K assumed "hot water at the impeller end" }
  way = way_in { widest = line.shaft.body_d, bore = line.table.outside }
  line = fixed_floating { size = "6306", between = hold.between, end_d = 25 mm, end_length = 60 mm, warmer = hold.warmer }
  frame = frame { size = line.size, between = hold.between, length = line.width, outside = line.table.outside }
  join line.fixed on frame { at = line.inset }
  check hold.plan == "floating", "two covers are enough for this shaft; use the cheaper line"
}"#;
    fits("spindle", "layout support", text);
    let (pass, said) = verify("short", "layout support", &text.replace("600 mm", "260 mm"));
    assert!(!pass && said.contains("two covers are enough"), "{said}");
}

#[test]
fn choices_that_cannot_work_are_refused() {
    for (line, reason) in [
        (
            "way_in { widest = 120 mm, bore = 110 mm }",
            "cannot get into the housing",
        ),
        (
            "joint_clear { count = 6, turn = 0 deg, circle = 80 mm, hole = 8 mm }",
            "falls on the joint line",
        ),
        (
            "joint_clear { count = 5, turn = 36 deg, circle = 80 mm, hole = 8 mm }",
            "falls on the joint line",
        ),
        (
            "shaft_hold { between = 900 mm, choice = \"facing\" }",
            "let one end float",
        ),
        (
            "clamped_seat { hub = 50 mm, seat = 50 mm }",
            "nothing clamps the part",
        ),
    ] {
        let text = format!(
            "part wrong {{\n  body = block {{ length = 1 mm, width = 1 mm, height = 1 mm }}\n  one = {line}\n}}"
        );
        let (pass, said) = verify("wrong", "layout", &text);
        assert!(!pass && said.contains(reason), "{line}\n{said}");
    }
}
