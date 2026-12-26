use arc_cae::solver::{DirectStiffness, Dof, ElementKind, SolverBackend};

use super::fixture::{element, fixed, id, node, planar, point_load};

fn portal() -> arc_cae::solver::Model {
    let mut model = planar();
    model.nodes = vec![
        node(0.0, 0.0, 0.0),
        node(4.0, 0.0, 0.0),
        node(0.0, 3.0, 0.0),
        node(4.0, 3.0, 0.0),
    ];
    model.elements = vec![
        element(id(0), id(2), ElementKind::Beam),
        element(id(2), id(3), ElementKind::Beam),
        element(id(1), id(3), ElementKind::Beam),
    ];
    model.supports = vec![fixed(id(0)), fixed(id(1))];
    model.loads = vec![point_load(id(2), Dof::Ux, 1000.0)];
    model
}

#[test]
fn repeated_solves_report_identical_bytes() {
    let first = DirectStiffness.solve(&portal()).expect("portal solves");
    let second = DirectStiffness.solve(&portal()).expect("portal solves");
    assert_eq!(first, second);
    assert_eq!(first.report(), second.report());
    assert!(!first.report().is_empty());
}

#[test]
fn a_fresh_backend_instance_gives_the_same_answer() {
    let model = portal();
    let one = DirectStiffness.solve(&model).expect("portal solves");
    let other = DirectStiffness;
    let two = other.solve(&model).expect("portal solves");
    assert_eq!(one.report(), two.report());
}
