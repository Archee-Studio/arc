use core::f64::consts::{PI, TAU};

use arc_compiler::air::SemVer;
use arc_compiler::check::{CheckError, check_unit};
use arc_compiler::eval::{
    EvalConfig, ExactRatio, JointKindLower, SolidOpKind, Value, eval_part_source,
    extract_kinematics_from_source, extract_solid_scene_from_source, sample_motion_poses,
};
use arc_compiler::syntax::{format_file, parse};
use arc_kernel::units::Dims;

const SLIDER_CRANK_SRC: &str = r#"arcl 0.1.0

pub part SliderCrank() {
    let crank_radius = 45 mm
    let rod_length = 150 mm
    let stroke = 2 * crank_radius
    let block_body = extrude(profile: [[0, 0], [120, 0], [120, 180], [0, 180]] mm, height: 90 mm, material: "GX15", finish: "cast")
    let crank_body = revolve(profile: [[0, 0], [45, 0], [45, 24], [0, 24]] mm, axis: [0, 0, 1], angle: 360 deg, material: "C45", finish: "machined")
    let piston_body = revolve(profile: [[0, 0], [40, 0], [40, 52], [0, 52]] mm, axis: [0, 1, 0], angle: 360 deg, material: "C45", finish: "ground")
    let home_pose = Pose { crank: 0 deg, rod: 0 deg, piston: 0 mm }
    let cycle_motion = motion(duration: 1 s, poses: [home_pose])
    join crank on block#main_journal {
        kind = "revolute"
        axis = [0, 0, 1]
        range = [0 deg, 360 deg]
        torque_limit = 180 Nm
        speed_limit = 300 rad/s
    }
    join rod on crank#pin_journal {
        kind = "revolute"
        axis = [0, 0, 1]
        range = [-30 deg, 30 deg]
        speed_limit = 300 rad/s
    }
    join piston on block#bore {
        kind = "prismatic"
        axis = [0, 1, 0]
        range = [0, 90] mm
        speed_limit = 18 m/s
    }
    invariant stroke == 90 mm, "stroke equals twice crank radius"
}
"#;

const TWO_STAGE_GEAR_SRC: &str = r#"arcl 0.1.0

pub part Gearbox() {
    let mat_steel = material(grade: "C45", finish: "machined")
    let mat_bronze = material(grade: "CuSn10P", finish: "machined")
    let mat_iron = material(grade: "GX15", finish: "cast")
    let housing_body = extrude(profile: [[0, 0], [240, 0], [240, 160], [0, 160]] mm, height: 110 mm, material: mat_iron, finish: "cast")
    let pinion_body = revolve(profile: [[15, 0], [42, 0], [42, 36], [15, 36]] mm, axis: [0, 0, 1], angle: 360 deg, material: mat_steel, finish: "machined")
    let worm_wheel_body = revolve(profile: [[24, 0], [96, 0], [96, 36], [24, 36]] mm, axis: [0, 0, 1], angle: 360 deg, material: mat_bronze, finish: "machined")
    let output_flange = fillet(target: worm_wheel_body, radius: 3 mm, material: mat_bronze, finish: "machined")
    let chamfer_lip = chamfer(target: pinion_body, distance: 1.5 mm, material: mat_steel, finish: "machined")
    let home_pose = Pose { pinion: 0 deg, stage1: 0 deg, stage2: 0 deg }
    join pinion on housing#input_bearing {
        kind = "revolute"
        axis = [0, 0, 1]
        range = [0 deg, 360 deg]
        torque_limit = 95 Nm
        speed_limit = 1500 rpm
    }
    join stage1 on pinion {
        kind = "coupled"
        axis = [0, 0, 1]
        ratio = -92 / 29
        speed_limit = 600 rpm
    }
    join stage2 on stage1 {
        kind = "coupled"
        axis = [0, 0, 1]
        ratio = -45 / 18
        speed_limit = 240 rpm
    }
    invariant true, "gearbox valid"
}
"#;

