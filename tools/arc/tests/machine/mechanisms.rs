use std::f64::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const MECHANISMS: [(&str, &str, &str); 10] = [
    (
        "rack",
        "rack",
        "rack_pinion { module = 2 mm, pinion_teeth = 20, stroke = 60 mm, face_width = 16 mm, torque = 10 Nm }",
    ),
    (
        "fourbar",
        "fourbar",
        "fourbar { ground = 100 mm, crank = 30 mm, coupler = 80 mm, rocker = 70 mm, theta = 60 deg, width = 16 mm, thickness = 6 mm, pin_d = 6 mm }",
    ),
    (
        "crank",
        "crank",
        "crank { crank_r = 25 mm, rod_l = 80 mm, offset = 0 mm, theta = 45 deg, piston_d = 32 mm, pin_d = 8 mm }",
    ),
    (
        "yoke",
        "yoke",
        "yoke { crank_r = 25 mm, pin_d = 8 mm, theta = 30 deg, bar_width = 20 mm, thickness = 8 mm, omega = 10 rad/s }",
    ),
    (
        "cam",
        "cam",
        "cam { base_r = 35 mm, lift = 12 mm, rise_angle = 90 deg, roller_r = 8 mm, thickness = 10 mm, bore = 16 mm }",
    ),
    (
        "geneva",
        "geneva",
        "geneva { slots = 4, center_dist = 80 mm, pin_d = 8 mm, thickness = 8 mm, bore = 12 mm }",
    ),
    (
        "ratchet",
        "ratchet",
        "ratchet { pitch_d = 60 mm, teeth = 16, width = 10 mm, bore = 16 mm, pawl_len = 20 mm }",
    ),
    (
        "pantograph",
        "pantograph",
        "pantograph { short_arm = 40 mm, long_arm = 80 mm, theta = 45 deg, width = 12 mm, thickness = 6 mm, pin_d = 5 mm }",
    ),
    (
        "toggle",
        "toggle",
        "toggle { link_a = 60 mm, link_b = 60 mm, lock_angle = 2 deg, input_force = 100 N, width = 16 mm, thickness = 6 mm, pin_d = 6 mm }",
    ),
    (
        "tackle",
        "tackle",
        "tackle { rope_d = 8 mm, falls = 4, load = 10 kN, sheave_d = 160 mm }",
    ),
];

fn run(args: &[&str]) -> (bool, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_arc"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap();
    let text = [done.stdout, done.stderr].concat();
    (done.status.success(), String::from_utf8(text).unwrap())
}

fn design(name: &str, module: &str, call: &str) -> String {
    let path: PathBuf = crate::place::own(module_path!()).join(format!("mech_{name}.arcl"));
    let text = format!("arc 0.1.0\n\nuse std/{module}\n\npart {name} {{\n  m = {call}\n}}\n");
    fs::write(&path, text).unwrap();
    path.to_str().unwrap().to_owned()
}

fn read_value(file: &str, expr: &str) -> Value {
    let (pass, text) = run(&["read", file, expr, "--json"]);
    assert!(pass, "{expr}\n{text}");
    let rows: Vec<Value> = serde_json::from_str(&text).unwrap();
    rows[0]["value"].clone()
}

fn read_f64(file: &str, expr: &str) -> f64 {
    read_value(file, expr).as_f64().unwrap()
}

fn near(actual: f64, expected: f64, tol: f64, label: &str) {
    let scale = expected.abs().max(1.0);
    assert!(
        (actual - expected).abs() <= tol * scale,
        "{label}: got {actual}, expected {expected}"
    );
}

#[test]
fn all_ten_mechanisms_are_formatted_cleanly() {
    for (name, _, _) in MECHANISMS {
        let kind = if name == "pantograph" {
            "robots"
        } else {
            "parts"
        };
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../std")
            .join(kind)
            .join(format!("{name}.arcl"));
        let text = fs::read_to_string(&path).unwrap();
        let neat = arc_syntax::format(&arc_syntax::Source::new(
            path.to_str().unwrap(),
            text.clone(),
        ));
        assert_eq!(text, neat, "{name}.arcl is not formatted cleanly");
    }
}

