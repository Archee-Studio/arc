use arc_cae::solver::{
    Dof, Element, ElementKind, Material, Model, NodalLoad, Node, NodeId, Section, Space, Support,
};

pub(crate) const YOUNG: f64 = 210.0e9;
pub(crate) const SHEAR: f64 = YOUNG / 2.6;
pub(crate) const AREA: f64 = 1.0e-2;
pub(crate) const INERTIA_Z: f64 = 8.0e-6;
pub(crate) const INERTIA_Y: f64 = 4.0e-6;
pub(crate) const TORSION: f64 = 1.0e-5;

pub(crate) fn section() -> Section {
    Section {
        area: AREA,
        iy: INERTIA_Y,
        iz: INERTIA_Z,
        torsion: TORSION,
    }
}

pub(crate) fn material() -> Material {
    Material {
        young: YOUNG,
        shear: SHEAR,
    }
}

pub(crate) fn node(x: f64, y: f64, z: f64) -> Node {
    Node::new([x, y, z])
}

pub(crate) fn element(start: NodeId, end: NodeId, kind: ElementKind) -> Element {
    Element {
        nodes: (start, end),
        kind,
        material: material(),
        section: section(),
    }
}

pub(crate) fn id(index: usize) -> NodeId {
    NodeId::new(index)
}

pub(crate) fn point_load(node: NodeId, dof: Dof, value: f64) -> NodalLoad {
    NodalLoad::component(node, dof, value)
}

pub(crate) fn planar() -> Model {
    Model::new(Space::Planar)
}

pub(crate) fn spatial() -> Model {
    Model::new(Space::Spatial)
}

pub(crate) fn fixed(node: NodeId) -> Support {
    Support::fixed(node)
}

pub(crate) fn restrain(node: NodeId, dofs: &[Dof]) -> Support {
    Support::restrain(node, dofs)
}

pub(crate) fn assert_close(actual: f64, expected: f64) {
    let tolerance = expected.abs() * 1e-9 + 1e-12;
    assert!(
        (actual - expected).abs() <= tolerance,
        "actual {actual:e}, expected {expected:e}, tolerance {tolerance:e}"
    );
}
