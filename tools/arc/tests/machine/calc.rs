use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const CASES: &str = r#"arc 0.1.0

use std/drive
use std/fit
use std/joint
use std/life
use std/material
use std/strength

part cases {
  in power = 5.5 kW given "the brief"
  in speed = 960 rpm given "the brief"
  in hours = 9000 h assumed "two years in two shifts"

  step = drive_step { power = power, speed = speed, ratio = 4, efficiency = 0.96 }
  steel = steel_strength { name = "C45", state = "tempered" }
  shaft = shaft_stress { d = 40 mm, moment = 300 Nm, torque = step.torque_out, yield = steel.yield }
  section = box_section { width = 50 mm, height = 100 mm, wall = 4 mm }
  beam = beam_load { span = 2 m, force = 5 kN, spread = 0.5 N/mm, inertia = section.inertia, section_modulus = section.section_modulus, yield = 235 MPa }
  bolt = bolt_strength { size = "M12" }
  key = key_stress { d = 40 mm, length = 50 mm, torque = step.torque_out }
  fit = fit_limits { d = 40 mm, hole = "H7", shaft = "s6" }
  weld = weld_stress { throat = 4 mm, length = 200 mm, force = 60 kN }
  life = bearing_life { size = "6208", speed = step.speed_out, radial = 3 kN, axial = 1 kN, hours = hours }
  teeth = gear_strength { torque = step.torque, module = 3 mm, teeth = 20, mate_teeth = 80, width = 50 mm, hardness = 230 }
}
"#;

const TEETH: &str = r#"arc 0.1.0

use std/bevel
use std/worm

part teeth {
  in one_module = 6 mm
  in cone_module = 4 mm
  fast = worm_strength { torque = 850 Nm, speed = 970 rpm, hours = 16000 h, module = one_module, teeth = 40, starts = 2, q = 12.5, shift = 5 / 12, width = 65 mm, metal = "CuSn10P mould", peak = 1.5 }
  force = worm_force { torque = 850 Nm, wheel_d = fast.mesh.wheel_d, lead_angle = fast.mesh.lead_angle, friction_angle = fast.mesh.friction_angle }
  heat = worm_heat { loss = fast.mesh.loss, centre = fast.mesh.centre, cooling = 14 W/m^2/K, frame = 0.28, duty = 0.88, limit = 90, fan = 21 W/m^2/K }
  slow = worm_strength { torque = 420 Nm, speed = 720 rpm, hours = 12000 h, module = 6.3 mm, teeth = 32, starts = 1, q = 12.5, shift = -1 / 36, width = 68 mm, metal = "CuAl9Fe4 sand", worm = "hard", peak = 1.3, must_hold = true }
  cone = bevel_strength { torque = 95 Nm, speed = 720 rpm, module = cone_module, teeth = 23, mate_teeth = 69, width = 41.4574601248073 mm, contact_limit = 456 MPa, root_limit = 230 MPa }
  push = bevel_force { torque = 95 Nm, mean_d = cone.mean_d, cone = cone.cone }
}
"#;

fn folder(name: &str) -> PathBuf {
    let path = crate::place::own(module_path!()).join("calc").join(name);
    fs::create_dir_all(&path).unwrap();
    path
}

fn arc(args: &[&str]) -> (i32, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .args(args)
        .output()
        .unwrap();
    let text = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
    (done.status.code().unwrap(), text)
}

fn written(place: &Path, name: &str, text: &str) -> String {
    let path = place.join(name);
    fs::write(&path, text).unwrap();
    path.to_string_lossy().into_owned()
}

fn values_are(file: &str, part: &str, wanted: &[(&str, &str, f64, &str)]) {
    let (_, rows) = arc(&["read", file, "--json", "--deep"]);
    let rows: Vec<Value> = serde_json::from_str(&rows).unwrap();
    for (path, name, wanted, unit) in wanted {
        let path = format!("{part}.{path}");
        let full = format!("{path}.{name}");
        let row = rows
            .iter()
            .find(|row| row["path"] == full.as_str())
            .unwrap_or_else(|| panic!("{path}.{name}"));
        let found = row["value"].as_f64().unwrap();
        assert!((found / wanted - 1.0).abs() < 1e-4, "{path}.{name} {row}");
        assert_eq!(row["unit"].as_str().unwrap_or(""), *unit, "{path}.{name}");
    }
}