fn assert_parse_fmt_idempotent(src: &str) {
    let parsed1 = parse(src);
    assert!(
        parsed1.errors.is_empty(),
        "unexpected parse errors: {:?}",
        parsed1.errors
    );
    let fmt1 = format_file(&parsed1.file);
    let parsed2 = parse(&fmt1);
    assert!(
        parsed2.errors.is_empty(),
        "reparse errors after format: {:?}",
        parsed2.errors
    );
    let fmt2 = format_file(&parsed2.file);
    assert_eq!(fmt1, fmt2, "formatter is not idempotent");
}

fn check_source(name: &str, src: &str) -> Result<(), CheckError> {
    check_unit(name, SemVer::new(0, 1, 0), &[(name, src)]).map(|_| ())
}

#[test]
fn slider_crank_parse_fmt_check_eval_and_motion_sampling() {
    assert_parse_fmt_idempotent(SLIDER_CRANK_SRC);
    let chk = check_source("slider_crank", SLIDER_CRANK_SRC);
    assert!(chk.is_ok(), "slider_crank check failed: {chk:?}");

    let cfg = EvalConfig::default();
    let eval_res = eval_part_source(SLIDER_CRANK_SRC, "SliderCrank", &[], &cfg);
    assert!(eval_res.is_ok(), "slider_crank eval failed: {eval_res:?}");
    let Ok(part) = eval_res else {
        return;
    };
    assert!(part.all_invariants_passed());
    assert!(matches!(part.fields.get("home_pose"), Some(Value::PartInstance(_))));
    assert!(matches!(part.fields.get("cycle_motion"), Some(Value::PartInstance(_))));

    let kin_res = extract_kinematics_from_source(SLIDER_CRANK_SRC, "SliderCrank", &[], &cfg);
    assert!(kin_res.is_ok(), "kinematics extract failed: {kin_res:?}");
    let Ok(kin) = kin_res else {
        return;
    };

    assert_eq!(kin.joints.len(), 3);
    let crank = kin.joints.iter().find(|j| j.name == "crank");
    let rod = kin.joints.iter().find(|j| j.name == "rod");
    let piston = kin.joints.iter().find(|j| j.name == "piston");
    assert!(crank.is_some());
    assert!(rod.is_some());
    assert!(piston.is_some());
    if let (Some(c), Some(r), Some(p)) = (crank, rod, piston) {
        assert_eq!(c.kind, JointKindLower::Revolute);
        assert_eq!(c.axis, [0.0, 0.0, 1.0]);
        assert!(matches!(c.range, Some(lim) if lim.dims == Dims::ANGLE && (lim.hi - TAU).abs() < 1e-12));
        assert!(matches!(c.torque_limit_nm, Some(t) if (t - 180.0).abs() < 1e-12));
        assert!(matches!(c.speed_limit_si, Some(w) if (w - 300.0).abs() < 1e-12));
        assert_eq!(r.kind, JointKindLower::Revolute);
        assert!(matches!(r.range, Some(lim) if lim.dims == Dims::ANGLE && (lim.lo + PI / 6.0).abs() < 1e-12));
        assert_eq!(p.kind, JointKindLower::Prismatic);
        assert_eq!(p.axis, [0.0, 1.0, 0.0]);
        assert!(matches!(p.range, Some(lim) if lim.dims == Dims::LENGTH && (lim.hi - 0.09).abs() < 1e-12));
        assert!(matches!(p.speed_limit_si, Some(v) if (v - 18.0).abs() < 1e-12));
    }

    let frames = sample_motion_poses(&kin, 5);
    assert_eq!(frames.len(), 5);
    if let (Some(f0), Some(f1), Some(f2), Some(f4)) = (
        frames.first(),
        frames.get(1),
        frames.get(2),
        frames.get(4),
    ) {
        assert!((f0.t - 0.0).abs() < 1e-12);
        assert!((f2.t - 0.5).abs() < 1e-12);
        assert!((f4.t - 1.0).abs() < 1e-12);
        let p0 = f0.joint_values.get("piston").copied().unwrap_or(-1.0);
        let p2 = f2.joint_values.get("piston").copied().unwrap_or(-1.0);
        let p4 = f4.joint_values.get("piston").copied().unwrap_or(-1.0);
        assert!((p0 - 0.0).abs() < 1e-12, "TDC displacement should be 0, got {p0}");
        assert!((p2 - 0.09).abs() < 1e-12, "BDC displacement should be 2r=0.09m, got {p2}");
        assert!((p4 - 0.0).abs() < 1e-12, "360deg displacement should return to 0, got {p4}");
        let r1 = f1.joint_values.get("rod").copied().unwrap_or(0.0);
        let expected_rod_90 = -(0.045_f64 / 0.150_f64).asin();
        assert!((r1 - expected_rod_90).abs() < 1e-12, "rod angle at 90deg mismatch: {r1} vs {expected_rod_90}");
    }

    let solids_res = extract_solid_scene_from_source(SLIDER_CRANK_SRC, "SliderCrank", &[], &cfg);
    assert!(solids_res.is_ok(), "solid extract failed: {solids_res:?}");
    let Ok(scene) = solids_res else {
        return;
    };
    assert_eq!(scene.bodies.len(), 3);
    assert!(scene.bodies.iter().any(|b| {
        b.name.ends_with(".block_body")
            && b.op_kind == SolidOpKind::Extrude
            && b.material.as_deref() == Some("GX15")
            && b.finish.as_deref() == Some("cast")
            && b.source_span.end > b.source_span.start
    }));
    assert!(scene.bodies.iter().any(|b| {
        b.name.ends_with(".crank_body")
            && b.op_kind == SolidOpKind::Revolve
            && b.material.as_deref() == Some("C45")
            && b.finish.as_deref() == Some("machined")
    }));
}

