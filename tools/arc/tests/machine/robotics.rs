use std::fs;
use std::path::PathBuf;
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

fn design(name: &str, file: &str, body: &str) -> String {
    let path: PathBuf = crate::place::own(module_path!()).join(format!("rob_{name}.arcl"));
    let text = format!("arc 0.1.0\n\nuse std/{file}\n\npart {name} {{\n  {body}\n}}\n");
    fs::write(&path, text).unwrap();
    path.to_str().unwrap().to_owned()
}

fn volume(file: &str, part: &str) -> f64 {
    let (pass, text) = run(&["read", file, &format!("{part}.volume"), "--json"]);
    assert!(pass, "{text}");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    rows[0]["value"].as_f64().unwrap()
}

fn field(file: &str, path: &str) -> f64 {
    let (pass, text) = run(&["read", file, path, "--json"]);
    assert!(pass, "{text}");
    let rows: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    rows[0]["value"].as_f64().unwrap()
}

const ALL_PARTS: [(&str, &str, &str); 41] = [
    ("harmonic", "harmonic_drive", "harmonic_drive {}"),
    ("cycloidal", "cycloidal_drive", "cycloidal_drive {}"),
    ("planetary", "planetary_gearbox", "planetary_gearbox {}"),
    ("ballscrew", "ball_screw", "ball_screw {}"),
    ("timing", "timing_drive", "timing_drive {}"),
    ("crossed", "crossed_bearing", "crossed_bearing {}"),
    ("bldc", "bldc_motor", "bldc_motor {}"),
    ("bldc", "brushed_dc", "brushed_dc {}"),
    ("bldc", "stepper", "stepper {}"),
    ("bldc", "servo_motor", "servo_motor {}"),
    ("actuator", "linear_motor", "linear_motor {}"),
    ("actuator", "solenoid", "solenoid {}"),
    ("actuator", "voice_coil", "voice_coil {}"),
    ("actuator", "hydraulic_cyl", "hydraulic_cyl {}"),
    ("actuator", "pneumatic_cyl", "pneumatic_cyl {}"),
    ("muscle", "air_muscle", "air_muscle {}"),
    ("muscle", "sma_wire", "sma_wire {}"),
    ("muscle", "piezo_stack", "piezo_stack {}"),
    ("muscle", "dea_muscle", "dea_muscle {}"),
    ("muscle", "twisted_string", "twisted_string {}"),
    ("sense", "abs_encoder", "abs_encoder {}"),
    ("sense", "imu_module", "imu_module {}"),
    ("sense", "ft_sensor", "ft_sensor {}"),
    ("power", "battery_pack", "battery_pack {}"),
    ("power", "motor_driver", "motor_driver {}"),
    ("cable", "cable_harness", "cable_harness {}"),
    ("chassis", "diff_drive", "diff_drive {}"),
    ("chassis", "ackermann", "ackermann {}"),
    ("chassis", "mecanum", "mecanum {}"),
    ("chassis", "swerve_drive", "swerve_drive {}"),
    ("chassis", "tracked_drive", "tracked_drive {}"),
    ("chassis", "rocker_bogie", "rocker_bogie {}"),
    ("chassis", "balancer", "balancer {}"),
    ("gait", "biped_leg", "biped_leg {}"),
    ("gait", "quadruped_leg", "quadruped_leg {}"),
    ("gait", "hexapod_body", "hexapod_body {}"),
    ("gait", "slip_hopper", "slip_hopper {}"),
    ("gait", "wheeled_leg", "wheeled_leg {}"),
    ("bio", "quadrotor", "quadrotor {}"),
    ("bio", "snake_robot", "snake_robot {}"),
    ("bio", "robot_fish", "robot_fish {}"),
];

