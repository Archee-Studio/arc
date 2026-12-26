use arc_cae::solver::{DirectStiffness, Dof, ElementKind, Model, SolverBackend};

use super::fixture::{assert_close, element, fixed, id, node, planar, point_load};

const LENGTH: f64 = 2.0;
const LOAD: f64 = 1000.0;

fn cantilever() -> Model {
    let mut model = planar();
    model.nodes = vec![node(0.0, 0.0, 0.0), node(LENGTH, 0.0, 0.0)];
    model.elements = vec![element(id(0), id(1), ElementKind::Beam)];
    model.supports = vec![fixed(id(0))];
    model.loads = vec![point_load(id(1), Dof::Uy, LOAD)];
    model
}

#[test]
fn tip_deflection_and_rotation_match_closed_form() {
    let model = cantilever();
    let result = DirectStiffness.solve(&model).expect("cantilever solves");
    let young = super::fixture::YOUNG;
    let inertia = super::fixture::INERTIA_Z;
    let tip_deflection = LOAD * LENGTH.powi(3) / (3.0 * young * inertia);
    let tip_rotation = LOAD * LENGTH.powi(2) / (2.0 * young * inertia);
    assert_close(result.displacement(id(1), Dof::Uy), tip_deflection);
    assert_close(result.displacement(id(1), Dof::Rz), tip_rotation);
    assert!(result.residual() < 1e-6, "residual {:e}", result.residual());
}

#[test]
fn support_moment_and_shear_balance_the_tip_load() {
    let model = cantilever();
    let result = DirectStiffness.solve(&model).expect("cantilever solves");
    assert_close(result.reaction(id(0), Dof::Uy), -LOAD);
    assert_close(result.reaction(id(0), Dof::Rz), -LOAD * LENGTH);
    let end_moment = result.end_force(0, 2).expect("beam has a rotational DOF");
    assert_close(end_moment, -LOAD * LENGTH);
}

#[test]
fn restrained_displacement_and_equilibrium_hold_across_loads_and_lengths() {
    let mut checked = 0;
    for length in [0.25, 0.5, 1.0, 2.0, 4.0, 8.0] {
        for load in [-10000.0, -1000.0, -1.0, 0.0, 1.0, 1000.0, 10000.0] {
            let mut model = cantilever();
            model.nodes[1] = node(length, 0.0, 0.0);
            model.loads[0] = point_load(id(1), Dof::Uy, load);
            let result = DirectStiffness.solve(&model).expect("beam solves");
            for dof in [Dof::Ux, Dof::Uy, Dof::Rz] {
                assert_close(result.displacement(id(0), dof), 0.0);
            }
            assert_close(result.reaction(id(0), Dof::Uy), -load);
            assert_close(result.reaction(id(0), Dof::Rz), -load * length);
            assert!(result.residual().is_finite() && result.residual() < 1e-6);
            checked += 1;
        }
    }
    assert_eq!(checked, 42);
}
