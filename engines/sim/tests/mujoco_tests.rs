use std::collections::BTreeMap;

use arc_kernel::geom::Vec3;
use arc_sim::{
    MujocoSimReport, MujocoSimSpec, MujocoTargetSite, SimError, digest_mujoco_spec,
    evaluate_mujoco_report, preflight_mjcf, run_mujoco_python,
};

fn humanoid_arm_mjcf() -> &'static str {
    r#"<?xml version="1.0"?>
<!-- humanoid actuator test rig -->
<mujoco model="humanoid_forearm">
  <option timestep="0.002" gravity="0 0 -9.81"/>
  <compiler angle="radian" autolimits="true"/>
  <worldbody>
    <body name="base" pos="0 0 0">
      <geom name="base_col" type="box" size="0.1 0.1 0.05"/>
      <site name="anchor_a" pos="0.05 0 0.05"/>
      <body name="forearm" pos="0 0 0.1">
        <joint name="elbow" type="hinge" axis="0 1 0" limited="true" range="-1.5 1.5"/>
        <geom name="arm_col" type="cylinder" size="0.04 0.2"/>
        <site name="anchor_b" pos="0.05 0 0.15"/>
        <site name="grip_tcp" pos="0 0 0.4"/>
      </body>
    </body>
  </worldbody>
  <tendon>
    <spatial name="elbow_cable">
      <site site="anchor_a"/>
      <site site="anchor_b"/>
    </spatial>
  </tendon>
  <equality>
    <connect name="pin_link" site1="anchor_a" site2="anchor_b"/>
  </equality>
  <actuator>
    <motor name="elbow_motor" joint="elbow" ctrlrange="-40 40"/>
    <motor name="cable_motor" tendon="elbow_cable" ctrlrange="-20 20"/>
  </actuator>
</mujoco>
"#
}

#[test]
fn preflight_valid_humanoid_mjcf() {
    let pf = preflight_mjcf(humanoid_arm_mjcf());
    assert!(pf.is_ok());
    if let Ok(info) = pf {
        assert_eq!(info.model_name.as_deref(), Some("humanoid_forearm"));
        assert_eq!(info.timestep_s, Some(0.002));
        assert_eq!(info.body_count, 2);
        assert_eq!(info.joint_count, 1);
        assert_eq!(info.site_count, 3);
        assert_eq!(info.tendon_count, 1);
        assert_eq!(info.actuator_count, 2);
        assert_eq!(info.geom_count, 2);
    }
}

#[test]
fn preflight_rejects_broken_xml_and_dangling_refs() {
    let missing_root = "<robot name=\"arm\"/>";
    assert!(preflight_mjcf(missing_root).is_err());

    let missing_worldbody = "<mujoco model=\"empty\"><option timestep=\"0.002\"/></mujoco>";
    assert!(preflight_mjcf(missing_worldbody).is_err());

    let bad_balance = "<mujoco><worldbody><body name=\"a\"></worldbody></mujoco>";
    assert!(preflight_mjcf(bad_balance).is_err());

    let bad_timestep = "<mujoco><option timestep=\"-0.01\"/><worldbody/></mujoco>";
    assert!(preflight_mjcf(bad_timestep).is_err());

    let bad_eq_site = concat!(
        "<mujoco><worldbody><site name=\"s1\"/></worldbody>",
        "<equality><connect site1=\"s1\" site2=\"missing\"/></equality></mujoco>",
    );
    assert!(preflight_mjcf(bad_eq_site).is_err());

    let bad_tendon_site = concat!(
        "<mujoco><worldbody><site name=\"s1\"/></worldbody>",
        "<tendon><spatial name=\"t1\"><site site=\"nope\"/></spatial></tendon></mujoco>",
    );
    assert!(preflight_mjcf(bad_tendon_site).is_err());

    let bad_actuator_joint = concat!(
        "<mujoco><worldbody><body name=\"b\"><joint name=\"j1\"/></body></worldbody>",
        "<actuator><motor name=\"m1\" joint=\"missing_j\"/></actuator></mujoco>",
    );
    assert!(preflight_mjcf(bad_actuator_joint).is_err());

    let bad_actuator_tendon =
        "<mujoco><worldbody/><actuator><motor name=\"m1\" tendon=\"ghost\"/></actuator></mujoco>";
    assert!(preflight_mjcf(bad_actuator_tendon).is_err());
}

#[test]
fn evaluates_report_limits_and_target_sites() {
    let spec = MujocoSimSpec {
        mjcf_xml: humanoid_arm_mjcf().to_owned(),
        duration_s: 0.2,
        timestep_s: 0.002,
        gravity: Vec3::new(0.0, 0.0, -9.81),
        ctrl_targets: vec![5.0, 0.0],
        max_joint_torque_nm: 30.0,
        max_penetration_m: 0.005,
        target_sites: vec![MujocoTargetSite {
            name: "grip_tcp".to_owned(),
            target_pos: Vec3::new(0.0, 0.0, 0.5),
            tolerance_m: 0.02,
        }],
    };
    assert!(spec.validate().is_ok());
    let d1 = digest_mujoco_spec(&spec);
    let d2 = digest_mujoco_spec(&spec);
    assert_eq!(d1, d2);

    let mut sites = BTreeMap::new();
    let _p = sites.insert("grip_tcp".to_owned(), Vec3::new(0.0, 0.0, 0.51));
    let mut ok_report = MujocoSimReport {
        steps: 100,
        sim_time_s: 0.2,
        stable: true,
        max_abs_torque_nm: 12.0,
        max_contact_force_n: 45.0,
        max_penetration_m: 0.001,
        final_qpos: vec![0.25],
        site_positions: sites,
        passed: false,
        violations: Vec::new(),
    };
    evaluate_mujoco_report(&spec, &mut ok_report);
    assert!(ok_report.passed);
    assert!(ok_report.violations.is_empty());

    let mut bad_report = MujocoSimReport {
        steps: 100,
        sim_time_s: 0.2,
        stable: false,
        max_abs_torque_nm: 55.0,
        max_contact_force_n: 900.0,
        max_penetration_m: 0.02,
        final_qpos: vec![f64::NAN],
        site_positions: BTreeMap::new(),
        passed: true,
        violations: Vec::new(),
    };
    evaluate_mujoco_report(&spec, &mut bad_report);
    assert!(!bad_report.passed);
    assert!(bad_report.violations.len() >= 4);
}

#[test]
fn run_mujoco_python_reports_backend_unavailable_when_missing() {
    let spec = MujocoSimSpec {
        mjcf_xml: humanoid_arm_mjcf().to_owned(),
        duration_s: 0.02,
        timestep_s: 0.002,
        gravity: Vec3::new(0.0, 0.0, -9.81),
        ctrl_targets: vec![0.0],
        max_joint_torque_nm: 40.0,
        max_penetration_m: 0.005,
        target_sites: Vec::new(),
    };
    let missing_bin = run_mujoco_python(&spec, "arc-nonexistent-python-interpreter-xyz");
    assert!(matches!(
        missing_bin,
        Err(SimError::BackendUnavailable { backend: "mujoco", .. })
    ));

    let sys_res = run_mujoco_python(&spec, "python3");
    assert!(
        matches!(
            sys_res,
            Err(SimError::BackendUnavailable { backend: "mujoco", .. }) | Ok(_)
        ),
        "unexpected error: {sys_res:?}"
    );
    if let Ok(report) = sys_res {
        assert!(report.steps > 0);
    }
}