#[test]
fn every_robotics_part_verifies_with_positive_volume() {
    let mut failures = Vec::new();
    for (idx, (module, part_name, call)) in ALL_PARTS.iter().enumerate() {
        let name = format!("ok_{idx}_{part_name}");
        let file = design(&name, module, &format!("unit = {call}"));
        let (pass, text) = run(&["verify", &file]);
        if !pass || !text.contains(" 0 clashes") {
            failures.push(format!("{module}/{part_name}: verify failed\n{text}"));
            continue;
        }
        let vol = volume(&file, &name);
        if !(vol.is_finite() && vol > 0.0) {
            failures.push(format!("{module}/{part_name}: invalid volume {vol}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n---\n"));
}

#[test]
fn key_physics_relations_match_closed_form() {
    let h = design("phys_harm", "harmonic", "u = harmonic_drive { z_f = 100 }");
    assert!((field(&h, "phys_harm.u.ratio") - 50.0).abs() < 1e-6);

    let p = design(
        "phys_plan",
        "planetary",
        "u = planetary_gearbox { z_s = 12, z_p = 18, n_p = 3, j_m = 0.0001 kg*m^2 }",
    );
    assert!((field(&p, "phys_plan.u.ratio") - 5.0).abs() < 1e-6);
    assert!((field(&p, "phys_plan.u.j_ref") - 0.0025).abs() < 1e-6);

    let a = design(
        "phys_ack",
        "chassis",
        "u = ackermann { wheelbase = 500 mm, track = 380 mm, delta_i = 28 deg }",
    );
    let expected_deg = (1.0 / (1.0 / 28.0_f64.to_radians().tan() + 380.0 / 500.0))
        .atan()
        .to_degrees();
    assert!((field(&a, "phys_ack.u.delta_o") - expected_deg).abs() < 1e-3);

    let q = design("phys_quad", "bio", "u = quadrotor {}");
    assert!(field(&q, "phys_quad.u.twr") >= 2.0);
    assert!(field(&q, "phys_quad.u.hover_power") > 0.0);

    let f = design("phys_fish", "bio", "u = robot_fish {}");
    let st = field(&f, "phys_fish.u.strouhal");
    assert!((0.2..=0.4).contains(&st), "strouhal {st}");
}

#[test]
fn invalid_robotics_designs_fail_verify() {
    let cases = [
        ("harmonic", "harmonic_drive { z_f = 99 }", "even integer"),
        ("harmonic", "harmonic_drive { z_f = 40 }", "at least 60"),
        (
            "harmonic",
            "harmonic_drive { applied_torque = 60 Nm }",
            "rated continuous torque",
        ),
        (
            "cycloidal",
            "cycloidal_drive { lobes = 4 }",
            "at least 6 lobes",
        ),
        (
            "cycloidal",
            "cycloidal_drive { ecc = 5 mm, roller_d = 8 mm }",
            "eccentricity",
        ),
        (
            "cycloidal",
            "cycloidal_drive { lobes = 11, pcd = 25 mm, roller_d = 8 mm, bore = 4 mm }",
            "overlap",
        ),
        (
            "planetary",
            "planetary_gearbox { z_s = 12, z_p = 18, z_r = 50 }",
            "concentricity",
        ),
        (
            "planetary",
            "planetary_gearbox { z_s = 13, z_p = 18, n_p = 3 }",
            "assembly condition",
        ),
        (
            "planetary",
            "planetary_gearbox { z_s = 12, z_p = 18, n_p = 5 }",
            "interfere",
        ),
        (
            "ballscrew",
            "ball_screw { d = 10 mm, length = 1200 mm, load = 20 kN }",
            "buckling",
        ),
        (
            "ballscrew",
            "ball_screw { d = 10 mm, length = 1200 mm, rpm = 6000 rpm }",
            "whirling",
        ),
        ("ballscrew", "ball_screw { efficiency = 0.7 }", "0.85"),
        (
            "timing",
            "timing_drive { z1 = 12, z2 = 80, c = 100 mm }",
            "teeth in mesh",
        ),
        (
            "crossed",
            "crossed_bearing { id = 40 mm, outside = 48 mm }",
            "more than 10 mm",
        ),
        (
            "crossed",
            "crossed_bearing { moment = 900 Nm }",
            "moment capacity",
        ),
        ("bldc", "bldc_motor { current = 40 }", "thermal budget"),
        (
            "actuator",
            "hydraulic_cyl { d = 60 mm, d_rod = 12 mm, pressure = 250 bar, stroke = 800 mm }",
            "buckles",
        ),
        ("actuator", "pneumatic_cyl { pressure = 12 bar }", "10 bar"),
        ("muscle", "air_muscle { strain = 0.3 }", "25 percent"),
        ("muscle", "sma_wire { d = 0.2 mm, load = 50 N }", "200 MPa"),
        (
            "muscle",
            "dea_muscle { thickness = 0.02 mm, voltage = 5000 }",
            "breakdown",
        ),
        ("sense", "abs_encoder { gap = 3 mm }", "air gap"),
        (
            "sense",
            "ft_sensor { load_f = 400 N, load_m = 20 Nm }",
            "overload",
        ),
        ("power", "battery_pack { c_rate = 15 }", "C-rate"),
        (
            "cable",
            "cable_harness { outside = 10 mm, bend_r = 50 mm, dynamic = true }",
            "bend radius",
        ),
        (
            "cable",
            "cable_harness { outside = 15 mm, conduit_id = 20 mm }",
            "40 percent",
        ),
        (
            "chassis",
            "diff_drive { cg_h = 1200 mm, slope = 20 deg }",
            "tips over",
        ),
        (
            "chassis",
            "ackermann { wheelbase = 200 mm, track = 400 mm }",
            "too short",
        ),
        (
            "chassis",
            "swerve_drive { lx = 150 mm, steer_r = 95 mm }",
            "collide",
        ),
        (
            "chassis",
            "rocker_bogie { d_wheel = 200 mm, obstacle_h = 350 mm }",
            "1.5x",
        ),
        (
            "chassis",
            "balancer { m_body = 40 kg, tilt_max = 35 deg, motor_torque = 1 Nm }",
            "recover",
        ),
        (
            "gait",
            "biped_leg { com_offset = 120 mm, l_foot = 240 mm }",
            "ZMP",
        ),
        (
            "gait",
            "slip_hopper { k = 500 N/m, dx = 100 mm, drop_h = 1000 mm }",
            "bottoms out",
        ),
        (
            "bio",
            "quadrotor { t_max = 5 N, m = 2 kg }",
            "thrust-to-weight",
        ),
        (
            "bio",
            "quadrotor { l_arm = 150 mm, d_prop = 254 mm }",
            "propeller tips",
        ),
        (
            "bio",
            "robot_fish { freq = 0.5, amp = 40 mm, cruise = 1.0 mps }",
            "Strouhal",
        ),
        (
            "bio",
            "robot_fish { freq = 6.0, amp = 100 mm, cruise = 0.5 mps }",
            "Strouhal",
        ),
    ];

    let mut failures = Vec::new();
    for (idx, (module, call, needle)) in cases.iter().enumerate() {
        let file = design(&format!("bad_{idx}"), module, &format!("unit = {call}"));
        let (pass, text) = run(&["verify", &file]);
        if pass || !text.to_lowercase().contains(&needle.to_lowercase()) {
            failures.push(format!(
                "case {idx} ({module}: {call}): expected fail containing `{needle}`, got pass={pass}\n{text}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n---\n"));
}