#[test]
fn two_stage_gear_mesh_rational_ratios_and_materials() {
    assert_parse_fmt_idempotent(TWO_STAGE_GEAR_SRC);
    let chk = check_source("gearbox", TWO_STAGE_GEAR_SRC);
    assert!(chk.is_ok(), "gearbox check failed: {chk:?}");

    let cfg = EvalConfig::default();
    let kin_res = extract_kinematics_from_source(TWO_STAGE_GEAR_SRC, "Gearbox", &[], &cfg);
    assert!(kin_res.is_ok(), "gearbox kinematics failed: {kin_res:?}");
    let Ok(kin) = kin_res else {
        return;
    };
    assert_eq!(kin.joints.len(), 3);
    assert_eq!(kin.couplings.len(), 2);

    let c1 = kin.couplings.iter().find(|c| c.driven == "stage1");
    let c2 = kin.couplings.iter().find(|c| c.driven == "stage2");
    assert_eq!(
        c1.map(|c| c.ratio),
        Some(ExactRatio { num: -92, den: 29 })
    );
    assert_eq!(c2.map(|c| c.ratio), Some(ExactRatio { num: -5, den: 2 }));

    let frames = sample_motion_poses(&kin, 5);
    assert_eq!(frames.len(), 5);
    if let Some(last) = frames.get(4) {
        let pinion_a = last.joint_values.get("pinion").copied().unwrap_or(0.0);
        let stage1_a = last.joint_values.get("stage1").copied().unwrap_or(0.0);
        let stage2_a = last.joint_values.get("stage2").copied().unwrap_or(0.0);
        let exp_s1 = TAU * (-92.0 / 29.0);
        let exp_s2 = exp_s1 * (-5.0 / 2.0);
        assert!((pinion_a - TAU).abs() < 1e-12);
        assert!((stage1_a - exp_s1).abs() < 1e-12);
        assert!((stage2_a - exp_s2).abs() < 1e-12);
    }

    let scene_res = extract_solid_scene_from_source(TWO_STAGE_GEAR_SRC, "Gearbox", &[], &cfg);
    assert!(scene_res.is_ok(), "gearbox solid extract failed: {scene_res:?}");
    let Ok(scene) = scene_res else {
        return;
    };
    assert_eq!(scene.bodies.len(), 5);
    let mats: Vec<Option<&str>> = scene.bodies.iter().map(|b| b.material.as_deref()).collect();
    assert!(mats.contains(&Some("C45")));
    assert!(mats.contains(&Some("CuSn10P")));
    assert!(mats.contains(&Some("GX15")));
    assert!(scene.bodies.iter().any(|b| b.op_kind == SolidOpKind::Fillet));
    assert!(scene.bodies.iter().any(|b| b.op_kind == SolidOpKind::Chamfer));
    for body in &scene.bodies {
        assert!(body.source_span.end > body.source_span.start);
        assert_eq!(body.finish.as_deref(), Some(if body.material.as_deref() == Some("GX15") { "cast" } else { "machined" }));
    }
}

