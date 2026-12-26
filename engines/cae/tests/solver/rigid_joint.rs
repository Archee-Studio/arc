use arc_cae::solver::{DirectStiffness, Dof, ElementKind, Model, SolverBackend};

use super::fixture::{
    INERTIA_Z, YOUNG, assert_close, element, fixed, id, node, planar, point_load,
};

const SPAN: f64 = 4.0;
const LOAD: f64 = 1000.0;

fn fixed_fixed() -> Model {
    let mut model = planar();
    model.nodes = vec![
        node(0.0, 0.0, 0.0),
        node(SPAN / 2.0, 0.0, 0.0),
        node(SPAN, 0.0, 0.0),
    ];
    model.elements = vec![
        element(id(0), id(1), ElementKind::Beam),
        element(id(1), id(2), ElementKind::Beam),
    ];
    model.supports = vec![fixed(id(0)), fixed(id(2))];
    model.loads = vec![point_load(id(1), Dof::Uy, LOAD)];
    model
}

#[test]
fn fixed_fixed_beam_matches_closed_form() {
    let model = fixed_fixed();
    let result = DirectStiffness
        .solve(&model)
        .expect("fixed-fixed beam solves");
    let deflection = LOAD * SPAN.powi(3) / (192.0 * YOUNG * INERTIA_Z);
    assert_close(result.displacement(id(1), Dof::Uy), deflection);
    assert_close(result.reaction(id(0), Dof::Uy), -LOAD / 2.0);
    assert_close(result.reaction(id(2), Dof::Uy), -LOAD / 2.0);
    assert_close(result.reaction(id(0), Dof::Rz).abs(), LOAD * SPAN / 8.0);
    assert_close(result.reaction(id(2), Dof::Rz).abs(), LOAD * SPAN / 8.0);
    assert!(result.residual() < 1e-6, "residual {:e}", result.residual());
}

fn portal_frame() -> Model {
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
    model.loads = vec![point_load(id(2), Dof::Ux, LOAD)];
    model
}

#[test]
fn portal_frame_balances_forces_and_corner_moments() {
    let model = portal_frame();
    let result = DirectStiffness.solve(&model).expect("portal frame solves");
    let base_x: f64 = [id(0), id(1)]
        .iter()
        .map(|node| result.reaction(*node, Dof::Ux))
        .sum();
    let base_y: f64 = [id(0), id(1)]
        .iter()
        .map(|node| result.reaction(*node, Dof::Uy))
        .sum();
    assert_close(base_x, -LOAD);
    assert!(
        base_y.abs() < 1e-6,
        "vertical reactions do not cancel: {base_y:e}"
    );
    let column_top = result.end_force(0, 5).expect("column has a top rotation");
    let beam_start = result.end_force(1, 2).expect("beam has a start rotation");
    assert!(
        (column_top + beam_start).abs() < 1e-6,
        "corner moment does not balance: {:e}",
        column_top + beam_start
    );
    assert!(result.residual() < 1e-6, "residual {:e}", result.residual());
}