#[test]
fn methods_give_the_numbers_worked_out_by_hand() {
    let file = written(&folder("hand"), "cases.arcl", CASES);
    let (code, text) = arc(&["verify", &file]);
    assert_eq!(code, 0, "{text}");
    let wanted = [
        ("step", "torque", 54.7095, "Nm"),
        ("step", "torque_out", 210.085, "Nm"),
        ("shaft", "stress", 55.8409, "MPa"),
        ("beam", "stress", 95.4027, "MPa"),
        ("beam", "sag", 3.09749, "mm"),
        ("bolt", "area", 84.2664, "mm^2"),
        ("bolt", "torque", 90.6032, "Nm"),
        ("key", "pressure", 92.1423, "MPa"),
        ("fit", "tightest", -59.0, "um"),
        ("weld", "limit", 207.846, "MPa"),
        ("life", "load", 4.40566, "kN"),
        ("life", "life", 27877.5, "h"),
        ("teeth", "contact", 444.543, "MPa"),
        ("teeth", "root", 44.8315, "MPa"),
    ];
    values_are(&file, "cases", &wanted);
}

const BEARINGS: &str = r#"arc 0.1.0

use std/life

part bearings {
  light = bearing_life { size = "6210", speed = 1000 rpm, radial = 1 kN, axial = 0.6 kN, hours = 1 h, shock = 1 }
  pushed = bearing_life { size = "6210", speed = 1000 rpm, radial = 1 kN, axial = -15 kN, hours = 1 h, shock = 1 }
  steady = bearing_life { size = "6210", speed = 1000 rpm, radial = 2 kN, axial = 0.1 kN, hours = 1 h, shock = 1 }
  taper = bearing_life { size = "30310", speed = 100 rpm, radial = 30 kN, axial = 60 kN, hours = 1 h, shock = 1 }
  heavy = bearing_life { size = "30310", speed = 100 rpm, radial = 60 kN, axial = 5 kN, hours = 1 h, shock = 1 }
  angular = bearing_life { size = "7210 AC", speed = 100 rpm, radial = 10 kN, axial = 60 kN, hours = 1 h, shock = 1.2 }
  straight = bearing_life { size = "NU210", speed = 100 rpm, radial = 10 kN, hours = 1 h, shock = 1.2 }
}
"#;

#[test]
fn each_bearing_type_has_its_own_static_and_running_load() {
    let file = written(&folder("bearings"), "bearings.arcl", BEARINGS);
    let wanted = [
        ("light", "y", 2.03734, ""),
        ("light", "load", 1.7824, "kN"),
        ("light", "still", 1.0, "kN"),
        ("pushed", "load", 15.56, "kN"),
        ("pushed", "still", 8.1, "kN"),
        ("steady", "load", 2.0, "kN"),
        ("taper", "load", 116.4, "kN"),
        ("taper", "still", 72.42, "kN"),
        ("heavy", "still", 60.0, "kN"),
        ("angular", "load", 67.56, "kN"),
        ("angular", "still", 33.36, "kN"),
        ("straight", "still", 12.0, "kN"),
        ("straight", "life", 24308.4, "h"),
    ];
    values_are(&file, "bearings", &wanted);
    let (code, text) = arc(&["verify", &file]);
    assert_eq!(code, 1, "{text}");
    assert_eq!(
        text.matches("the load dents the raceway").count(),
        1,
        "{text}"
    );
}

const DUTY: &str = r#"arc 0.1.0

use std/drive
use std/key
use std/life
use std/motor
use std/strength
use std/worm

