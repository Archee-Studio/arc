use std::f64::consts::PI;

use arc_design::{Design, Fact, Node, Quantity, Rim, Seat, Value};
use arc_mesh::Skin;
use arc_solid::{Body, Leaf, Outline, Pose, Shape, V3};

use super::{
    JointSpec, SimError, SrdfGroup, box_inertia, build_sim_pack, build_sim_pack_from_chain,
    joint_spec_to_kind, srdf_xml,
};
use crate::body::kin::{Chain, JointKind, Link, Se3};

fn sample_chain() -> (Chain, Vec<String>, Vec<SrdfGroup>) {
    let revolute = JointSpec {
        name: "arm_joint".to_owned(),
        parent: "base_link".to_owned(),
        child: "arm_link".to_owned(),
        kind: "revolute".to_owned(),
        axis: [0.0, 0.0, 2.0],
        origin: [0.0, 0.0, 0.1],
        lower_rad: -PI * 0.5,
        upper_rad: PI * 0.5,
        effort_nm: 30.0,
        velocity_rad_s: 2.0,
    };
    let prismatic = JointSpec {
        name: "tip_joint".to_owned(),
        parent: "arm_link".to_owned(),
        child: "tip_link".to_owned(),
        kind: "prismatic".to_owned(),
        axis: [1.0, 0.0, 0.0],
        origin: [0.25, 0.0, 0.0],
        lower_rad: 0.0,
        upper_rad: 0.3,
        effort_nm: 45.0,
        velocity_rad_s: 1.0,
    };
    let chain = Chain {
        links: vec![
            Link {
                name: "base_link".to_owned(),
                mass_kg: 2.0,
                com_m: [0.0, 0.0, 0.05],
                inertia: box_inertia(2.0, [0.2, 0.2, 0.1]),
                parent: None,
                joint: JointKind::Fixed,
                origin: Se3::identity(),
            },
            Link {
                name: "arm_link".to_owned(),
                mass_kg: 1.2,
                com_m: [0.15, 0.0, 0.0],
                inertia: box_inertia(1.2, [0.3, 0.06, 0.06]),
                parent: Some(0),
                joint: joint_spec_to_kind(&revolute).unwrap(),
                origin: Se3::from_translation(revolute.origin),
            },
            Link {
                name: "tip_link".to_owned(),
                mass_kg: 0.5,
                com_m: [0.05, 0.0, 0.0],
                inertia: box_inertia(0.5, [0.1, 0.05, 0.05]),
                parent: Some(1),
                joint: joint_spec_to_kind(&prismatic).unwrap(),
                origin: Se3::from_translation(prismatic.origin),
            },
        ],
    };
    let meshes = vec![
        "base_link.stl".to_owned(),
        "arm_link.stl".to_owned(),
        "tip_link.stl".to_owned(),
    ];
    let groups = vec![SrdfGroup {
        name: "manipulator".to_owned(),
        base_link: "base_link".to_owned(),
        tip_link: "tip_link".to_owned(),
    }];
    (chain, meshes, groups)
}

#[test]
fn box_inertia_matches_analytical_principal_moments() {
    let i = box_inertia(12.0, [1.0, 2.0, 3.0]);
    assert!((i[0] - 13.0).abs() < 1e-12);
    assert!((i[3] - 10.0).abs() < 1e-12);
    assert!((i[5] - 5.0).abs() < 1e-12);
    assert_eq!(i[1], 0.0);
    assert_eq!(i[2], 0.0);
    assert_eq!(i[4], 0.0);
}

