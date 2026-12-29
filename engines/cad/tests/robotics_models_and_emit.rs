use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI};

use arc_kernel::geom::{Transform3, Vec3};
use arc_cad::robotics::{
    ActuatorSpec, GeomPlacement, InertiaTensor, Inertial, Joint, JointKind, JointLimits, Link,
    LoopConstraint, Payload, RobotModel, RoboticsError, Site, TendonSpec, TouchSensor, VisualGeom,
    analyze_singularity, check_gravity_torque_margins, emit_mjcf, emit_sdf, emit_urdf, escape_xml,
    forward_kinematics, geometric_jacobian, gravity_torques, linear_manipulability,
    numerical_jacobian, parse_robot_quantity, principal_moments, validate_inertia, validate_robot,
    write_robot_bundle, yoshikawa_manipulability,
};
use arc_sys::fs::{Fs, MemFs};
use arc_kernel::units::Dims;

fn approx_eq(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn tf_xyz(x: f64, y: f64, z: f64) -> Transform3 {
    Transform3::from_translation(Vec3::new(x, y, z)).unwrap_or(Transform3::IDENTITY)
}

fn humanoid_arm_6dof() -> RobotModel {
    let links = vec![
        Link {
            name: String::from("torso_base"),
            inertial: Some(Inertial::solid_box(4.5, Vec3::new(0.18, 0.24, 0.20), Vec3::ZERO).unwrap_or(Inertial {
                mass_kg: 4.5,
                com: Vec3::ZERO,
                inertia_tensor: InertiaTensor::diagonal(0.04, 0.04, 0.03),
            })),
            visual: Some(GeomPlacement {
                origin: Transform3::IDENTITY,
                geom: VisualGeom::Mesh {
                    uri: String::from("meshes/torso.stl"),
                    scale: Vec3::new(1.0, 1.0, 1.0),
                },
            }),
            collision: Some(GeomPlacement {
                origin: Transform3::IDENTITY,
                geom: VisualGeom::Box {
                    size: Vec3::new(0.18, 0.24, 0.20),
                },
            }),
        },
        Link {
            name: String::from("shoulder_pitch_link"),
            inertial: Some(Inertial {
                mass_kg: 1.45,
                com: Vec3::ZERO,
                inertia_tensor: InertiaTensor::diagonal(0.008, 0.008, 0.006),
            }),
            visual: None,
            collision: None,
        },
        Link {
            name: String::from("shoulder_roll_link"),
            inertial: Some(Inertial {
                mass_kg: 1.45,
                com: Vec3::ZERO,
                inertia_tensor: InertiaTensor::diagonal(0.008, 0.008, 0.006),
            }),
            visual: None,
            collision: None,
        },
        Link {
            name: String::from("upper_arm"),
            inertial: Some(Inertial {
                mass_kg: 1.45,
                com: Vec3::new(0.14, 0.0, 0.0),
                inertia_tensor: InertiaTensor::diagonal(0.006, 0.014, 0.014),
            }),
            visual: Some(GeomPlacement {
                origin: tf_xyz(0.14, 0.0, 0.0),
                geom: VisualGeom::Cylinder {
                    radius: 0.038,
                    length: 0.28,
                },
            }),
            collision: None,
        },
        Link {
            name: String::from("forearm"),
            inertial: Some(Inertial {
                mass_kg: 1.25,
                com: Vec3::new(0.13, 0.0, 0.0),
                inertia_tensor: InertiaTensor::diagonal(0.005, 0.011, 0.011),
            }),
            visual: None,
            collision: None,
        },
        Link {
            name: String::from("wrist_link"),
            inertial: Some(Inertial {
                mass_kg: 0.65,
                com: Vec3::new(0.055, 0.0, 0.0),
                inertia_tensor: InertiaTensor::diagonal(0.002, 0.003, 0.003),
            }),
            visual: None,
            collision: None,
        },
        Link {
            name: String::from("ee_flange"),
            inertial: Some(Inertial::sphere(0.35, 0.025, Vec3::new(0.02, 0.0, 0.0)).unwrap_or(Inertial {
                mass_kg: 0.35,
                com: Vec3::new(0.02, 0.0, 0.0),
                inertia_tensor: InertiaTensor::diagonal(0.001, 0.001, 0.001),
            })),
            visual: Some(GeomPlacement {
                origin: Transform3::IDENTITY,
                geom: VisualGeom::Sphere { radius: 0.025 },
            }),
            collision: None,
        },
    ];
    let joints = vec![
        Joint {
            name: String::from("j1_shoulder_pitch"),
            kind: JointKind::Revolute,
            parent: String::from("torso_base"),
            child: String::from("shoulder_pitch_link"),
            origin: tf_xyz(0.0, 0.0, 0.10),
            axis: Vec3::UNIT_Y,
            secondary_axis: None,
            limits: Some(JointLimits {
                lower: -PI,
                upper: PI,
                effort_nm: 95.0,
                velocity_rad_s: 4.5,
            }),
            actuator: Some(ActuatorSpec::motor(95.0, 80.0, 4.5, (-95.0, 95.0))),
        },
        Joint {
            name: String::from("j2_shoulder_roll"),
            kind: JointKind::Revolute,
            parent: String::from("shoulder_pitch_link"),
            child: String::from("shoulder_roll_link"),
            origin: Transform3::IDENTITY,
            axis: Vec3::UNIT_X,
            secondary_axis: None,
            limits: Some(JointLimits {
                lower: -1.57,
                upper: 1.57,
                effort_nm: 95.0,
                velocity_rad_s: 4.5,
            }),
            actuator: Some(ActuatorSpec::position(95.0, 80.0, 4.5, (-1.57, 1.57), 220.0)),
        },
        Joint {
            name: String::from("j3_shoulder_yaw"),
            kind: JointKind::Revolute,
            parent: String::from("shoulder_roll_link"),
            child: String::from("upper_arm"),
            origin: Transform3::IDENTITY,
            axis: Vec3::UNIT_Z,
            secondary_axis: None,
            limits: Some(JointLimits {
                lower: -2.5,
                upper: 2.5,
                effort_nm: 65.0,
                velocity_rad_s: 4.5,
            }),
            actuator: None,
        },
        Joint {
            name: String::from("j4_elbow_pitch"),
            kind: JointKind::Revolute,
            parent: String::from("upper_arm"),
            child: String::from("forearm"),
            origin: tf_xyz(0.28, 0.0, 0.0),
            axis: Vec3::UNIT_Y,
            secondary_axis: None,
            limits: Some(JointLimits {
                lower: -2.4,
                upper: 2.4,
                effort_nm: 65.0,
                velocity_rad_s: 4.5,
            }),
            actuator: None,
        },
        Joint {
            name: String::from("j5_wrist_pitch"),
            kind: JointKind::Revolute,
            parent: String::from("forearm"),
            child: String::from("wrist_link"),
            origin: tf_xyz(0.26, 0.0, 0.0),
            axis: Vec3::UNIT_Y,
            secondary_axis: None,
            limits: Some(JointLimits {
                lower: -1.8,
                upper: 1.8,
                effort_nm: 28.0,
                velocity_rad_s: 6.0,
            }),
            actuator: None,
        },
        Joint {
            name: String::from("j6_wrist_roll"),
            kind: JointKind::Continuous,
            parent: String::from("wrist_link"),
            child: String::from("ee_flange"),
            origin: tf_xyz(0.11, 0.0, 0.0),
            axis: Vec3::UNIT_X,
            secondary_axis: None,
            limits: Some(JointLimits {
                lower: -PI,
                upper: PI,
                effort_nm: 28.0,
                velocity_rad_s: 6.0,
            }),
            actuator: None,
        },
    ];
    RobotModel::serial("humanoid_arm_6dof", links, joints)
}

#[test]
fn fk_gravity_and_analytical_vs_numerical_jacobian() {
    let model = humanoid_arm_6dof();
    assert!(validate_robot(&model).is_ok());
    assert!(parse_robot_quantity(95.0, "N*m/rad", Dims::TORQUE).is_ok());

    let mut q_bent = BTreeMap::new();
    q_bent.insert(String::from("j4_elbow_pitch"), -FRAC_PI_2);
    let fk = forward_kinematics(&model, &q_bent);
    assert!(fk.is_ok());
    if let Ok(map) = fk {
        let ee = map.get("ee_flange").copied().unwrap_or(Transform3::IDENTITY);
        assert!(approx_eq(ee.translation().x, 0.28, 1e-9));
        assert!(approx_eq(ee.translation().z, 0.47, 1e-9));
    }

    let gravity = Vec3::new(0.0, 0.0, -9.80665);
    let nominal = Payload {
        link: String::from("ee_flange"),
        mass_kg: 5.0,
        com_offset: Vec3::ZERO,
    };
    let rep = gravity_torques(&model, &BTreeMap::new(), gravity, Some(&nominal));
    assert!(rep.is_ok());
    assert!(check_gravity_torque_margins(&model, &BTreeMap::new(), gravity, Some(&nominal)).is_ok());
    let overload = Payload {
        link: String::from("ee_flange"),
        mass_kg: 20.0,
        com_offset: Vec3::ZERO,
    };
    assert!(matches!(
        check_gravity_torque_margins(&model, &BTreeMap::new(), gravity, Some(&overload)),
        Err(RoboticsError::TorqueLimitExceeded { .. })
    ));

    let mut q_gen = BTreeMap::new();
    q_gen.insert(String::from("j1_shoulder_pitch"), 0.35);
    q_gen.insert(String::from("j2_shoulder_roll"), 0.25);
    q_gen.insert(String::from("j3_shoulder_yaw"), 0.40);
    q_gen.insert(String::from("j4_elbow_pitch"), -0.95);
    q_gen.insert(String::from("j5_wrist_pitch"), 0.60);
    let ja = geometric_jacobian(&model, &q_gen, "ee_flange");
    let jn = numerical_jacobian(&model, &q_gen, "ee_flange");
    assert!(ja.is_ok() && jn.is_ok());
    if let (Ok(a), Ok(n)) = (ja, jn) {
        for (ca, cn) in a.columns.iter().zip(n.columns.iter()) {
            for (va, vn) in ca.iter().zip(cn.iter()) {
                assert!(approx_eq(*va, *vn, 1e-5));
            }
        }
        let sing = analyze_singularity(&a, 1e-4);
        assert!(!sing.is_singular);
        assert!(sing.condition_number.is_finite());
        assert!(yoshikawa_manipulability(&a) > 1e-6);
        assert!(linear_manipulability(&a) > 1e-4);
    }
    if let Ok(j_ext) = geometric_jacobian(&model, &BTreeMap::new(), "ee_flange") {
        let sing = analyze_singularity(&j_ext, 1e-4);
        assert!(sing.is_singular);
    }
}

#[test]
fn validates_inertia_and_extra_references() {
    let diag = InertiaTensor::diagonal(0.01, 0.02, 0.025);
    let pm = principal_moments(&diag);
    assert!(approx_eq(pm[0], 0.01, 1e-12) && approx_eq(pm[2], 0.025, 1e-12));

    let non_pd = Inertial {
        mass_kg: 1.0,
        com: Vec3::ZERO,
        inertia_tensor: InertiaTensor::symmetric(0.01, 0.01, 0.01, 0.02, 0.0, 0.0),
    };
    assert!(matches!(
        validate_inertia("arm", &non_pd),
        Err(RoboticsError::NonPositiveDefiniteInertia { minor: 2, .. })
    ));

    let mut bad_loop = humanoid_arm_6dof();
    bad_loop.loop_constraints.push(LoopConstraint::SphericalConnect {
        name: String::from("bad"),
        site_a: String::from("missing_a"),
        site_b: String::from("missing_b"),
    });
    assert!(matches!(validate_robot(&bad_loop), Err(RoboticsError::UnknownSite { .. })));

    let mut bad_tendon = humanoid_arm_6dof();
    bad_tendon.sites.push(Site {
        name: String::from("s1"),
        link: String::from("torso_base"),
        origin: Transform3::IDENTITY,
    });
    bad_tendon.tendons.push(TendonSpec {
        name: String::from("t1"),
        via_sites: vec![String::from("s1")],
        stiffness: 1.0,
        damping: 0.1,
        min_length: 0.05,
        max_length: 0.1,
        actuator_force_n: 5.0,
    });
    assert!(matches!(validate_robot(&bad_tendon), Err(RoboticsError::InvalidTendon { .. })));
}

#[test]
fn emits_mjcf_urdf_sdf_with_loops_tendons_sensors_and_bundle() {
    let mut model = humanoid_arm_6dof();
    model.sites.push(Site {
        name: String::from("base_site"),
        link: String::from("torso_base"),
        origin: Transform3::IDENTITY,
    });
    model.sites.push(Site {
        name: String::from("upper_site"),
        link: String::from("upper_arm"),
        origin: tf_xyz(0.14, 0.0, 0.0),
    });
    model.sites.push(Site {
        name: String::from("ee_site"),
        link: String::from("ee_flange"),
        origin: tf_xyz(0.02, 0.0, 0.0),
    });
    model.loop_constraints.push(LoopConstraint::SphericalConnect {
        name: String::from("aux_connect"),
        site_a: String::from("base_site"),
        site_b: String::from("upper_site"),
    });
    model.loop_constraints.push(LoopConstraint::Weld {
        name: String::from("fixture_weld"),
        site_a: String::from("base_site"),
        site_b: String::from("ee_site"),
        rel_pose: None,
    });
    model.tendons.push(TendonSpec {
        name: String::from("elbow_tendon"),
        via_sites: vec![String::from("base_site"), String::from("upper_site"), String::from("ee_site")],
        stiffness: 12.0,
        damping: 0.3,
        min_length: 0.1,
        max_length: 0.9,
        actuator_force_n: 40.0,
    });
    model.touch_sensors.push(TouchSensor {
        name: String::from("ee_touch"),
        site: String::from("ee_site"),
        max_force_n: 50.0,
    });

    assert_eq!(escape_xml("a&<b>\"c'"), "a&amp;&lt;b&gt;&quot;c&apos;");
    let urdf = emit_urdf(&model);
    let sdf = emit_sdf(&model);
    let mjcf = emit_mjcf(&model);
    assert!(urdf.is_ok() && sdf.is_ok() && mjcf.is_ok());
    if let (Ok(u), Ok(s), Ok(m)) = (urdf, sdf, mjcf) {
        assert!(u.contains("<mesh filename=\"meshes/torso.stl\""));
        assert!(s.contains("<sdf version=\"1.9\">"));
        assert!(s.contains("<sensor name=\"ee_touch\" type=\"contact\">"));
        assert!(m.contains("<compiler angle=\"radian\" autolimits=\"true\"/>"));
        assert!(m.contains("<option timestep=\"0.002\"/>"));
        assert!(m.contains("<asset>"));
        assert!(m.contains("<equality>"));
        assert!(m.contains("<connect name=\"aux_connect\""));
        assert!(m.contains("<weld name=\"fixture_weld\""));
        assert!(m.contains("<tendon>"));
        assert!(m.contains("<spatial damping=\"0.3\" limited=\"true\" name=\"elbow_tendon\""));
        assert!(m.contains("<motor ctrlrange=\"-95.0 95.0\" forcerange=\"-95.0 95.0\" gear=\"80.0\""));
        assert!(m.contains("<position ctrlrange=\"-1.57 1.57\""));
        assert!(m.contains("<touch name=\"ee_touch\" site=\"ee_site\"/>"));
        assert!(m.contains("<jointpos joint=\"j1_shoulder_pitch\""));
        assert!(m.contains("<actuatorfrc actuator=\"elbow_tendon_motor\""));
    }

    let mut fs_a = MemFs::new();
    let mut fs_b = MemFs::new();
    let ba = write_robot_bundle(&mut fs_a, "out/robotics", &model);
    let bb = write_robot_bundle(&mut fs_b, "out/robotics", &model);
    assert!(ba.is_ok() && bb.is_ok());
    if let (Ok(a), Ok(b)) = (ba, bb) {
        assert_eq!(a, b);
        assert!(fs_a.exists(&a.urdf_path).unwrap_or(false));
        assert!(fs_a.exists(&a.sdf_path).unwrap_or(false));
        assert!(fs_a.exists(&a.mjcf_path).unwrap_or(false));
    }
}

#[test]
fn emits_valid_mjcf_for_universal_and_planar_actuators() {
    let lim = JointLimits { lower: -1.0, upper: 1.0, effort_nm: 10.0, velocity_rad_s: 2.0 };
    let links = vec![
        Link { name: String::from("base"), inertial: None, visual: None, collision: None },
        Link { name: String::from("mid"), inertial: None, visual: None, collision: None },
        Link { name: String::from("tip"), inertial: None, visual: None, collision: None },
    ];
    let joints = vec![
        Joint {
            name: String::from("u_j"),
            kind: JointKind::Universal,
            parent: String::from("base"),
            child: String::from("mid"),
            origin: Transform3::IDENTITY,
            axis: Vec3::UNIT_X,
            secondary_axis: Some(Vec3::UNIT_Y),
            limits: Some(lim),
            actuator: Some(ActuatorSpec::motor(10.0, 1.0, 2.0, (-10.0, 10.0))),
        },
        Joint {
            name: String::from("p_j"),
            kind: JointKind::Planar,
            parent: String::from("mid"),
            child: String::from("tip"),
            origin: Transform3::IDENTITY,
            axis: Vec3::UNIT_Z,
            secondary_axis: None,
            limits: Some(lim),
            actuator: None,
        },
    ];
    let mjcf = emit_mjcf(&RobotModel::serial("multi_dof", links, joints));
    assert!(mjcf.is_ok());
    if let Ok(xml) = mjcf {
        assert!(!xml.contains("joint=\"u_j\""));
        assert!(!xml.contains("joint=\"p_j\""));
        for sub in ["u_j_u1", "u_j_u2", "p_j_tx", "p_j_ty", "p_j_rz"] {
            assert!(xml.contains(&format!("joint=\"{sub}\"")), "missing {sub} in {xml}");
        }
    }
}

#[test]
fn rejects_path_traversal_in_robot_model_name() {
    let links = vec![Link {
        name: String::from("base"),
        inertial: None,
        visual: None,
        collision: None,
    }];
    for bad in ["../escape", "sub/robot", "a\\b", "bad\nname"] {
        let model = RobotModel::serial(bad, links.clone(), vec![]);
        assert!(emit_mjcf(&model).is_err(), "expected rejection for {bad:?}");
    }
}