part duty {
  ball = load_cycle { steps = [{ n = 1, load = 28400 N, time = 28 s, speed = 45 rpm }, { n = 2, load = 5680 N, time = 15 s, speed = 45 rpm }] }
  mixed = load_cycle { power = 4, steps = [{ n = 1, load = 400 Nm, time = 10 s, speed = 20 rpm }, { n = 2, load = -300 Nm, time = 20 s, speed = 60 rpm }, { n = 3, load = 0 Nm, time = 30 s, speed = 0 rpm }, { n = 4, load = 100 Nm, time = 5 s, speed = 10 rpm }] }
  pair = bearing_pair { first = "32310", second = "30216", first_radial = 22709 N, second_radial = 16355 N, axial = 5655 N }
  back = bearing_pair { first = "7022 AC", first_radial = 22709 N, second_radial = 1635 N, axial = -5655 N }
  shaft = shaft_loads { span = 300 mm, loads = [{ n = 1, at = -40 mm, up = 1 kN, side = 0 kN, turn = 0 Nm }, { n = 2, at = 80 mm, up = -3 kN, side = 2 kN, turn = -60 Nm }, { n = 3, at = 210 mm, up = 4 kN, side = 5 kN, turn = 90 Nm }, { n = 4, at = 350 mm, up = -2 kN, side = -1 kN, turn = 10 Nm }] }
  pull = pull_torque { pull = 28400 N, velocity = 0.32979 mps, travel = 11 * 125 mm, efficiency = 0.83 }
  table = power_table { shafts = [{ n = 1, power = 5.5 kW, speed = 960 rpm, torque = 54.71 Nm, efficiency = 0.96 }, { n = 2, power = 5.28 kW, speed = 240 rpm, torque = 210.1 Nm, efficiency = 1 }] }
  teeth = gear_strength { torque = 54.71 Nm, module = 3 mm, teeth = 20, mate_teeth = 80, width = 50 mm, hardness = 230, turns = 10000000, contact_share = 0.5, root_share = 0.1 }
  wheel = worm_strength { torque = 850 Nm, speed = 970 rpm, hours = 16000 h, module = 6 mm, teeth = 40, starts = 2, q = 12.5, shift = 5 / 12, width = 65 mm, metal = "CuSn10P mould", peak = 1.5, contact_share = 0.5, root_share = 0.25 }
  small = key_limits { d = 80 mm }
  tight = key_limits { d = 30 mm, hold = "tight" }
  loose = key_limits { d = 110 mm, hold = "free" }
  motor = motor_rating { power = 11 kW, poles = 4 }
  frame = motor_size { frame = motor.frame }
  life = bearing_life { size = "32022 X", speed = 45 rpm, radial = 20 kN, axial = 13 kN, hours = 1 h, shock = 1, peak = 1.5 }
}
"#;

#[test]
fn loads_that_change_and_shafts_match_a_separate_calculation() {
    let file = written(&folder("duty"), "duty.arcl", DUTY);
    let wanted = [
        ("ball", "load", 24651.0, "N"),
        ("ball", "peak", 1.15208, ""),
        ("mixed", "load", 318.092, "Nm"),
        ("mixed", "speed", 22.3077, "rpm"),
        ("pair", "first_axial", 11350.7, "N"),
        ("pair", "second_axial", 5695.66, "N"),
        ("back", "first_axial", 15442.1, "N"),
        ("back", "second_axial", 21097.1, "N"),
        ("shaft", "left", 3151.01, "N"),
        ("shaft", "right", 2885.98, "N"),
        ("shaft", "moment", 464.762, "Nm"),
        ("pull", "torque", 6215.0, "Nm"),
        ("pull", "speed", 14.3908, "rpm"),
        ("pull", "motor_power", 11.2844, "kW"),
        ("teeth", "contact_life", 1.1902, ""),
        ("teeth", "root_life", 1.19217, ""),
        ("wheel", "life", 0.899761, ""),
        ("wheel", "root_life", 0.761309, ""),
        ("small.key", "low", -52.0, "um"),
        ("small.shaft", "low", -52.0, "um"),
        ("small.hub", "high", 26.0, "um"),
        ("small", "shaft_depth_high", 9.2, "mm"),
        ("small", "hub_across_high", 85.6, "mm"),
        ("tight.shaft", "low", -51.0, "um"),
        ("tight.hub", "high", -15.0, "um"),
        ("loose.hub", "low", 65.0, "um"),
        ("loose.hub", "high", 149.0, "um"),
        ("motor", "speed", 1455.0, "rpm"),
        ("motor", "torque", 72.194, "Nm"),
        ("frame", "shaft_d", 42.0, "mm"),
        ("life", "load", 26.07, "kN"),
        ("life", "still", 30.0, "kN"),
        ("life", "life", 801003.6, "h"),
    ];
    values_are(&file, "duty", &wanted);
}