#[test]
fn srdf_xml_emits_moveit2_groups_chains_and_deduplicated_collisions() {
    let links = vec![
        "base_link".to_owned(),
        "arm_link".to_owned(),
        "tip_link".to_owned(),
    ];
    let groups = vec![SrdfGroup {
        name: "arm&main".to_owned(),
        base_link: "base_link".to_owned(),
        tip_link: "tip_link".to_owned(),
    }];
    let pairs = vec![
        ("base_link".to_owned(), "arm_link".to_owned()),
        ("arm_link".to_owned(), "base_link".to_owned()),
        ("arm_link".to_owned(), "tip_link".to_owned()),
        ("tip_link".to_owned(), "tip_link".to_owned()),
    ];
    let xml = srdf_xml("bot", &links, &groups, &pairs).unwrap();
    assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
    assert!(xml.contains("<robot name=\"bot\">"));
    assert!(xml.contains("<group name=\"arm&amp;main\">"));
    assert!(xml.contains("<chain base_link=\"base_link\" tip_link=\"tip_link\"/>"));
    assert_eq!(xml.matches("<disable_collisions ").count(), 2);
    assert!(xml.contains("reason=\"Adjacent\"/>"));
    assert!(xml.ends_with("</robot>\n"));
}

#[test]
fn srdf_xml_rejects_empty_links_and_unknown_group_endpoints() {
    assert_eq!(srdf_xml("empty", &[], &[], &[]), Err(SimError::Empty));
    let links = vec!["base".to_owned()];
    let bad_group = vec![SrdfGroup {
        name: "main".to_owned(),
        base_link: "base".to_owned(),
        tip_link: "missing".to_owned(),
    }];
    assert_eq!(
        srdf_xml("bad", &links, &bad_group, &[]),
        Err(SimError::InvalidJoint {
            name: "main".to_owned()
        })
    );
}

#[test]
fn build_sim_pack_from_chain_synchronizes_urdf_srdf_and_mjcf() {
    let (chain, meshes, groups) = sample_chain();
    let pack = build_sim_pack_from_chain("rover_arm", &chain, &meshes, &groups).unwrap();
    assert_eq!(pack.robot_name, "rover_arm");
    assert_eq!(pack.link_count, 3);
    assert_eq!(pack.joint_count, 2);
    assert!((pack.total_mass_kg - 3.7).abs() < 1e-12);
    assert!(pack.urdf.contains("<robot name=\"rover_arm\">"));
    assert!(pack.urdf.contains("type=\"revolute\""));
    assert!(pack.urdf.contains("type=\"prismatic\""));
    assert!(pack.srdf.contains("<group name=\"manipulator\">"));
    assert!(
        pack.srdf
            .contains("<chain base_link=\"base_link\" tip_link=\"tip_link\"/>")
    );
    assert!(pack.srdf.contains(
        "<disable_collisions link1=\"base_link\" link2=\"arm_link\" reason=\"Adjacent\"/>"
    ));
    assert!(pack.mjcf.contains("<mujoco model=\"rover_arm\">"));
    assert!(pack.mjcf.contains("type=\"hinge\""));
    assert!(pack.mjcf.contains("type=\"slide\""));
}

#[test]
fn joint_spec_validation_rejects_bad_kind_and_limits() {
    let bad_kind = JointSpec {
        name: "j0".to_owned(),
        parent: "a".to_owned(),
        child: "b".to_owned(),
        kind: "spherical".to_owned(),
        axis: [0.0, 0.0, 1.0],
        origin: [0.0, 0.0, 0.0],
        lower_rad: -1.0,
        upper_rad: 1.0,
        effort_nm: 10.0,
        velocity_rad_s: 1.0,
    };
    assert_eq!(
        joint_spec_to_kind(&bad_kind),
        Err(SimError::InvalidJoint {
            name: "j0".to_owned()
        })
    );
    let bad_limits = JointSpec {
        kind: "revolute".to_owned(),
        lower_rad: 2.0,
        upper_rad: 1.0,
        ..bad_kind
    };
    assert_eq!(
        joint_spec_to_kind(&bad_limits),
        Err(SimError::InvalidJoint {
            name: "j0".to_owned()
        })
    );
}

