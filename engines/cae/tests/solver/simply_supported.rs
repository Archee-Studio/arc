use arc_cae::solver::{DirectStiffness, Dof, ElementKind, Model, SolverBackend};

use super::fixture::{
    INERTIA_Z, YOUNG, assert_close, element, id, node, planar, point_load, restrain,
};

const SPAN: f64 = 4.0;
const LOAD: f64 = 1000.0;

fn simply_supported() -> Model {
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
    model.supports = vec![
        restrain(id(0), &[Dof::Ux, Dof::Uy]),
        restrain(id(2), &[Dof::Uy]),
    ];
    model.loads = vec![point_load(id(1), Dof::Uy, LOAD)];
    model
}

#[test]
fn midspan_deflection_matches_closed_form() {
    let model = simply_supported();
    let result = DirectStiffness
        .solve(&model)
        .expect("simply supported beam solves");
    let deflection = LOAD * SPAN.powi(3) / (48.0 * YOUNG * INERTIA_Z);
    assert_close(result.displacement(id(1), Dof::Uy), deflection);
    assert!(result.residual() < 1e-6, "residual {:e}", result.residual());
}

#[test]
fn reactions_share_the_load_and_midspan_moment_is_pl_over_4() {
    let model = simply_supported();
    let result = DirectStiffness
        .solve(&model)
        .expect("simply supported beam solves");
    assert_close(result.reaction(id(0), Dof::Uy), -LOAD / 2.0);
    assert_close(result.reaction(id(2), Dof::Uy), -LOAD / 2.0);
    let midspan_moment = result.end_force(0, 5).expect("beam has a rotational DOF");
    assert_close(midspan_moment.abs(), LOAD * SPAN / 4.0);
}
