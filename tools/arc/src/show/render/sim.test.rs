use std::f64::consts::PI;

use super::{SimError, clamp_inertia, inertia_eigenvalues, mjcf_xml, urdf_xml, valid_inertia};
use crate::body::kin::{Chain, JointKind, Link, Se3};

fn link(name: &str, parent: Option<usize>, joint: JointKind, origin: Se3) -> Link {
    Link {
        name: name.to_owned(),
        mass_kg: 1.5,
        com_m: [0.0, 0.0, 0.05],
        inertia: [0.01, 0.0, 0.0, 0.02, 0.0, 0.025],
        parent,
        joint,
        origin,
    }
}

fn two_joint_arm() -> (Chain, Vec<String>) {
    let chain = Chain {
        links: vec![
            link("base", None, JointKind::Fixed, Se3::identity()),
            link(
                "shoulder",
                Some(0),
                JointKind::Revolute {
                    axis: [0.0, 0.0, 3.0],
                    lower: -PI,
                    upper: PI,
                    effort: 42.0,
                    velocity: 2.5,
                },
                Se3::from_translation([0.0, 0.0, 0.1]),
            ),
            link(
                "slider",
                Some(1),
                JointKind::Prismatic {
                    axis: [2.0, 0.0, 0.0],
                    lower: 0.0,
                    upper: 0.4,
                    effort: 55.0,
                    velocity: 1.2,
                },
                Se3::from_translation([0.3, 0.0, 0.0]),
            ),
        ],
    };
    let meshes = vec![
        "base.stl".to_owned(),
        "shoulder.stl".to_owned(),
        "slider.stl".to_owned(),
    ];
    (chain, meshes)
}

#[test]
fn urdf_emits_dynamics_material_utf8_and_normalized_axes() {
    let (chain, meshes) = two_joint_arm();
    let xml = urdf_xml("arm", &chain, &meshes).unwrap();
    assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(xml.contains("<material name=\"arc_metal\">"));
    assert!(xml.contains("<color rgba=\"0.72 0.74 0.78 1.0\"/>"));
    assert!(xml.contains("<visual>"));
    assert!(xml.contains("<collision>"));
    assert!(xml.contains("<dynamics damping=\"0.0\" friction=\"0.0\"/>"));
    assert!(xml.contains("<axis xyz=\"0.000000000e0 0.000000000e0 1.000000000e0\"/>"));
    assert!(xml.contains("<axis xyz=\"1.000000000e0 0.000000000e0 0.000000000e0\"/>"));
    assert_eq!(xml.matches("<material name=\"arc_metal\"/>").count(), 3);
    assert_eq!(
        xml.matches("<dynamics damping=\"0.0\" friction=\"0.0\"/>")
            .count(),
        2
    );
}

#[test]
fn mjcf_emits_option_limits_contacts_actuators_sensors_and_unit_axes() {
    let (chain, meshes) = two_joint_arm();
    let xml = mjcf_xml("arm", &chain, &meshes).unwrap();
    assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(xml.contains("<compiler angle=\"radian\"/>"));
    assert!(xml.contains(
        "<option gravity=\"0 0 -9.81\" timestep=\"0.002\" integrator=\"implicitfast\"/>"
    ));
    assert!(xml.contains("<material name=\"arc_metal\" rgba=\"0.72 0.74 0.78 1\"/>"));
    assert!(xml.contains(
        "type=\"hinge\" axis=\"0.000000000e0 0.000000000e0 1.000000000e0\" limited=\"true\""
    ));
    assert!(xml.contains(
        "type=\"slide\" axis=\"1.000000000e0 0.000000000e0 0.000000000e0\" limited=\"true\""
    ));
    assert!(xml.contains("damping=\"0\" armature=\"0\"/>"));
    assert!(xml.contains("<contact>"));
    assert!(
        xml.contains(
            "<exclude name=\"shoulder_parent_exclude\" body1=\"base\" body2=\"shoulder\"/>"
        )
    );
    assert!(
        xml.contains(
            "<exclude name=\"slider_parent_exclude\" body1=\"shoulder\" body2=\"slider\"/>"
        )
    );
    assert!(xml.contains(
        "<motor name=\"shoulder_motor\" joint=\"shoulder_joint\" ctrllimited=\"true\" gear=\"1\""
    ));
    assert!(xml.contains(
        "<motor name=\"slider_motor\" joint=\"slider_joint\" ctrllimited=\"true\" gear=\"1\""
    ));
    assert!(xml.contains("<sensor>"));
    assert!(xml.contains("<jointpos name=\"shoulder_pos\" joint=\"shoulder_joint\"/>"));
    assert!(xml.contains("<jointvel name=\"shoulder_vel\" joint=\"shoulder_joint\"/>"));
    assert!(xml.contains("<actuatorfrc name=\"shoulder_frc\" actuator=\"shoulder_motor\"/>"));
    assert!(xml.contains("<jointpos name=\"slider_pos\" joint=\"slider_joint\"/>"));
    assert!(xml.contains("<jointvel name=\"slider_vel\" joint=\"slider_joint\"/>"));
    assert!(xml.contains("<actuatorfrc name=\"slider_frc\" actuator=\"slider_motor\"/>"));
}