fn empty_node(name: &str, path: &str, facts: Vec<Fact>, nodes: Vec<Node>) -> Node {
    Node {
        name: name.to_owned(),
        path: path.to_owned(),
        of: "part".to_owned(),
        solid: true,
        cut: false,
        rim: Rim::Whole,
        facts,
        poses: vec![Pose::default()],
        pieces: Vec::new(),
        piece_kinds: Vec::new(),
        piece_edge_kinds: Vec::new(),
        host: None,
        seat: Seat::default(),
        sunk: None,
        loose: false,
        shifts: Vec::new(),
        evens: Vec::new(),
        rounds: Vec::new(),
        rests: Vec::new(),
        role: None,
        frame: None,
        nodes,
    }
}

fn text_fact(name: &str, value: &str) -> Fact {
    Fact {
        name: name.to_owned(),
        value: Value::Text(value.to_owned()),
        formula: String::new(),
        input: true,
        hidden: false,
        file: String::new(),
        line: 0,
        spot: None,
        origin: None,
        rests: Vec::new(),
    }
}

fn num_fact(name: &str, base: f64) -> Fact {
    Fact {
        name: name.to_owned(),
        value: Value::Number(Quantity {
            base,
            dims: [0; 5],
            unit: None,
            fit: None,
            worked: false,
        }),
        formula: String::new(),
        input: true,
        hidden: false,
        file: String::new(),
        line: 0,
        spot: None,
        origin: None,
        rests: Vec::new(),
    }
}

fn cube_body(path: &str, size_mm: f64) -> Body {
    let outline = Outline::polygon(&[
        (0.0, 0.0),
        (size_mm, 0.0),
        (size_mm, size_mm),
        (0.0, size_mm),
    ]);
    Body {
        path: path.to_owned(),
        leaves: vec![Leaf::new(
            path,
            Shape::Extrude {
                outline,
                length: size_mm,
            },
            Pose::default(),
        )],
    }
}

fn tetra_skin(size_mm: f64) -> Skin {
    Skin {
        points: vec![
            V3::new(0.0, 0.0, 0.0),
            V3::new(size_mm, 0.0, 0.0),
            V3::new(0.0, size_mm, 0.0),
            V3::new(0.0, 0.0, size_mm),
        ],
        faces: vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]],
        on: Vec::new(),
        surfaces: Vec::new(),
    }
}

#[test]
fn build_sim_pack_from_design_bodies_and_skins_emits_all_three_formats() {
    let base = empty_node("base", "rig.base", Vec::new(), Vec::new());
    let link = empty_node(
        "link",
        "rig.link",
        vec![
            text_fact("joint_kind", "revolute"),
            num_fact("joint_lower", -1.5),
            num_fact("joint_upper", 1.5),
            num_fact("joint_effort", 25.0),
            num_fact("joint_velocity", 3.0),
        ],
        Vec::new(),
    );
    let root = empty_node("rig", "rig", Vec::new(), vec![base, link]);
    let design = Design {
        arc: "0.1.0".to_owned(),
        file: "rig.arcl".to_owned(),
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
    let bodies = vec![cube_body("rig.base", 100.0), cube_body("rig.link", 60.0)];
    let skins = vec![
        ("rig.base".to_owned(), tetra_skin(100.0)),
        ("rig.link".to_owned(), tetra_skin(60.0)),
    ];
    let pack = build_sim_pack(&design, &bodies, &skins).unwrap();
    assert_eq!(pack.robot_name, "rig");
    assert_eq!(pack.link_count, 2);
    assert_eq!(pack.joint_count, 1);
    assert!(pack.total_mass_kg > 0.0);
    assert!(pack.urdf.contains("ixx="));
    assert!(pack.urdf.contains("iyy="));
    assert!(pack.urdf.contains("izz="));
    assert!(pack.urdf.contains("type=\"revolute\""));
    assert!(pack.srdf.contains("<group name=\"rig_chain\">"));
    assert!(pack.srdf.contains(
        "<disable_collisions link1=\"rig.base\" link2=\"rig.link\" reason=\"Adjacent\"/>"
    ));
    assert!(pack.mjcf.contains("type=\"hinge\""));
}
