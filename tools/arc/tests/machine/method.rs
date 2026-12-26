use std::fs;
use std::process::Command;

fn arc(name: &str, body: &str, rule: Option<&str>) -> (i32, String) {
    let folder = crate::place::own(module_path!()).join("method").join(name);
    fs::create_dir_all(&folder).unwrap();
    let file = folder.join(format!("{name}.arcl"));
    fs::write(&file, format!("arc 0.1.0\n\n{body}")).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_arc"));
    command.arg("verify").arg(&file);
    if let Some(rule) = rule {
        let own = folder.join("own.arql");
        fs::write(&own, format!("arc 0.1.0\n\n{rule}")).unwrap();
        command.arg(own);
    }
    let done = command.output().unwrap();
    let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    (done.status.code().unwrap(), text)
}

#[test]
fn usual_efficiencies_are_those_of_their_source() {
    let body = "use std/efficiency

part drive {
  belt = usual_efficiency { element = \"belt\", open = true }
  mesh = usual_efficiency { element = \"gears\" }
  bare = usual_efficiency { element = \"chain\", open = true }
  worm = usual_efficiency { element = \"worm 2 starts\" }
  pair = usual_efficiency { element = \"rolling bearings\" }
  check belt.low == 0.95 and belt.high == 0.97
  check mesh.low == 0.96 and mesh.high == 0.97
  check bare.low == 0.9 and bare.high == 0.93
  check worm.low == 0.8 and worm.high == 0.85
  check pair.low == 0.99 and pair.high == 0.995
}
";
    let (code, text) = arc("drive", body, None);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("strength not proven"), "{text}");
    assert!(text.contains("10 of 10 checks hold"), "{text}");
    let gap = "use std/efficiency\n\npart gap {\n  worm = usual_efficiency { element = \"worm 1 start\", open = true }\n}\n";
    let (code, text) = arc("gap", gap, None);
    assert!(
        code == 1 && text.contains("the source gives no value"),
        "{text}"
    );
}

#[test]
fn a_design_can_ask_for_a_wheel_midway_between_its_bearings() {
    let shaft = |left: u32, right: u32, limit: &str| {
        format!(
            "use std/midway

part line {{
  in left: length
  in right: length
  near = cylinder {{ d = 30 mm, length = 16 mm }}
  one = cylinder {{ d = 36 mm, length = left }}
  wheel = cylinder {{ d = 90 mm, length = 40 mm }}
  two = cylinder {{ d = 36 mm, length = right }}
  far = cylinder {{ d = 30 mm, length = 16 mm }}
  join near, one, wheel, two, far
}}

part axle {{
  shaft = line {{ left = {left} mm, right = {right} mm }}
  middle = midway {{ first = shaft.left, second = shaft.right{limit} }}
  check abs(gap(point(shaft.near.end), point(shaft.wheel.start)) - gap(point(shaft.wheel.end), point(shaft.far.start))) <= 8 mm
}}
"
        )
    };
    assert_eq!(arc("axle", &shaft(25, 25, ""), None).0, 0);
    let (code, text) = arc("axle", &shaft(25, 31, ""), None);
    assert!(
        code == 1 && text.contains("not midway between its bearings"),
        "{text}"
    );
    let own = "rule wheels_are_centred {\n  for m in midway\n  check m.off <= 2 mm\n  say \"centre it\"\n}\n";
    let loose = shaft(25, 31, ", within = 8 mm");
    let (code, text) = arc("axle", &loose, Some(own));
    assert!(code == 1 && text.contains("centre it"), "{text}");
    let (code, text) = arc("axle", &shaft(25, 34, ", within = 12 mm"), None);
    assert!(code == 1 && text.contains("<= 8 mm"), "{text}");
}

#[test]
fn a_v_belt_matches_a_separate_calculation() {
    let body = "use std/belt

part belted {
  belt = v_belt { power = 7.5 kW, speed = 1240 rpm, ratio = 3.5, hours = 1000 h, load = \"light\", motor = \"hard\", d = 160 mm }
  check belt.name == \"B\" and belt.large == 560 mm and belt.length == 2240 mm and belt.belts == 4
  check abs(belt.velocity - 10.38 mps) < 0.02 mps and abs(belt.centre_real - 516 mm) < 1 mm
  check abs(belt.wrap - 135.8 deg) < 0.2 deg and belt.shock.factor == 1.3 and belt.width == 82 mm
  check abs(belt.tension - 235.9 N) < 2 N and abs(belt.shaft_load - 1748 N) < 20 N
  old = belt_life { section = \"B\", d = 180 mm, speed = 970 rpm, length = 2500 mm, tension = 212 N, pull = 329.3 N }
  check abs(old.stress - 7.282 MPa) < 0.01 MPa and abs(old.life - 2066.8 h) < 20 h
}
";
    let (code, text) = arc("belted", body, None);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn a_coupling_is_chosen_with_its_factor() {
    let body = "use std/coupling

part join {
  small = coupling_choice { torque = 100 Nm, d = 45 mm, speed = 720 rpm }
  middle = coupling_choice { torque = 600 Nm, d = 60 mm, speed = 60 rpm }
  large = coupling_choice { torque = 4000 Nm, d = 85 mm, speed = 30 rpm, machine = \"chain conveyor\", kind = \"gear\" }
  check small.chosen == \"jaw\" and small.rated == 195 Nm
  check middle.chosen == \"gear\" and middle.rated == 2500 Nm
  check large.chosen == \"gear\" and large.needed == 6240 Nm and large.rated == 10000 Nm
  bushes = pin_strength { torque = 600 Nm, circle = 160 mm, pins = 8, pin_d = 18 mm, bush = 36 mm, arm = 20 mm, bush_limit = 3 MPa, pin_limit = 70 MPa }
  check abs(bushes.pressure - 1.4468 MPa) < 0.001 MPa and abs(bushes.bending - 16.075 MPa) < 0.01 MPa
}
";
    let (code, text) = arc("join", body, None);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn oil_grease_and_fits_are_those_of_their_sources() {
    let body = "use std/lubricate
use std/seat

part care {
  slow = oil_choice { mesh = \"worm\", speed = 4 mps }
  gears = oil_choice { speed = 3 mps }
  thick = oil_choice { mesh = \"worm\", speed = 1 mps }
  fast = oil_choice { speed = 14 mps }
  check slow.grade == 460 and slow.method == \"dip\" and thick.grade == 680
  check abs(gears.at_40 - 288.05) < 0.01 and gears.grade == 320
  check abs(fast.at_40 - 133.34) < 0.01 and fast.grade == 150 and fast.method == \"spray\"
  film = bearing_grease { d = 50 mm, outside = 90 mm, width = 20 mm, speed = 60 rpm, wheel_speed = 0.8 mps }
  mist = bearing_grease { d = 50 mm, outside = 90 mm, width = 20 mm, speed = 700 rpm, wheel_speed = 4 mps }
  check film.by == \"grease\" and abs(film.fill - 9 g) < 0.01 g and mist.by == \"oil\"
  ring = fit_choice { seat = \"bearing on shaft\", d = 50 mm }
  wheel = fit_choice { seat = \"wheel on shaft\", d = 60 mm, load = \"heavy\" }
  check ring.fit == \"k6\" and ring.shaft_high == 18 um and ring.hole_high == 0 um
  check wheel.fit == \"H7/n6\" and wheel.loosest == 10 um and wheel.tightest == -39 um
}
";
    let (code, text) = arc("care", body, None);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn gears_survive_the_overload_of_the_book_and_a_motor_is_compared() {
    let body = "use std/drive
use std/motor

part start {
  teeth = gear_peak { contact = 470.7 MPa, root = 79.09 MPa, peak = 1.8, yield = 450 MPa }
  check abs(teeth.contact_most - 631.5 MPa) < 0.1 MPa and teeth.contact_limit == 1260 MPa and teeth.root_limit == 360 MPa
  common = motor_choice { power = 4 kW, speed = 60 rpm, low = 8, high = 40 }
  slow = motor_choice { power = 4 kW, speed = 60 rpm, low = 8, high = 20 }
  check common.poles == 4 and abs(common.ratio_two - 47.75) < 0.01
  check slow.poles == 6 and abs(slow.ratio - 15.83) < 0.01
}
";
    let (code, text) = arc("start", body, None);
    assert_eq!(code, 0, "{text}");
}