#[test]
fn tables_that_do_not_add_up_fail() {
    for (old, new, why) in [
        (
            "torque = 210.1 Nm",
            "torque = 171.3 Nm",
            "a torque does not fit its power and speed",
        ),
        (
            "power = 5.28 kW",
            "power = 4.3 kW",
            "a power does not follow from the shaft before it",
        ),
        (
            "{ n = 2, load = 5680 N, time = 15 s, speed = 45 rpm }",
            "{ n = 2, load = 5680 N, time = 15 s }",
            "give every step with a load its speed, without a sign",
        ),
        (
            "first = \"32310\"",
            "first = \"6310\"",
            "push back on each other",
        ),
    ] {
        assert!(DUTY.contains(old), "{old}");
        let file = written(&folder("sums"), "duty.arcl", &DUTY.replace(old, new));
        let (code, text) = arc(&["verify", &file]);
        assert_eq!(code, 1, "{text}");
        assert!(text.contains(why), "{why}\n{text}");
    }
}

const SCREW: &str = r#"arc 0.1.0

use std/lead
use std/motor

part screws {
  slow = motor_rating { power = 3 kW, poles = 6 }
  frame = motor_size { frame = slow.frame }
  clamp = screw_torque { d = 12 mm, pitch = 2 mm, force = 4 kN, friction = 0.12, collar_d = 12 mm, collar_friction = 0.25 }
  small = lead_size { size = "Tr8x1.5" }
  middle = lead_size { size = "Tr30x6" }
  large = lead_size { size = "Tr60x9" }
}
"#;

#[test]
fn screws_and_motors_give_the_numbers_of_their_sources() {
    let file = written(&folder("screw"), "screws.arcl", SCREW);
    let wanted = [
        ("small", "pitch_d", 7.25, "mm"),
        ("small", "minor_d", 6.2, "mm"),
        ("small", "groove_d", 8.3, "mm"),
        ("middle", "pitch_d", 27.0, "mm"),
        ("middle", "minor_d", 23.0, "mm"),
        ("middle", "groove_d", 31.0, "mm"),
        ("large", "pitch_d", 55.5, "mm"),
        ("large", "minor_d", 50.0, "mm"),
        ("large", "bore_d", 51.0, "mm"),
        ("slow", "torque", 30.1559, "Nm"),
        ("frame", "height", 132.0, "mm"),
        ("frame", "along", 140.0, "mm"),
        ("frame", "shaft_d", 38.0, "mm"),
    ];
    values_are(&file, "screws", &wanted);
    let (_, rows) = arc(&["read", &file, "screws.clamp.raise", "--json"]);
    let rows: Vec<Value> = serde_json::from_str(&rows).unwrap();
    let raise = rows[0]["value"].as_f64().unwrap();
    let amie_c_clamp = 10.033;
    assert!((raise / amie_c_clamp - 1.0).abs() < 1e-3, "{raise}");
}

