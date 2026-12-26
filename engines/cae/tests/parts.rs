#![expect(
    clippy::panic,
    reason = "test helpers fail loudly when a fixture id or lookup is impossible"
)]

use arc_cae::parts::{
    BeamTheory, Dof, ElementKind, Frame, Id, LoadCase, Material, Member, Node, Prescribed, Profile,
    Section, Support,
};

fn id(text: &str) -> Id {
    Id::parse(text).unwrap_or_else(|error| panic!("{error}"))
}

fn node(name: &str, at: [f64; 3]) -> Node {
    let [x_m, y_m, z_m] = at;
    Node {
        id: id(name),
        x_m,
        y_m,
        z_m,
    }
}

fn material() -> Material {
    Material {
        id: id("steel"),
        e_pa: 210e9,
        nu: 0.3,
        yield_pa: None,
        density_kg_m3: None,
    }
}

fn section() -> Section {
    Section {
        id: id("square"),
        profile: Profile::Rect {
            height_m: 0.05,
            width_m: 0.05,
        },
    }
}

fn member() -> Member {
    Member {
        id: id("m1"),
        n1: id("a"),
        n2: id("b"),
        section: id("square"),
        material: id("steel"),
        normal: None,
        kind: ElementKind::Frame,
        theory: BeamTheory::EulerBernoulli,
    }
}

fn frame() -> Frame {
    Frame {
        nodes: vec![node("a", [0.0, 0.0, 0.0]), node("b", [1.0, 0.0, 0.0])],
        materials: vec![material()],
        sections: vec![section()],
        members: vec![member()],
        supports: None,
        load_cases: None,
    }
}

#[test]
fn ids_follow_the_one_pattern() {
    assert!(Id::parse("cae_frame").is_ok());
    assert!(Id::parse("A1").is_ok());
    assert!(Id::parse("").is_err());
    assert!(Id::parse("1node").is_err());
    assert!(Id::parse("node-1").is_err());
    assert!(Id::parse(&"a".repeat(41)).is_err());
    assert!(Id::parse("a").is_ok());
}

#[test]
fn a_frame_refuses_broken_references() {
    let mut broken = frame();
    if let Some(m) = broken.members.first_mut() {
        m.n2 = id("ghost");
    }
    assert!(broken.validate().is_err());

    let mut duplicate = frame();
    duplicate.nodes.push(node("a", [2.0, 0.0, 0.0]));
    assert!(duplicate.validate().is_err());

    let mut zero = frame();
    zero.nodes = vec![node("a", [0.0, 0.0, 0.0]), node("b", [0.0, 0.0, 0.0])];
    assert!(zero.validate().is_err());

    let mut parallel = frame();
    if let Some(m) = parallel.members.first_mut() {
        m.normal = Some([1.0, 0.0, 0.0]);
    }
    assert!(parallel.validate().is_err());
}

#[test]
fn a_section_refuses_an_impossible_wall() {
    let section = Section {
        id: id("thin"),
        profile: Profile::Box {
            height_m: 0.05,
            width_m: 0.05,
            t_m: 0.03,
        },
    };
    assert!(section.properties().is_err());
    let pipe = Section {
        id: id("bore"),
        profile: Profile::Pipe {
            d_m: 0.05,
            t_m: 0.03,
        },
    };
    assert!(pipe.properties().is_err());
}

#[test]
fn unknown_fields_are_refused_at_the_edge() {
    let text = r#"{"nodes":[],"materials":[],"sections":[],"members":[],"extra":1}"#;
    assert!(serde_json::from_str::<Frame>(text).is_err());
    let text =
        r#"{"id":"LC1","loads":[{"node":"a","force_N":[1,0,0],"moment_Nm":[0,0,0],"mass_kg":1}]}"#;
    assert!(serde_json::from_str::<LoadCase>(text).is_err());
}

#[test]
fn a_support_refuses_a_prescribed_free_dof() {
    let mut frame = frame();
    frame.supports = Some(vec![Support {
        node: id("a"),
        dofs: vec![Dof::Ux],
        prescribed: Some(vec![Prescribed {
            dof: Dof::Uy,
            value: 0.001,
        }]),
    }]);
    assert!(frame.validate().is_err());
}
