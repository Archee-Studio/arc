use arc_design::{Design, Node, Quantity, Value};

use super::{
    ActuatorSpec, ENGINE, InertiaTensor, JointKind, JointLimitSpec, LimitKind, MbdError,
    MobilityClass, MobilitySpace, MobilitySpec, check_actuator, check_inertia, check_joint_limit,
    check_mobility,
};

fn num(v: f64) -> Value {
    Value::Number(Quantity::plain(v))
}

fn txt(s: &str) -> Value {
    Value::Text(s.to_owned())
}

fn rec(fields: Vec<(&str, Value)>) -> Value {
    Value::Record(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

#[test]
fn grubler_kutzbach_planar_and_spatial_mobility() {
    let four_bar = check_mobility(&MobilitySpec {
        space: MobilitySpace::Planar,
        links: 4,
        joints: vec![JointKind::Revolute; 4],
        expected_dof: Some(1),
    })
    .unwrap();
    assert_eq!(four_bar.mobility, 1);
    assert_eq!(four_bar.classification, MobilityClass::Mechanism);
    assert!(four_bar.pass);

    let truss_tri = check_mobility(&MobilitySpec {
        space: MobilitySpace::Planar,
        links: 3,
        joints: vec![JointKind::Revolute; 3],
        expected_dof: Some(0),
    })
    .unwrap();
    assert_eq!(truss_tri.mobility, 0);
    assert_eq!(truss_tri.classification, MobilityClass::Structure);
    assert!(truss_tri.pass);

    let spatial_6r = check_mobility(&MobilitySpec {
        space: MobilitySpace::Spatial,
        links: 7,
        joints: vec![JointKind::Revolute; 6],
        expected_dof: Some(6),
    })
    .unwrap();
    assert_eq!(spatial_6r.mobility, 6);
    assert!(spatial_6r.pass);

    let over = check_mobility(&MobilitySpec {
        space: MobilitySpace::Planar,
        links: 4,
        joints: vec![JointKind::Revolute; 5],
        expected_dof: None,
    })
    .unwrap();
    assert_eq!(over.mobility, -1);
    assert_eq!(over.classification, MobilityClass::Overconstrained);
    assert!(!over.pass);
}

#[test]
fn inertia_tensor_realizability_and_triangle_inequality() {
    let box_tensor = InertiaTensor {
        id: "block".to_owned(),
        ixx: 2.0,
        iyy: 3.0,
        izz: 4.0,
        ixy: 0.2,
        ixz: -0.1,
        iyz: 0.3,
    };
    let rep = check_inertia(&box_tensor).unwrap();
    assert!(rep.positive_definite);
    assert!(rep.satisfies_triangle);
    assert!(rep.realizable);
    assert!(rep.triangle_margin > 0.0);

    let bad_triangle = check_inertia(&InertiaTensor {
        id: "impossible".to_owned(),
        ixx: 1.0,
        iyy: 1.0,
        izz: 5.0,
        ixy: 0.0,
        ixz: 0.0,
        iyz: 0.0,
    })
    .unwrap();
    assert!(bad_triangle.positive_definite);
    assert!(!bad_triangle.satisfies_triangle);
    assert!(!bad_triangle.realizable);

    let bad_sign = check_inertia(&InertiaTensor {
        id: "neg".to_owned(),
        ixx: 2.0,
        iyy: 2.0,
        izz: 2.0,
        ixy: 3.0,
        ixz: 0.0,
        iyz: 0.0,
    })
    .unwrap();
    assert!(!bad_sign.positive_definite);
    assert!(!bad_sign.realizable);
}

#[test]
fn newton_euler_actuator_torque_and_power_margin() {
    let ok = check_actuator(&ActuatorSpec {
        id: "servo_a".to_owned(),
        inertia_kg_m2: 0.05,
        alpha_rad_s2: 20.0,
        damping_nms_rad: 0.1,
        omega_rad_s: 10.0,
        load_torque_nm: 3.0,
        rated_torque_nm: 10.0,
        rated_power_w: 100.0,
        safety_factor: 1.5,
    })
    .unwrap();
    assert!((ok.required_torque_nm - 5.0).abs() < 1e-9);
    assert!((ok.required_power_w - 50.0).abs() < 1e-9);
    assert!(ok.pass_torque);
    assert!(ok.pass_power);

    let under = check_actuator(&ActuatorSpec {
        id: "servo_b".to_owned(),
        inertia_kg_m2: 0.05,
        alpha_rad_s2: 20.0,
        damping_nms_rad: 0.1,
        omega_rad_s: 10.0,
        load_torque_nm: 3.0,
        rated_torque_nm: 6.0,
        rated_power_w: 60.0,
        safety_factor: 1.5,
    })
    .unwrap();
    assert!(!under.pass_torque);
    assert!(!under.pass_power);
}

#[test]
fn joint_limit_validation_and_error_handling() {
    let ok = check_joint_limit(&JointLimitSpec {
        id: "j1".to_owned(),
        kind: LimitKind::Revolute,
        min_limit: -1.5,
        max_limit: 1.5,
        position: 1.0,
        velocity: 2.0,
        max_velocity: Some(3.0),
    })
    .unwrap();
    assert!((ok.margin_to_limit - 0.5).abs() < 1e-9);
    assert!(ok.pass_range);
    assert!(ok.pass_velocity);

    let out = check_joint_limit(&JointLimitSpec {
        id: "j2".to_owned(),
        kind: LimitKind::Prismatic,
        min_limit: 0.0,
        max_limit: 0.5,
        position: 0.6,
        velocity: -4.0,
        max_velocity: Some(2.0),
    })
    .unwrap();
    assert!(!out.pass_range);
    assert!(!out.pass_velocity);

    let bad = check_joint_limit(&JointLimitSpec {
        id: "j3".to_owned(),
        kind: LimitKind::Prismatic,
        min_limit: 1.0,
        max_limit: 0.0,
        position: 0.5,
        velocity: 0.0,
        max_velocity: None,
    });
    assert!(matches!(bad, Err(MbdError::InvalidInput(_, _))));
}

#[test]
fn engine_emits_mbd_findings() {
    let mbd_fact = rec(vec![
        (
            "mobility",
            rec(vec![
                ("space", txt("planar")),
                ("links", num(4.0)),
                (
                    "joints",
                    Value::List(vec![
                        txt("revolute"),
                        txt("revolute"),
                        txt("revolute"),
                        txt("revolute"),
                    ]),
                ),
                ("expected_dof", num(1.0)),
            ]),
        ),
        (
            "inertias",
            Value::List(vec![rec(vec![
                ("id", txt("arm")),
                ("ixx", num(1.0)),
                ("iyy", num(1.5)),
                ("izz", num(2.0)),
            ])]),
        ),
        (
            "actuators",
            Value::List(vec![rec(vec![
                ("id", txt("drive1")),
                ("inertia_kg_m2", num(0.02)),
                ("alpha_rad_s2", num(50.0)),
                ("omega_rad_s", num(5.0)),
                ("load_torque_nm", num(4.0)),
                ("rated_torque_nm", num(12.0)),
                ("rated_power_w", num(80.0)),
                ("safety_factor", num(1.5)),
            ])]),
        ),
        (
            "joint_limits",
            Value::List(vec![rec(vec![
                ("id", txt("elbow")),
                ("kind", txt("revolute")),
                ("min_limit", num(-1.0)),
                ("max_limit", num(1.0)),
                ("position", num(1.2)),
                ("velocity", num(0.5)),
                ("max_velocity", num(2.0)),
            ])]),
        ),
    ]);
    let root = Node::told("arm", "rig".to_owned(), vec![("mbd", mbd_fact)]);
    let design = Design {
        arc: "0.1.0".to_owned(),
        file: "test.arcl".to_owned(),
        root,
        checks: Vec::new(),
        overlaps: Vec::new(),
        origins: Vec::new(),
        bases: Vec::new(),
        meets: Vec::new(),
        study: None,
        unread: Vec::new(),
        inferences: Vec::new(),
    };
    assert_eq!(ENGINE.hint, "mbd");
    assert!(ENGINE.asked(&design));
    let answer = (ENGINE.check)(&design).unwrap();
    assert_eq!(answer.findings.len(), 7);
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "mobility.dof" && f.pass)
    );
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "inertia.arm.triangle" && f.pass)
    );
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "actuator.drive1.torque" && f.pass)
    );
    assert!(
        answer
            .findings
            .iter()
            .any(|f| f.check == "joint.elbow.range" && !f.pass)
    );
}