#[test]
fn mjcf_omits_empty_contact_actuator_and_sensor_sections() {
    let chain = Chain {
        links: vec![link("solo", None, JointKind::Fixed, Se3::identity())],
    };
    let meshes = vec!["solo.stl".to_owned()];
    let xml = mjcf_xml("solo", &chain, &meshes).unwrap();
    assert!(!xml.contains("<contact>"));
    assert!(!xml.contains("<actuator>"));
    assert!(!xml.contains("<sensor>"));
    assert!(xml.contains("<mesh name=\"solo_mesh\" file=\"solo.stl\"/>"));
}

#[test]
fn inertia_validation_enforces_spd_and_triangle_inequality() {
    assert!(valid_inertia([0.01, 0.0, 0.0, 0.02, 0.0, 0.025]));
    assert!(valid_inertia([1.0, 0.0, 0.0, 1.0, 0.0, 2.0]));
    assert!(valid_inertia([0.02, 0.005, -0.002, 0.03, 0.004, 0.04]));
    assert!(!valid_inertia([1.0, 2.0, 0.0, 1.0, 0.0, 1.0]));
    assert!(!valid_inertia([1.0, 0.0, 0.0, 1.0, 0.0, 5.0]));
    assert!(!valid_inertia([f64::NAN, 0.0, 0.0, 1.0, 0.0, 1.0]));

    let eigs = inertia_eigenvalues([3.0, 1.0, 0.0, 3.0, 0.0, 5.0]);
    assert!((eigs[0] - 2.0).abs() < 1e-12);
    assert!((eigs[1] - 4.0).abs() < 1e-12);
    assert!((eigs[2] - 5.0).abs() < 1e-12);

    let rotated = [0.02, 0.01, 0.005, 0.03, -0.004, 0.04];
    let reigs = inertia_eigenvalues(rotated);
    let trace = rotated[0] + rotated[3] + rotated[5];
    assert!((reigs[0] + reigs[1] + reigs[2] - trace).abs() < 1e-12);

    let clamped = clamp_inertia([1.0, 0.0, 0.0, 1.0, 0.0, 5.0]);
    assert!(valid_inertia(clamped));
}

#[test]
fn rejects_duplicate_names_cycles_bad_origin_and_bad_joints() {
    let (mut dup, meshes) = two_joint_arm();
    dup.links[2].name = "shoulder".to_owned();
    assert_eq!(
        urdf_xml("dup", &dup, &meshes),
        Err(SimError::DuplicateLink {
            name: "shoulder".to_owned()
        })
    );

    let (mut cyc, meshes) = two_joint_arm();
    cyc.links[0].parent = Some(2);
    assert!(matches!(
        mjcf_xml("cyc", &cyc, &meshes),
        Err(SimError::Cycle { .. })
    ));

    let (mut bad_origin, meshes) = two_joint_arm();
    bad_origin.links[1].origin.pos[0] = f64::INFINITY;
    assert_eq!(
        urdf_xml("orig", &bad_origin, &meshes),
        Err(SimError::InvalidOrigin {
            name: "shoulder".to_owned()
        })
    );

    let (mut bad_axis, meshes) = two_joint_arm();
    bad_axis.links[1].joint = JointKind::Revolute {
        axis: [0.0, 0.0, 0.0],
        lower: -1.0,
        upper: 1.0,
        effort: 10.0,
        velocity: 1.0,
    };
    assert_eq!(
        mjcf_xml("axis", &bad_axis, &meshes),
        Err(SimError::InvalidJoint {
            name: "shoulder".to_owned()
        })
    );

    let (mut bad_limits, meshes) = two_joint_arm();
    bad_limits.links[1].joint = JointKind::Revolute {
        axis: [0.0, 0.0, 1.0],
        lower: 1.0,
        upper: -1.0,
        effort: 10.0,
        velocity: 1.0,
    };
    assert_eq!(
        urdf_xml("lim", &bad_limits, &meshes),
        Err(SimError::InvalidJoint {
            name: "shoulder".to_owned()
        })
    );

    let (mut bad_effort, meshes) = two_joint_arm();
    bad_effort.links[2].joint = JointKind::Prismatic {
        axis: [1.0, 0.0, 0.0],
        lower: 0.0,
        upper: 0.5,
        effort: -5.0,
        velocity: 1.0,
    };
    assert_eq!(
        urdf_xml("eff", &bad_effort, &meshes),
        Err(SimError::InvalidJoint {
            name: "slider".to_owned()
        })
    );

    let (mut bad_tri, meshes) = two_joint_arm();
    bad_tri.links[0].inertia = [1.0, 0.0, 0.0, 1.0, 0.0, 5.0];
    assert_eq!(
        mjcf_xml("tri", &bad_tri, &meshes),
        Err(SimError::InvalidInertia {
            name: "base".to_owned()
        })
    );
}