#[test]
fn all_ten_mechanisms_verify_weigh_and_render() {
    for (name, module, call) in MECHANISMS {
        let file = design(&format!("ok_{name}"), module, call);
        let (pass, text) = run(&["verify", &file]);
        assert!(pass, "{name} verify failed:\n{text}");
        assert!(text.contains(" 0 clashes"), "{name} had clashes:\n{text}");

        let vol = read_f64(&file, &format!("ok_{name}.volume"));
        assert!(
            vol.is_finite() && vol > 0.0,
            "{name} non-positive volume: {vol}"
        );

        let svg = file.replace(".arcl", ".svg");
        let (pass, text) = run(&["render", &file, "--to", "svg", "-o", &svg]);
        assert!(pass, "{name} svg render failed:\n{text}");
        assert!(fs::read_to_string(&svg).unwrap().contains("<svg"), "{name}");
    }
}

#[test]
fn negative_checks_reject_invalid_designs() {
    let cases = [
        (
            "rack_undercut",
            "rack",
            "rack_pinion { module = 2 mm, pinion_teeth = 12, stroke = 40 mm, face_width = 16 mm, torque = 10 Nm }",
            "undercutting",
        ),
        (
            "rack_14_5_undercut",
            "rack",
            "rack_pinion { module = 2 mm, pinion_teeth = 20, pressure_angle = 14.5 deg, stroke = 40 mm, face_width = 16 mm, torque = 10 Nm }",
            "undercutting",
        ),
        (
            "fourbar_bad_mu_at_extreme",
            "fourbar",
            "fourbar { ground = 100 mm, crank = 45 mm, coupler = 80 mm, rocker = 70 mm, theta = 90 deg, width = 16 mm, thickness = 6 mm, pin_d = 6 mm }",
            "transmission angle",
        ),
        (
            "fourbar_open_loop",
            "fourbar",
            "fourbar { ground = 100 mm, crank = 10 mm, coupler = 10 mm, rocker = 10 mm, theta = 60 deg, width = 10 mm, thickness = 4 mm, pin_d = 4 mm }",
            "close into a loop",
        ),
        (
            "fourbar_bad_mu",
            "fourbar",
            "fourbar { ground = 100 mm, crank = 45 mm, coupler = 80 mm, rocker = 70 mm, theta = 180 deg, width = 16 mm, thickness = 6 mm, pin_d = 6 mm }",
            "transmission angle",
        ),
        (
            "crank_bad_ratio",
            "crank",
            "crank { crank_r = 30 mm, rod_l = 60 mm, offset = 0 mm, theta = 45 deg, piston_d = 32 mm, pin_d = 8 mm }",
            "0.4",
        ),
        (
            "crank_offset_short",
            "crank",
            "crank { crank_r = 20 mm, rod_l = 50 mm, offset = 35 mm, theta = 45 deg, piston_d = 32 mm, pin_d = 8 mm }",
            "offset",
        ),
        (
            "yoke_small_crank",
            "yoke",
            "yoke { crank_r = 6 mm, pin_d = 8 mm, theta = 30 deg, bar_width = 20 mm, thickness = 8 mm }",
            "crank radius",
        ),
        (
            "cam_undercut",
            "cam",
            "cam { base_r = 12 mm, lift = 30 mm, rise_angle = 40 deg, roller_r = 20 mm, thickness = 10 mm, bore = 10 mm }",
            "undercut",
        ),
        (
            "cam_pressure",
            "cam",
            "cam { base_r = 20 mm, lift = 20 mm, rise_angle = 45 deg, roller_r = 5 mm, thickness = 10 mm, bore = 10 mm }",
            "pressure angle",
        ),
        (
            "cam_thin_hub",
            "cam",
            "cam { base_r = 10 mm, lift = 5 mm, rise_angle = 120 deg, roller_r = 4 mm, thickness = 8 mm, bore = 18 mm }",
            "3 mm wall",
        ),
        (
            "geneva_two_slots",
            "geneva",
            "geneva { slots = 2, center_dist = 80 mm, pin_d = 8 mm, thickness = 8 mm, bore = 12 mm }",
            "at least 3 slots",
        ),
        (
            "geneva_fractional_slots",
            "geneva",
            "geneva { slots = 4.5, center_dist = 80 mm, pin_d = 8 mm, thickness = 8 mm, bore = 12 mm }",
            "integer",
        ),
        (
            "geneva_slot_overlap",
            "geneva",
            "geneva { slots = 3, center_dist = 80 mm, pin_d = 12 mm, thickness = 8 mm, bore = 4 mm }",
            "overlap",
        ),
        (
            "ratchet_few_teeth",
            "ratchet",
            "ratchet { pitch_d = 60 mm, teeth = 4, width = 10 mm, bore = 16 mm, pawl_len = 20 mm }",
            "at least 6 teeth",
        ),
        (
            "ratchet_slip",
            "ratchet",
            "ratchet { pitch_d = 60 mm, teeth = 16, width = 10 mm, bore = 16 mm, pawl_len = 20 mm, friction = 0.1, rake_angle = 12 deg }",
            "friction angle",
        ),
        (
            "pantograph_bad_arms",
            "pantograph",
            "pantograph { short_arm = 60 mm, long_arm = 40 mm, theta = 45 deg, width = 12 mm, thickness = 6 mm, pin_d = 5 mm }",
            "long arm",
        ),
        (
            "toggle_zero_angle",
            "toggle",
            "toggle { link_a = 60 mm, link_b = 60 mm, lock_angle = 0 deg, input_force = 100 N, width = 16 mm, thickness = 6 mm, pin_d = 6 mm }",
            "positive",
        ),
        (
            "toggle_large_angle",
            "toggle",
            "toggle { link_a = 60 mm, link_b = 60 mm, lock_angle = 15 deg, input_force = 100 N, width = 16 mm, thickness = 6 mm, pin_d = 6 mm }",
            "10 degrees",
        ),
        (
            "toggle_short_link_b",
            "toggle",
            "toggle { link_a = 80 mm, link_b = 10 mm, lock_angle = 10 deg, input_force = 100 N, width = 16 mm, thickness = 6 mm, pin_d = 6 mm }",
            "too short",
        ),
        (
            "tackle_too_many_falls",
            "tackle",
            "tackle { rope_d = 8 mm, falls = 13, load = 10 kN, sheave_d = 160 mm }",
            "12 falls",
        ),
        (
            "tackle_wire_small_sheave",
            "tackle",
            "tackle { rope_d = 10 mm, falls = 4, load = 10 kN, sheave_d = 120 mm, rope_kind = \"wire\" }",
            "too small",
        ),
        (
            "tackle_fiber_small_sheave",
            "tackle",
            "tackle { rope_d = 10 mm, falls = 4, load = 5 kN, sheave_d = 60 mm, rope_kind = \"fiber\" }",
            "too small",
        ),
        (
            "tackle_one_fall",
            "tackle",
            "tackle { rope_d = 8 mm, falls = 1, load = 5 kN, sheave_d = 160 mm }",
            "at least 2 falls",
        ),
    ];

    for (name, module, call, expected) in cases {
        let file = design(&format!("bad_{name}"), module, call);
        let (pass, text) = run(&["verify", &file]);
        assert!(!pass, "{name} should have failed:\n{text}");
        assert!(
            text.to_lowercase().contains(&expected.to_lowercase()),
            "{name} missing `{expected}` in:\n{text}"
        );
    }
}