#[test]
fn si8_rejects_wrong_units_on_joint_limits_and_solids() {
    let bad_revolute_range = r#"arcl 0.1.0
pub part BadRev() {
    join arm on base {
        kind = "revolute"
        axis = [0, 0, 1]
        range = [0 mm, 90 mm]
    }
}
"#;
    assert!(matches!(
        check_source("bad_rev", bad_revolute_range),
        Err(CheckError::DimensionMismatch {
            op: "range",
            lhs: Dims::LENGTH,
            rhs: Dims::ANGLE,
            ..
        })
    ));

    let bad_prismatic_range = r#"arcl 0.1.0
pub part BadPrism() {
    join piston on bore {
        kind = "prismatic"
        axis = [0, 1, 0]
        range = [0 deg, 90 deg]
    }
}
"#;
    assert!(matches!(
        check_source("bad_prism", bad_prismatic_range),
        Err(CheckError::DimensionMismatch {
            op: "range",
            lhs: Dims::ANGLE,
            rhs: Dims::LENGTH,
            ..
        })
    ));

    let bad_torque = r#"arcl 0.1.0
pub part BadTorque() {
    join crank on block {
        kind = "revolute"
        torque_limit = 50 mm
    }
}
"#;
    assert!(matches!(
        check_source("bad_torque", bad_torque),
        Err(CheckError::DimensionMismatch {
            op: "torque_limit",
            lhs: Dims::LENGTH,
            rhs: Dims::TORQUE,
            ..
        })
    ));

    let bad_rev_speed = r#"arcl 0.1.0
pub part BadRevSpeed() {
    join crank on block {
        kind = "revolute"
        speed_limit = 10 m/s
    }
}
"#;
    assert!(matches!(
        check_source("bad_rev_speed", bad_rev_speed),
        Err(CheckError::DimensionMismatch {
            op: "speed_limit",
            lhs: Dims::VELOCITY,
            rhs: Dims::ANGULAR_VELOCITY,
            ..
        })
    ));

    let bad_solid_angle = r#"arcl 0.1.0
pub part BadSolid() {
    let body = revolve(profile: [[0, 0], [10, 0]] mm, axis: [0, 0, 1], angle: 10 mm)
}
"#;
    assert!(matches!(
        check_source("bad_solid", bad_solid_angle),
        Err(CheckError::DimensionMismatch {
            op: "angle",
            lhs: Dims::LENGTH,
            rhs: Dims::ANGLE,
            ..
        })
    ));

    let bad_kind = r#"arcl 0.1.0
pub part BadKind() {
    join a on b {
        kind = "telekinetic"
    }
}
"#;
    assert!(matches!(
        check_source("bad_kind", bad_kind),
        Err(CheckError::TypeMismatch { .. })
    ));

    let bad_axis = r#"arcl 0.1.0
pub part BadAxis() {
    join a on b {
        kind = "revolute"
        axis = [0, 1]
    }
}
"#;
    assert!(matches!(
        check_source("bad_axis", bad_axis),
        Err(CheckError::TypeMismatch { .. })
    ));
}