#[test]
fn worm_and_bevel_teeth_give_the_numbers_of_a_separate_calculation() {
    let file = written(&folder("teeth"), "teeth.arcl", TEETH);
    let wanted = [
        ("fast.mesh", "centre", 160.0, "mm"),
        ("fast.mesh", "slip", 4.1086, "mps"),
        ("fast.mesh", "efficiency", 0.820345, ""),
        ("fast.mesh", "torque_in", 51.8075, "Nm"),
        ("fast.mesh", "loss", 0.945435, "kW"),
        ("fast", "contact", 230.52, "MPa"),
        ("fast", "contact_limit", 206.386, "MPa"),
        ("fast", "least_centre", 172.241, "mm"),
        ("fast", "root", 24.3489, "MPa"),
        ("fast", "root_limit", 55.3102, "MPa"),
        ("force", "wheel_tangential", 7083.3, "N"),
        ("force", "wheel_axial", 1230.43, "N"),
        ("force", "radial", 2587.09, "N"),
        ("heat", "oil", 99.9848, ""),
        ("slow.mesh", "efficiency", 0.653348, ""),
        ("slow", "contact", 190.98, "MPa"),
        ("slow", "contact_limit", 225.872, "MPa"),
        ("slow", "root", 13.8651, "MPa"),
        ("cone", "cone_distance", 145.46, "mm"),
        ("cone", "contact", 437.675, "MPa"),
        ("cone", "least_cone", 148.549, "mm"),
        ("cone", "root", 60.4507, "MPa"),
        ("push", "tangential", 2408.4, "N"),
        ("push", "radial", 831.61, "N"),
        ("push", "axial", 277.2, "N"),
    ];
    values_are(&file, "teeth", &wanted);
}

#[test]
fn weak_or_hot_teeth_fail_with_a_way_out() {
    let file = written(&folder("weak"), "teeth.arcl", TEETH);
    let (code, text) = arc(&["verify", &file]);
    assert_eq!(code, 1, "{text}");
    for part in [
        "contact (230.518 MPa)",
        "take a larger module or a better bronze",
        "the oil gets too hot",
        "the load can turn the worm back",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
}

#[test]
fn an_overloaded_method_fails_with_its_gap() {
    let text = CASES.replace("9000 h", "40000 h");
    let file = written(&folder("gap"), "cases.arcl", &text);
    let (code, text) = arc(&["verify", &file]);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("life (27877.5 h) >= hours (40000 h)"),
        "{text}"
    );
}

#[test]
fn the_report_holds_needs_sources_and_the_numbers_of_the_design() {
    let place = folder("report");
    let file = written(&place, "cases.arcl", CASES);
    let job = "---\ntype: job\nstatus: open\n---\n# Test \"rig\"\n\n| Need | Must hold |\n| --- | --- |\n| N1 | runs on `cases.power` |\n\n## Open\n\n- who pays?\n";
    written(&place, "job.md", job);
    let (code, text) = arc(&["render", &file, "--to", "typ"]);
    assert_eq!(code, 0, "{text}");
    let report = fs::read_to_string(place.join("cases.dossier.typ")).unwrap();
    for part in [
        "Test \\\"rig\\\"",
        "#value(\"cases.power\", \"5.5\u{a0}kW\")",
        "two years in two shifts",
        "#sources(\"",
        "\"ISO 281\", ",
        "$L_(h)$",
        "\"27878\" thin \"h\" \u{2265} \"9000\" thin \"h\"",
        "who pays?",
    ] {
        assert!(report.contains(part), "{part}\n{report}");
    }
}

#[test]
fn the_calculation_guide_passes_its_own_check() {
    let (_, guide) = arc(&["--skill", "calc", "all"]);
    let place = folder("guide");
    let mut seen = 0;
    for block in guide.split("```arcl\n").skip(1) {
        let text = block.split("```").next().unwrap();
        seen += 1;
        let file = written(&place, &format!("text{seen}.arcl"), text);
        let (code, said) = arc(&["verify", &file]);
        assert_eq!(code, 0, "{said}");
    }
    assert_eq!(seen, 5);
}

#[test]
fn plain_words_find_a_method() {
    for (words, name) in [
        ("bearing life", "bearing_life {"),
        ("bolt strength", "bolt_strength {"),
        ("beam sag", "beam_load {"),
        ("press fit", "press_fit {"),
        ("tooth pitting", "gear_strength {"),
        ("worm heat", "worm_heat {"),
        ("bevel strength", "bevel_strength {"),
    ] {
        let (_, text) = arc(&["search", words]);
        assert!(text.contains(name), "{words}: {text}");
    }
}