#[test]
fn numerical_identities_hold_for_all_mechanisms() {
    let rack = design(
        "id_rack",
        "rack",
        "rack_pinion { module = 2 mm, pinion_teeth = 20, stroke = 60 mm, face_width = 16 mm, torque = 10 Nm }",
    );
    let pitch_d = read_f64(&rack, "id_rack.m.pitch_d");
    near(pitch_d, 40.0, 1e-6, "rack pitch_d");
    let force = read_f64(&rack, "id_rack.m.force");
    near(force, 500.0, 1e-6, "rack force 2T/d");
    let h_pitch = read_f64(&rack, "id_rack.m.h_pitch");
    let center_dist = read_f64(&rack, "id_rack.m.center_dist");
    near(
        center_dist,
        pitch_d / 2.0 + h_pitch,
        1e-6,
        "rack center_dist",
    );
    let rack_len = read_f64(&rack, "id_rack.m.rack_length");
    assert!(rack_len >= 60.0 + pitch_d);

    let fourbar = design(
        "id_fourbar",
        "fourbar",
        "fourbar { ground = 100 mm, crank = 30 mm, coupler = 80 mm, rocker = 70 mm, theta = 60 deg, width = 16 mm, thickness = 6 mm, pin_d = 6 mm }",
    );
    assert_eq!(
        read_value(&fourbar, "id_fourbar.m.is_grashof").as_bool(),
        Some(true)
    );
    let diag = (100.0_f64 - 30.0 * (60.0_f64.to_radians()).cos())
        .hypot(30.0 * (60.0_f64.to_radians()).sin());
    let mu_rad = ((80.0_f64 * 80.0 + 70.0 * 70.0 - diag * diag) / (2.0 * 80.0 * 70.0)).acos();
    let mu_expected = mu_rad.min(PI - mu_rad).to_degrees();
    near(
        read_f64(&fourbar, "id_fourbar.m.mu"),
        mu_expected,
        1e-4,
        "fourbar mu",
    );

    let crank = design(
        "id_crank",
        "crank",
        "crank { crank_r = 25 mm, rod_l = 80 mm, offset = 0 mm, theta = 60 deg, piston_d = 32 mm, pin_d = 8 mm }",
    );
    near(
        read_f64(&crank, "id_crank.m.stroke"),
        50.0,
        1e-6,
        "crank stroke 2r",
    );
    let expected_beta = (25.0_f64 * (60.0_f64.to_radians()).sin() / 80.0).asin();
    let expected_x = 25.0_f64 * (60.0_f64.to_radians()).cos() + 80.0 * expected_beta.cos();
    near(
        read_f64(&crank, "id_crank.m.x"),
        expected_x,
        1e-5,
        "crank piston x",
    );

    let yoke = design(
        "id_yoke",
        "yoke",
        "yoke { crank_r = 25 mm, pin_d = 8 mm, slot_clearance = 0.05 mm, theta = 60 deg, bar_width = 20 mm, thickness = 8 mm, omega = 10 rad/s }",
    );
    near(
        read_f64(&yoke, "id_yoke.m.slot_w"),
        8.05,
        1e-6,
        "yoke slot_w",
    );
    near(
        read_f64(&yoke, "id_yoke.m.x"),
        12.5,
        1e-5,
        "yoke harmonic x",
    );
    near(
        read_f64(&yoke, "id_yoke.m.a_max"),
        2500.0,
        1e-5,
        "yoke a_max",
    );

    let cam = design(
        "id_cam",
        "cam",
        "cam { base_r = 35 mm, lift = 12 mm, rise_angle = 90 deg, roller_r = 8 mm, thickness = 10 mm, bore = 16 mm }",
    );
    near(
        read_f64(&cam, "id_cam.m.pitch_r"),
        43.0,
        1e-6,
        "cam pitch_r",
    );

    let geneva = design(
        "id_geneva",
        "geneva",
        "geneva { slots = 4, center_dist = 80 mm, pin_d = 8 mm, thickness = 8 mm, bore = 12 mm }",
    );
    let expected_crank_r = 80.0 * (PI / 4.0).sin();
    let expected_wheel_r = (80.0_f64 * 80.0 - expected_crank_r * expected_crank_r).sqrt();
    near(
        read_f64(&geneva, "id_geneva.m.crank_r"),
        expected_crank_r,
        1e-5,
        "geneva crank_r",
    );
    near(
        read_f64(&geneva, "id_geneva.m.wheel_r"),
        expected_wheel_r,
        1e-5,
        "geneva wheel_r",
    );
    near(
        read_f64(&geneva, "id_geneva.m.index_ratio"),
        0.25,
        1e-6,
        "geneva index_ratio",
    );

    let ratchet = design(
        "id_ratchet",
        "ratchet",
        "ratchet { pitch_d = 60 mm, teeth = 16, width = 10 mm, bore = 16 mm, pawl_len = 20 mm, friction = 0.15 }",
    );
    near(
        read_f64(&ratchet, "id_ratchet.m.circ_pitch"),
        PI * 60.0 / 16.0,
        1e-5,
        "ratchet circ_pitch",
    );

    let panto = design(
        "id_panto",
        "pantograph",
        "pantograph { short_arm = 40 mm, long_arm = 80 mm, theta = 45 deg, width = 12 mm, thickness = 6 mm, pin_d = 5 mm }",
    );
    near(
        read_f64(&panto, "id_panto.m.scale"),
        3.0,
        1e-6,
        "pantograph scale",
    );
    near(
        read_f64(&panto, "id_panto.m.max_reach"),
        240.0,
        1e-6,
        "pantograph max_reach",
    );

    let toggle = design(
        "id_toggle",
        "toggle",
        "toggle { link_a = 60 mm, link_b = 60 mm, lock_angle = 2 deg, input_force = 100 N, width = 16 mm, thickness = 6 mm, pin_d = 6 mm }",
    );
    let expected_ma = 1.0 / (2.0 * 2.0_f64.to_radians().tan());
    near(
        read_f64(&toggle, "id_toggle.m.ma"),
        expected_ma,
        1e-4,
        "toggle ma",
    );
    near(
        read_f64(&toggle, "id_toggle.m.clamp_force"),
        100.0 * expected_ma,
        1e-4,
        "toggle clamp_force",
    );

    let tackle = design(
        "id_tackle",
        "tackle",
        "tackle { rope_d = 8 mm, falls = 4, load = 10 kN, sheave_d = 160 mm, efficiency = 0.96 }",
    );
    let expected_tackle_ma = 0.96_f64 * (1.0 - 0.96_f64.powi(4)) / (1.0 - 0.96_f64);
    near(
        read_f64(&tackle, "id_tackle.m.ma"),
        expected_tackle_ma,
        1e-5,
        "tackle ma",
    );
    near(
        read_f64(&tackle, "id_tackle.m.pull"),
        10.0 / expected_tackle_ma,
        1e-5,
        "tackle pull",
    );

    let tackle_ideal = design(
        "id_tackle_ideal",
        "tackle",
        "tackle { rope_d = 8 mm, falls = 4, load = 10 kN, sheave_d = 160 mm, efficiency = 1 }",
    );
    near(
        read_f64(&tackle_ideal, "id_tackle_ideal.m.ma"),
        4.0,
        1e-6,
        "tackle ideal ma",
    );

    let rack_25 = design(
        "ok_rack_25_14",
        "rack",
        "rack_pinion { module = 2 mm, pinion_teeth = 14, pressure_angle = 25 deg, stroke = 40 mm, face_width = 16 mm, torque = 10 Nm }",
    );
    let (pass, text) = run(&["verify", &rack_25]);
    assert!(pass, "25 deg 14t rack should pass:\n{text}");

    let cam_wide = design(
        "ok_cam_wide",
        "cam",
        "cam { base_r = 35 mm, lift = 12 mm, rise_angle = 135 deg, roller_r = 8 mm, thickness = 10 mm, bore = 16 mm }",
    );
    let (pass, text) = run(&["verify", &cam_wide]);
    assert!(pass, "wide rise_angle cam should verify:\n{text}");
    assert!(text.contains(" 0 clashes"), "wide cam clashes:\n{text}");
    let alpha_max = read_f64(&cam_wide, "ok_cam_wide.m.alpha_max");
    let beta = 135.0_f64.to_radians();
    let alpha_mid = ((2.0 * 12.0 / beta) / (43.0 + 6.0)).atan().to_degrees();
    assert!(
        alpha_max >= alpha_mid,
        "alpha_max {alpha_max} should be >= midpoint {alpha_mid}"
    );
    let rho_min = read_f64(&cam_wide, "ok_cam_wide.m.rho_min");
    let rho_convex = read_f64(&cam_wide, "ok_cam_wide.m.rho_convex");
    let rho_concave = read_f64(&cam_wide, "ok_cam_wide.m.rho_concave");
    assert!(rho_min <= rho_convex + 1e-6 && rho_min <= rho_concave + 1e-6);

    let toggle_asym = design(
        "id_toggle_asym",
        "toggle",
        "toggle { link_a = 60 mm, link_b = 80 mm, lock_angle = 4 deg, input_force = 100 N, width = 16 mm, thickness = 6 mm, pin_d = 6 mm }",
    );
    let (pass, text) = run(&["verify", &toggle_asym]);
    assert!(pass, "asymmetric toggle verify failed:\n{text}");
    let alpha = 4.0_f64.to_radians();
    let beta_t = ((60.0_f64 / 80.0) * alpha.sin()).asin();
    let expected_asym_ma = 1.0 / (alpha.tan() + beta_t.tan());
    near(
        read_f64(&toggle_asym, "id_toggle_asym.m.ma"),
        expected_asym_ma,
        1e-5,
        "toggle asym ma",
    );
}
