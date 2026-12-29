use std::f64::consts::PI;

use arc_kernel::geom::{Transform3, Vec3};
use arc_cad::robotics::{
    ActuatorSpec, DeltaParams, InertiaTensor, Inertial, Joint, JointKind, JointLimits, Link,
    LoopConstraint, MechanismClass, MobilityWarning, RobotModel, RoboticsError, Site, TendonSpec,
    TouchSensor, analyze_mobility, delta_condition_number, delta_fk, delta_ik, delta_ik_branch,
    delta_jacobian, delta_manipulability, delta_min_singular_value, verify_delta_workspace,
};

fn approx_eq(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn tf_xyz(x: f64, y: f64, z: f64) -> Transform3 {
    Transform3::from_translation(Vec3::new(x, y, z)).unwrap_or(Transform3::IDENTITY)
}

fn make_link(name: &str, mass_kg: f64) -> Link {
    Link {
        name: name.to_owned(),
        inertial: Some(Inertial {
            mass_kg,
            com: Vec3::ZERO,
            inertia_tensor: InertiaTensor::diagonal(0.01 * mass_kg, 0.01 * mass_kg, 0.01 * mass_kg),
        }),
        visual: None,
        collision: None,
    }
}

fn std_delta_params() -> DeltaParams {
    DeltaParams {
        base_radius_m: 0.18,
        effector_radius_m: 0.05,
        upper_arm_m: 0.22,
        forearm_m: 0.44,
        z_min_m: -0.52,
        z_max_m: -0.28,
    }
}

fn build_serial_6dof_arm() -> RobotModel {
    let links = vec![
        make_link("base", 4.5),
        make_link("l1", 1.5),
        make_link("l2", 1.5),
        make_link("l3", 1.4),
        make_link("l4", 1.2),
        make_link("l5", 0.7),
        make_link("ee", 0.4),
    ];
    let axes = [
        Vec3::UNIT_Z,
        Vec3::UNIT_Y,
        Vec3::UNIT_Y,
        Vec3::UNIT_X,
        Vec3::UNIT_Y,
        Vec3::UNIT_X,
    ];
    let mut joints = Vec::new();
    for (idx, axis) in axes.iter().copied().enumerate() {
        let parent = links.get(idx).map_or("", |l| l.name.as_str()).to_owned();
        let child = links.get(idx + 1).map_or("", |l| l.name.as_str()).to_owned();
        joints.push(Joint {
            name: format!("j{}", idx + 1),
            kind: JointKind::Revolute,
            parent,
            child,
            origin: tf_xyz(0.15, 0.0, 0.0),
            axis,
            secondary_axis: None,
            limits: Some(JointLimits {
                lower: -PI,
                upper: PI,
                effort_nm: 80.0,
                velocity_rad_s: 4.0,
            }),
            actuator: Some(ActuatorSpec::motor(80.0, 100.0, 4.0, (-80.0, 80.0))),
        });
    }
    RobotModel::serial("serial_6dof_arm", links, joints)
}

fn build_delta_robot() -> RobotModel {
    let mut links = vec![make_link("delta_base", 6.0)];
    let mut joints = Vec::new();
    let mut sites = Vec::new();
    let mut loops = Vec::new();
    for i in 0..3 {
        let ua = format!("upper_arm_{i}");
        let fa = format!("forearm_{i}");
        links.push(make_link(&ua, 0.6));
        links.push(make_link(&fa, 0.35));
        joints.push(Joint {
            name: format!("shoulder_{i}"),
            kind: JointKind::Revolute,
            parent: String::from("delta_base"),
            child: ua.clone(),
            origin: tf_xyz(0.18, 0.0, 0.0),
            axis: Vec3::UNIT_Y,
            secondary_axis: None,
            limits: Some(JointLimits {
                lower: -1.0,
                upper: 1.8,
                effort_nm: 35.0,
                velocity_rad_s: 12.0,
            }),
            actuator: Some(ActuatorSpec::position(35.0, 10.0, 12.0, (-1.0, 1.8), 180.0)),
        });
        joints.push(Joint {
            name: format!("elbow_{i}"),
            kind: JointKind::Universal,
            parent: ua.clone(),
            child: fa.clone(),
            origin: tf_xyz(0.22, 0.0, 0.0),
            axis: Vec3::UNIT_Y,
            secondary_axis: Some(Vec3::UNIT_X),
            limits: None,
            actuator: None,
        });
        sites.push(Site {
            name: format!("wrist_arm_{i}"),
            link: fa.clone(),
            origin: tf_xyz(0.44, 0.0, 0.0),
        });
        sites.push(Site {
            name: format!("para_ua_{i}"),
            link: ua,
            origin: tf_xyz(0.22, 0.03, 0.0),
        });
        sites.push(Site {
            name: format!("para_fa_{i}"),
            link: fa,
            origin: tf_xyz(0.44, 0.03, 0.0),
        });
    }
    links.push(make_link("moving_platform", 0.45));
    joints.push(Joint {
        name: String::from("wrist_0"),
        kind: JointKind::Universal,
        parent: String::from("forearm_0"),
        child: String::from("moving_platform"),
        origin: tf_xyz(0.44, 0.0, 0.0),
        axis: Vec3::UNIT_Y,
        secondary_axis: Some(Vec3::UNIT_X),
        limits: None,
        actuator: None,
    });
    for i in 1..3 {
        sites.push(Site {
            name: format!("wrist_plat_{i}"),
            link: String::from("moving_platform"),
            origin: tf_xyz(0.0, 0.0, 0.0),
        });
        loops.push(LoopConstraint::SphericalConnect {
            name: format!("close_wrist_{i}"),
            site_a: format!("wrist_arm_{i}"),
            site_b: format!("wrist_plat_{i}"),
        });
        loops.push(LoopConstraint::Distance {
            name: format!("para_rod_{i}"),
            site_a: format!("para_ua_{i}"),
            site_b: format!("para_fa_{i}"),
            distance_m: 0.44,
        });
    }
    RobotModel {
        name: String::from("delta_parallel_3dof"),
        links,
        joints,
        sites,
        loop_constraints: loops,
        tendons: Vec::new(),
        touch_sensors: Vec::new(),
    }
}

fn build_dexterous_hand() -> RobotModel {
    let mut links = vec![make_link("palm_base", 0.42)];
    let mut joints = Vec::new();
    let mut sites = Vec::new();
    let mut tendons = Vec::new();
    let mut touch_sensors = Vec::new();
    let specs = [
        ("thumb", 4_usize),
        ("index", 3_usize),
        ("middle", 3_usize),
        ("ring", 3_usize),
        ("pinky", 3_usize),
    ];
    for (f_idx, (finger, count)) in specs.iter().copied().enumerate() {
        let mut parent = String::from("palm_base");
        let y_off = 0.02 * f64::from(u32::try_from(f_idx).unwrap_or(0));
        let p_site = format!("{finger}_palm_s");
        sites.push(Site {
            name: p_site.clone(),
            link: String::from("palm_base"),
            origin: tf_xyz(0.05, y_off, 0.0),
        });
        let mut flex_sites = vec![p_site];
        for seg in 0..count {
            let link_name = format!("{finger}_seg_{seg}");
            links.push(make_link(&link_name, 0.025));
            joints.push(Joint {
                name: format!("{finger}_j_{seg}"),
                kind: JointKind::Revolute,
                parent: parent.clone(),
                child: link_name.clone(),
                origin: tf_xyz(0.03, if seg == 0 { y_off } else { 0.0 }, 0.0),
                axis: Vec3::UNIT_Y,
                secondary_axis: None,
                limits: Some(JointLimits {
                    lower: -0.2,
                    upper: 1.6,
                    effort_nm: 2.5,
                    velocity_rad_s: 8.0,
                }),
                actuator: None,
            });
            let s_name = format!("{finger}_s_{seg}");
            sites.push(Site {
                name: s_name.clone(),
                link: link_name.clone(),
                origin: tf_xyz(0.015, 0.0, 0.0),
            });
            flex_sites.push(s_name);
            parent = link_name;
        }
        let tip_site = format!("{finger}_tip_site");
        sites.push(Site {
            name: tip_site.clone(),
            link: parent,
            origin: tf_xyz(0.02, 0.0, 0.0),
        });
        touch_sensors.push(TouchSensor {
            name: format!("{finger}_tactile"),
            site: tip_site,
            max_force_n: 30.0,
        });
        tendons.push(TendonSpec {
            name: format!("{finger}_flexor"),
            via_sites: flex_sites.clone(),
            stiffness: 15.0,
            damping: 0.4,
            min_length: 0.05,
            max_length: 0.22,
            actuator_force_n: 45.0,
        });
        tendons.push(TendonSpec {
            name: format!("{finger}_extensor"),
            via_sites: flex_sites,
            stiffness: 8.0,
            damping: 0.25,
            min_length: 0.05,
            max_length: 0.22,
            actuator_force_n: 25.0,
        });
    }
    RobotModel {
        name: String::from("dexterous_hand"),
        links,
        joints,
        sites,
        loop_constraints: Vec::new(),
        tendons,
        touch_sensors,
    }
}

#[test]
fn delta_ik_fk_round_trip_across_cylinder() {
    let params = std_delta_params();
    for iz in 0..7 {
        let z = params.z_min_m
            + (params.z_max_m - params.z_min_m) * f64::from(u32::try_from(iz).unwrap_or(0)) / 6.0;
        for ir in 0..6 {
            let r = 0.03 * f64::from(u32::try_from(ir).unwrap_or(0));
            for ia in 0..12 {
                let ang = 2.0 * PI * f64::from(u32::try_from(ia).unwrap_or(0)) / 12.0;
                let (sa, ca) = ang.sin_cos();
                let x = r * ca;
                let y = r * sa;
                let ik = delta_ik(&params, x, y, z);
                assert!(ik.is_ok());
                if let Ok(theta) = ik {
                    let fk = delta_fk(&params, theta);
                    assert!(fk.is_ok());
                    if let Ok(p) = fk {
                        let err = Vec3::new(p[0] - x, p[1] - y, p[2] - z).norm();
                        assert!(err < 1e-9);
                    }
                }
            }
        }
    }
    let inner = delta_ik_branch(&params, 0.0, 0.0, -0.40, false);
    assert!(inner.is_ok());
    let far = delta_ik(&params, 2.0, 0.0, -0.40);
    assert!(matches!(far, Err(RoboticsError::UnreachableTarget { .. })));
}

#[test]
fn delta_jacobian_and_workspace_verification() {
    let params = std_delta_params();
    let theta = delta_ik(&params, 0.05, -0.04, -0.38).unwrap_or([0.0; 3]);
    let jac = delta_jacobian(&params, theta);
    assert!(jac.is_ok());
    if let Ok(j) = jac {
        assert!(delta_manipulability(&j) > 1e-5);
        assert!(delta_min_singular_value(&j) > 1e-3);
        assert!(delta_condition_number(&j) < 100.0);
    }
    let report = verify_delta_workspace(&params, 8, 12, 5);
    assert!(report.is_ok());
    if let Ok(rep) = report {
        assert!(rep.samples_reachable > 0);
        assert!(rep.reach_fraction > 0.2);
        assert!(rep.estimated_volume_m3 > 0.0);
        assert!(rep.max_round_trip_err_m < 1e-9);
        assert!(approx_eq(rep.max_round_trip_err_m, 0.0, 1e-9));
    }
}

#[test]
fn mobility_analysis_serial_delta_and_hand() {
    let arm = build_serial_6dof_arm();
    let arm_rep = analyze_mobility(&arm);
    assert!(arm_rep.is_ok());
    if let Ok(r) = arm_rep {
        assert_eq!(r.mobility, 6);
        assert_eq!(r.independent_loops, 0);
        assert_eq!(r.class, MechanismClass::FullyActuated);
        assert!(r.warnings.is_empty());
    }

    let delta = build_delta_robot();
    let delta_rep = analyze_mobility(&delta);
    assert!(delta_rep.is_ok());
    if let Ok(r) = delta_rep {
        assert_eq!(r.body_count, 8);
        assert_eq!(r.mobility, 3);
        assert_eq!(r.independent_loops, 4);
        assert_eq!(r.total_actuators, 3);
        assert_eq!(r.class, MechanismClass::FullyActuated);
        assert!(r.warnings.iter().any(|w| matches!(w, MobilityWarning::ClosedLoopDetected { .. })));
    }

    let hand = build_dexterous_hand();
    let hand_rep = analyze_mobility(&hand);
    assert!(hand_rep.is_ok());
    if let Ok(r) = hand_rep {
        assert_eq!(r.mobility, 16);
        assert_eq!(r.tendon_actuator_count, 10);
        assert_eq!(r.class, MechanismClass::Underactuated);
        assert!(r.warnings.iter().any(|w| matches!(w, MobilityWarning::Underactuated { .. })));
    }
}
