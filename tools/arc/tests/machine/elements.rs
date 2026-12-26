use std::f64::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const ELEMENTS: [(&str, &str, &str); 11] = [
    (
        "journal",
        "journal",
        "journal { shaft_d = 50 mm, width = 50 mm, clearance_ratio = 0.0015, radial_load = 4 kN, speed = 1500 rpm, viscosity = 0.04 }",
    ),
    (
        "bolt_group",
        "group",
        "bolt_group { nx = 2, ny = 2, pitch_x = 80 mm, pitch_y = 60 mm, bolt_d = 16 mm, force = 12 kN, ecc_x = 120 mm, ecc_y = 0 mm, allow_shear = 90 MPa }",
    ),
    (
        "weld_c",
        "group",
        "weld_group { leg = 8 mm, width = 100 mm, height = 150 mm, force = 20 kN, ecc = 150 mm, allow_tau = 100 MPa, shape = \"C\" }",
    ),
    (
        "weld_box",
        "group",
        "weld_group { leg = 6 mm, width = 100 mm, height = 150 mm, force = 20 kN, ecc = 150 mm, allow_tau = 100 MPa, shape = \"box\" }",
    ),
    (
        "bolted_stiffness",
        "group",
        "bolted_stiffness { bolt_d = 16 mm, grip = 40 mm, preload = 60 kN, ext_load = 25 kN, proof_stress = 600 MPa }",
    ),
    (
        "disc_clutch",
        "clutch",
        "disc_clutch { outside = 200 mm, id = 120 mm, faces = 2, friction = 0.3, clamp_force = 5 kN, torque = 200 Nm, allow_p = 0.3 MPa }",
    ),
    (
        "cardan_joint",
        "clutch",
        "cardan_joint { shaft_d = 30 mm, yoke_r = 40 mm, pin_d = 16 mm, angle = 20 deg, torque = 300 Nm, allow_shear = 80 MPa }",
    ),
    (
        "disc_brake",
        "brake",
        "disc_brake { disc_d = 300 mm, pad_r_out = 140 mm, pad_r_in = 100 mm, friction = 0.38, clamp_force = 6 kN, torque = 500 Nm, stop_energy = 150 kJ, disc_mass = 5 kg, max_temp_rise = 150 K }",
    ),
    (
        "band_brake",
        "brake",
        "band_brake { drum_d = 250 mm, band_w = 70 mm, wrap_angle = 240 deg, friction = 0.35, torque = 400 Nm, allow_p = 0.5 MPa }",
    ),
    (
        "hertz_cylinder",
        "hertz",
        "hertz_cylinder { load = 5 kN, length = 30 mm, r1 = 25 mm, r2 = 50 mm, allow_hertz = 1200 MPa }",
    ),
    (
        "fatigue_check",
        "hertz",
        "fatigue_check { sigma_a = 120 MPa, sigma_m = 100 MPa, se = 300 MPa, su = 700 MPa, sy = 500 MPa, min_sf = 1.5 }",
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
    let path: PathBuf = crate::place::own(module_path!()).join(format!("elem_{name}.arcl"));
    let text = format!("arc 0.1.0\n\nuse std/{module}\n\npart {name} {{\n  m = {call}\n}}\n");
    fs::write(&path, text).unwrap();
    path.to_str().unwrap().to_owned()
}

fn read_f64(file: &str, expr: &str) -> f64 {
    let (pass, text) = run(&["read", file, expr, "--json"]);
    assert!(pass, "{expr}\n{text}");
    let rows: Vec<Value> = serde_json::from_str(&text).unwrap();
    rows[0]["value"].as_f64().unwrap()
}

fn near(actual: f64, expected: f64, tol: f64, label: &str) {
    let scale = expected.abs().max(1.0);
    assert!(
        (actual - expected).abs() <= tol * scale,
        "{label}: got {actual}, expected {expected}"
    );
}

#[test]
fn element_modules_are_formatted_cleanly() {
    for name in ["journal", "group", "clutch", "brake", "hertz", "rating"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../std/parts")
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
fn all_element_parts_verify_weigh_and_render() {
    for (name, module, call) in ELEMENTS {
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
fn negative_checks_reject_unsafe_element_designs() {
    let cases = [
        (
            "journal_high_p",
            "journal",
            "journal { shaft_d = 30 mm, width = 20 mm, radial_load = 10 kN, speed = 1500 rpm, viscosity = 0.04 }",
            "mean bearing pressure",
        ),
        (
            "journal_high_pv",
            "journal",
            "journal { shaft_d = 50 mm, width = 50 mm, radial_load = 12 kN, speed = 3000 rpm, viscosity = 0.08, allow_pv = 12 }",
            "pv factor",
        ),
        (
            "journal_thin_film",
            "journal",
            "journal { shaft_d = 50 mm, width = 50 mm, clearance_ratio = 0.0015, radial_load = 15 kN, speed = 100 rpm, viscosity = 0.005, roughness_sum = 0.005 mm }",
            "minimum oil film thickness",
        ),
        (
            "bolt_group_overstress",
            "group",
            "bolt_group { nx = 2, ny = 2, pitch_x = 60 mm, pitch_y = 60 mm, bolt_d = 10 mm, force = 20 kN, ecc_x = 180 mm, allow_shear = 90 MPa }",
            "corner bolt shear",
        ),
        (
            "bolt_group_pitch",
            "group",
            "bolt_group { nx = 2, ny = 2, pitch_x = 20 mm, pitch_y = 60 mm, bolt_d = 16 mm, force = 2 kN, ecc_x = 50 mm }",
            "horizontal bolt pitch",
        ),
        (
            "bolt_group_single",
            "group",
            "bolt_group { nx = 1, ny = 1, pitch_x = 50 mm, pitch_y = 50 mm, bolt_d = 12 mm, force = 2 kN, ecc_x = 50 mm }",
            "at least 2 bolts",
        ),
        (
            "weld_overstress",
            "group",
            "weld_group { leg = 4 mm, width = 80 mm, height = 100 mm, force = 50 kN, ecc = 200 mm, allow_tau = 100 MPa }",
            "fillet weld shear",
        ),
        (
            "weld_bad_shape",
            "group",
            "weld_group { leg = 6 mm, width = 100 mm, height = 120 mm, force = 10 kN, ecc = 100 mm, shape = \"L\" }",
            "C or box",
        ),
        (
            "bolted_separation",
            "group",
            "bolted_stiffness { bolt_d = 16 mm, grip = 40 mm, preload = 20 kN, ext_load = 40 kN, proof_stress = 600 MPa }",
            "separates",
        ),
        (
            "bolted_yield",
            "group",
            "bolted_stiffness { bolt_d = 12 mm, grip = 40 mm, preload = 58 kN, ext_load = 20 kN, proof_stress = 600 MPa }",
            "90 percent of proof strength",
        ),
        (
            "clutch_slip",
            "clutch",
            "disc_clutch { outside = 200 mm, id = 120 mm, faces = 2, friction = 0.3, clamp_force = 3 kN, torque = 250 Nm }",
            "torque capacity",
        ),
        (
            "clutch_pressure",
            "clutch",
            "disc_clutch { outside = 140 mm, id = 110 mm, faces = 2, friction = 0.3, clamp_force = 8 kN, torque = 100 Nm, allow_p = 0.3 MPa }",
            "contact pressure",
        ),
        (
            "clutch_ratio",
            "clutch",
            "disc_clutch { outside = 110 mm, id = 100 mm, faces = 2, friction = 0.3, clamp_force = 5 kN, torque = 50 Nm }",
            "1.2 times",
        ),
        (
            "cardan_angle",
            "clutch",
            "cardan_joint { shaft_d = 30 mm, yoke_r = 40 mm, pin_d = 16 mm, angle = 40 deg, torque = 200 Nm }",
            "35 degrees",
        ),
        (
            "cardan_shear",
            "clutch",
            "cardan_joint { shaft_d = 30 mm, yoke_r = 30 mm, pin_d = 10 mm, angle = 15 deg, torque = 500 Nm, allow_shear = 80 MPa }",
            "cross-pin shear",
        ),
        (
            "disc_brake_torque",
            "brake",
            "disc_brake { disc_d = 300 mm, pad_r_out = 140 mm, pad_r_in = 100 mm, clamp_force = 2 kN, torque = 500 Nm, stop_energy = 100 kJ, disc_mass = 5 kg }",
            "torque capacity",
        ),
        (
            "disc_brake_thermal",
            "brake",
            "disc_brake { disc_d = 300 mm, pad_r_out = 140 mm, pad_r_in = 100 mm, clamp_force = 8 kN, torque = 500 Nm, stop_energy = 500 kJ, disc_mass = 4 kg, max_temp_rise = 150 K }",
            "temperature rise",
        ),
        (
            "band_brake_pressure",
            "brake",
            "band_brake { drum_d = 200 mm, band_w = 30 mm, wrap_angle = 200 deg, friction = 0.3, torque = 600 Nm, allow_p = 0.5 MPa }",
            "maximum pressure",
        ),
        (
            "band_brake_wrap",
            "brake",
            "band_brake { drum_d = 250 mm, band_w = 60 mm, wrap_angle = 400 deg, friction = 0.35, torque = 400 Nm }",
            "360 degrees",
        ),
        (
            "hertz_crush",
            "hertz",
            "hertz_cylinder { load = 20 kN, length = 15 mm, r1 = 15 mm, r2 = 20 mm, allow_hertz = 900 MPa }",
            "Hertzian contact stress",
        ),
        (
            "fatigue_goodman_fail",
            "hertz",
            "fatigue_check { sigma_a = 180 MPa, sigma_m = 200 MPa, se = 300 MPa, su = 700 MPa, sy = 500 MPa, min_sf = 1.5 }",
            "Goodman fatigue",
        ),
        (
            "fatigue_yield_fail",
            "hertz",
            "fatigue_check { sigma_a = 120 MPa, sigma_m = 260 MPa, se = 500 MPa, su = 900 MPa, sy = 500 MPa, min_sf = 1.5 }",
            "Langer yield",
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
fn closed_form_physics_matches_textbook_equations() {
    let journal = design(
        "id_journal",
        "journal",
        "journal { shaft_d = 50 mm, width = 50 mm, clearance_ratio = 0.0015, radial_load = 4 kN, speed = 1500 rpm, viscosity = 0.04 }",
    );
    let p_mpa = 4000.0 / (50.0 * 50.0);
    let v_mps = PI * 0.05 * 25.0;
    let pv = p_mpa * v_mps;
    let s = (0.04 * 25.0 / (p_mpa * 1e6)) * (1.0_f64 / 0.0015).powi(2);
    let ecc = 0.17 / (s + 0.17);
    let c_mm = 0.5 * 50.0 * 0.0015;
    let f_p = 2.0 * PI * PI * s * 0.0015;
    let p_loss_kw = f_p * 4000.0 * v_mps / 1000.0;
    near(
        read_f64(&journal, "id_journal.m.p"),
        p_mpa,
        1e-5,
        "journal p",
    );
    near(
        read_f64(&journal, "id_journal.m.v"),
        v_mps,
        1e-5,
        "journal v",
    );
    near(
        read_f64(&journal, "id_journal.m.pv"),
        pv,
        1e-5,
        "journal pv",
    );
    near(
        read_f64(&journal, "id_journal.m.sommerfeld"),
        s,
        1e-5,
        "journal S",
    );
    near(
        read_f64(&journal, "id_journal.m.ecc_ratio"),
        ecc,
        1e-5,
        "journal ecc",
    );
    near(
        read_f64(&journal, "id_journal.m.h_min"),
        c_mm * (1.0 - ecc),
        1e-5,
        "journal h_min",
    );
    near(
        read_f64(&journal, "id_journal.m.f_petroff"),
        f_p,
        1e-5,
        "journal f_petroff",
    );
    near(
        read_f64(&journal, "id_journal.m.p_loss"),
        p_loss_kw,
        1e-4,
        "journal p_loss",
    );

    let bolts = design(
        "id_bolts",
        "group",
        "bolt_group { nx = 2, ny = 2, pitch_x = 80 mm, pitch_y = 60 mm, bolt_d = 16 mm, force = 12 kN, ecc_x = 120 mm, ecc_y = 0 mm, allow_shear = 90 MPa }",
    );
    let j_p = 4.0 * (40.0_f64 * 40.0 + 30.0 * 30.0);
    let r_max = 50.0_f64;
    let m_nmm = 12000.0 * 120.0;
    let f_pri = 3000.0;
    let f_sec_x = m_nmm * 30.0 / j_p;
    let f_sec_y = m_nmm * 40.0 / j_p;
    let f_max = (f_pri + f_sec_y).hypot(f_sec_x);
    let tau = f_max / (PI * 16.0 * 16.0 / 4.0);
    near(read_f64(&bolts, "id_bolts.m.j_p"), j_p, 1e-5, "bolt j_p");
    near(
        read_f64(&bolts, "id_bolts.m.r_max"),
        r_max,
        1e-5,
        "bolt r_max",
    );
    near(
        read_f64(&bolts, "id_bolts.m.f_max"),
        f_max,
        1e-5,
        "bolt f_max",
    );
    near(
        read_f64(&bolts, "id_bolts.m.tau_max"),
        tau,
        1e-5,
        "bolt tau_max",
    );

    let weld_c = design(
        "id_weld_c",
        "group",
        "weld_group { leg = 8 mm, width = 100 mm, height = 150 mm, force = 20 kN, ecc = 150 mm, allow_tau = 100 MPa, shape = \"C\" }",
    );
    let (b, h) = (100.0_f64, 150.0_f64);
    let a_u = 2.0 * b + h;
    let x_bar = b * b / a_u;
    let j_u = (8.0 * b.powi(3) + 6.0 * b * h * h + h.powi(3)) / 12.0 - b.powi(4) / a_u;
    let m_w = 20000.0 * 150.0;
    let f_res = (20000.0 / a_u + m_w * (b - x_bar) / j_u).hypot(m_w * (h / 2.0) / j_u);
    near(
        read_f64(&weld_c, "id_weld_c.m.throat"),
        0.707 * 8.0,
        1e-5,
        "weld throat",
    );
    near(
        read_f64(&weld_c, "id_weld_c.m.j_u"),
        j_u,
        1e-5,
        "weld C j_u",
    );
    near(
        read_f64(&weld_c, "id_weld_c.m.tau_res"),
        f_res / (0.707 * 8.0),
        1e-5,
        "weld C tau",
    );

    let weld_box = design(
        "id_weld_box",
        "group",
        "weld_group { leg = 6 mm, width = 100 mm, height = 150 mm, force = 20 kN, ecc = 150 mm, allow_tau = 100 MPa, shape = \"box\" }",
    );
    near(
        read_f64(&weld_box, "id_weld_box.m.j_u"),
        (b + h).powi(3) / 6.0,
        1e-5,
        "weld box j_u",
    );

    let stiff = design(
        "id_stiff",
        "group",
        "bolted_stiffness { bolt_d = 16 mm, grip = 40 mm, preload = 60 kN, ext_load = 25 kN, proof_stress = 600 MPa }",
    );
    let t = 40.0_f64 * 30.0_f64.to_radians().tan();
    let k_b = (PI * 16.0 * 16.0 / 4.0) * 210e3 / 40.0;
    let k_m = PI * 210e3 * 16.0 * 30.0_f64.to_radians().tan()
        / (2.0 * (5.0 * (t + 8.0) / (t + 40.0)).ln());
    let chi = k_b / (k_b + k_m);
    near(read_f64(&stiff, "id_stiff.m.chi"), chi, 1e-4, "bolted chi");
    near(
        read_f64(&stiff, "id_stiff.m.f_b"),
        60.0 + chi * 25.0,
        1e-4,
        "bolted f_b",
    );
    near(
        read_f64(&stiff, "id_stiff.m.f_m"),
        60.0 - (1.0 - chi) * 25.0,
        1e-4,
        "bolted f_m",
    );

    let clutch = design(
        "id_clutch",
        "clutch",
        "disc_clutch { outside = 200 mm, id = 120 mm, faces = 2, friction = 0.3, clamp_force = 5 kN, torque = 200 Nm, allow_p = 0.3 MPa }",
    );
    near(
        read_f64(&clutch, "id_clutch.m.r_m"),
        80.0,
        1e-5,
        "clutch r_m",
    );
    near(
        read_f64(&clutch, "id_clutch.m.t_cap"),
        2.0 * 0.3 * 5000.0 * 0.08,
        1e-5,
        "clutch t_cap",
    );

    let cardan = design(
        "id_cardan",
        "clutch",
        "cardan_joint { shaft_d = 30 mm, yoke_r = 40 mm, pin_d = 16 mm, angle = 20 deg, torque = 300 Nm, allow_shear = 80 MPa }",
    );
    let c20 = 20.0_f64.to_radians().cos();
    near(
        read_f64(&cardan, "id_cardan.m.omega_ratio_min"),
        c20,
        1e-5,
        "cardan w_min",
    );
    near(
        read_f64(&cardan, "id_cardan.m.omega_ratio_max"),
        1.0 / c20,
        1e-5,
        "cardan w_max",
    );

    let dbrake = design(
        "id_dbrake",
        "brake",
        "disc_brake { disc_d = 300 mm, pad_r_out = 140 mm, pad_r_in = 100 mm, friction = 0.38, clamp_force = 6 kN, torque = 500 Nm, stop_energy = 150 kJ, disc_mass = 5 kg, max_temp_rise = 150 K }",
    );
    near(
        read_f64(&dbrake, "id_dbrake.m.t_brake"),
        2.0 * 0.38 * 6000.0 * 0.12,
        1e-5,
        "disc brake T",
    );
    near(
        read_f64(&dbrake, "id_dbrake.m.temp_rise"),
        150000.0 / (5.0 * 460.0),
        1e-5,
        "disc brake dT",
    );

    let bbrake = design(
        "id_bbrake",
        "brake",
        "band_brake { drum_d = 250 mm, band_w = 70 mm, wrap_angle = 240 deg, friction = 0.35, torque = 400 Nm, allow_p = 0.5 MPa }",
    );
    let ratio = (0.35_f64 * 240.0_f64.to_radians()).exp();
    let t2 = (2.0 * 400.0 / 0.25) / (ratio - 1.0);
    let t1 = t2 * ratio;
    near(
        read_f64(&bbrake, "id_bbrake.m.ratio"),
        ratio,
        1e-5,
        "band ratio",
    );
    near(read_f64(&bbrake, "id_bbrake.m.t1"), t1, 1e-5, "band t1");
    near(read_f64(&bbrake, "id_bbrake.m.t2"), t2, 1e-5, "band t2");
    near(
        read_f64(&bbrake, "id_bbrake.m.p_max"),
        2.0 * t1 / (250.0 * 70.0),
        1e-5,
        "band p_max",
    );

    let hertz = design(
        "id_hertz",
        "hertz",
        "hertz_cylinder { load = 5 kN, length = 30 mm, r1 = 25 mm, r2 = 50 mm, allow_hertz = 1200 MPa }",
    );
    let e_star = 1.0 / (2.0 * (1.0 - 0.09) / 210e3);
    let r_star = 1.0 / (1.0 / 25.0 + 1.0 / 50.0);
    let p0 = (5000.0 * e_star / (PI * 30.0 * r_star)).sqrt();
    let b_h = (4.0 * 5000.0 * r_star / (PI * 30.0 * e_star)).sqrt();
    near(read_f64(&hertz, "id_hertz.m.p0"), p0, 1e-5, "hertz p0");
    near(read_f64(&hertz, "id_hertz.m.b"), b_h, 1e-5, "hertz b");

    let fat = design(
        "id_fatigue",
        "hertz",
        "fatigue_check { sigma_a = 120 MPa, sigma_m = 100 MPa, se = 300 MPa, su = 700 MPa, sy = 500 MPa, min_sf = 1.5 }",
    );
    let sf_g = 1.0 / (120.0 / 300.0 + 100.0 / 700.0);
    let sf_s = 1.0 / (120.0 / 300.0 + 100.0 / 500.0);
    let sf_y = 500.0 / 220.0;
    near(
        read_f64(&fat, "id_fatigue.m.sf_goodman"),
        sf_g,
        1e-5,
        "fatigue goodman",
    );
    near(
        read_f64(&fat, "id_fatigue.m.sf_soderberg"),
        sf_s,
        1e-5,
        "fatigue soderberg",
    );
    near(
        read_f64(&fat, "id_fatigue.m.sf_yield"),
        sf_y,
        1e-5,
        "fatigue yield",
    );
}

#[test]
fn extended_bearing_catalog_loads_and_rates_new_series() {
    let bearings = [
        ("51104", "ball", 14.2, 24.7, 0.0),
        ("51106", "ball", 20.4, 42.0, 0.0),
        ("51108", "ball", 26.9, 63.0, 0.0),
        ("51110", "ball", 28.8, 75.5, 0.0),
        ("51206", "ball", 29.3, 58.0, 0.0),
        ("51208", "ball", 47.0, 98.5, 0.0),
        ("51210", "ball", 48.5, 111.0, 0.0),
        ("22208", "barrel", 116.0, 105.0, 3.67),
        ("22210", "barrel", 130.0, 124.0, 4.23),
        ("22212", "barrel", 187.0, 181.0, 4.23),
        ("22216", "barrel", 278.0, 287.0, 4.67),
        ("22220", "barrel", 472.0, 495.0, 4.23),
        ("30218", "roller", 230.0, 267.0, 1.43),
        ("30219", "roller", 250.0, 290.0, 1.43),
        ("30220", "roller", 286.0, 335.0, 1.43),
        ("32218", "roller", 291.0, 360.0, 1.43),
        ("32220", "roller", 365.0, 465.0, 1.43),
    ];

    for (code, kind, dynamic_kn, static_kn, y) in bearings {
        let file = design(
            &format!("brg_{code}"),
            "life",
            &format!("bearing_rating {{ size = \"{code}\" }}"),
        );
        let (pass, text) = run(&["read", &file, &format!("brg_{code}.m.kind"), "--json"]);
        assert!(pass, "{code}\n{text}");
        let rows: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert_eq!(rows[0]["value"].as_str(), Some(kind), "{code} kind");
        near(
            read_f64(&file, &format!("brg_{code}.m.dynamic")),
            dynamic_kn,
            1e-5,
            code,
        );
        near(
            read_f64(&file, &format!("brg_{code}.m.static")),
            static_kn,
            1e-5,
            code,
        );
        near(read_f64(&file, &format!("brg_{code}.m.y")), y, 1e-5, code);
    }
}
