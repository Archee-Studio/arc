use arc_cae::solver::{DirectStiffness, Dof, ElementKind, Model, SolverBackend};

use super::fixture::{
    AREA, INERTIA_Y, INERTIA_Z, SHEAR, TORSION, YOUNG, assert_close, element, fixed, id, node,
    point_load, spatial,
};

const LENGTH: f64 = 2.0;

fn truss_bar() -> Model {
    let mut model = spatial();
    model.nodes = vec![node(0.0, 0.0, 0.0), node(LENGTH, 0.0, 0.0)];
    model.elements = vec![element(id(0), id(1), ElementKind::Truss)];
    model.supports = vec![
        fixed(id(0)),
        arc_cae::solver::Support::restrain(id(1), &[Dof::Uy, Dof::Uz, Dof::Rx, Dof::Ry, Dof::Rz]),
    ];
    model.loads = vec![point_load(id(1), Dof::Ux, 1000.0)];
    model
}

#[test]
fn space_truss_bar_extends_by_pl_over_ea() {
    let model = truss_bar();
    let result = DirectStiffness.solve(&model).expect("space truss solves");
    assert_close(
        result.displacement(id(1), Dof::Ux),
        1000.0 * LENGTH / (YOUNG * AREA),
    );
    assert_close(result.reaction(id(0), Dof::Ux), -1000.0);
    assert!(result.residual() < 1e-6, "residual {:e}", result.residual());
}

fn cantilever() -> Model {
    let mut model = spatial();
    model.nodes = vec![node(0.0, 0.0, 0.0), node(LENGTH, 0.0, 0.0)];
    model.elements = vec![element(id(0), id(1), ElementKind::Frame)];
    model.supports = vec![fixed(id(0))];
    model
}

#[test]
fn space_frame_bends_about_each_local_axis() {
    let load = 1000.0;
    let mut along_y = cantilever();
    along_y.loads = vec![point_load(id(1), Dof::Uy, load)];
    let result = DirectStiffness.solve(&along_y).expect("space frame solves");
    assert_close(
        result.displacement(id(1), Dof::Uy),
        load * LENGTH.powi(3) / (3.0 * YOUNG * INERTIA_Z),
    );
    assert_close(
        result.displacement(id(1), Dof::Rz),
        load * LENGTH.powi(2) / (2.0 * YOUNG * INERTIA_Z),
    );

    let mut along_z = cantilever();
    along_z.loads = vec![point_load(id(1), Dof::Uz, load)];
    let result = DirectStiffness.solve(&along_z).expect("space frame solves");
    assert_close(
        result.displacement(id(1), Dof::Uz),
        load * LENGTH.powi(3) / (3.0 * YOUNG * INERTIA_Y),
    );
    assert_close(
        result.displacement(id(1), Dof::Ry),
        -load * LENGTH.powi(2) / (2.0 * YOUNG * INERTIA_Y),
    );
}

#[test]
fn space_frame_twists_by_tl_over_gj() {
    let torque = 500.0;
    let mut model = cantilever();
    model.loads = vec![point_load(id(1), Dof::Rx, torque)];
    let result = DirectStiffness.solve(&model).expect("space frame solves");
    assert_close(
        result.displacement(id(1), Dof::Rx),
        torque * LENGTH / (SHEAR * TORSION),
    );
    assert_close(result.reaction(id(0), Dof::Rx), -torque);
    assert!(result.residual() < 1e-6, "residual {:e}", result.residual());
}

#[test]
fn validate_rejects_nonfinite_coords_section_material_and_load() {
    let mut bad_coord = truss_bar();
    bad_coord.nodes[1].position[0] = f64::NAN;
    assert_eq!(
        bad_coord.validate(),
        Err(arc_cae::solver::SolverError::DegenerateElement { element: 0 })
    );

    let mut bad_section = truss_bar();
    bad_section.elements[0].section.area = f64::INFINITY;
    assert_eq!(
        bad_section.validate(),
        Err(arc_cae::solver::SolverError::InvalidSection { element: 0 })
    );

    let mut bad_material = truss_bar();
    bad_material.elements[0].material.young = f64::INFINITY;
    assert_eq!(
        bad_material.validate(),
        Err(arc_cae::solver::SolverError::InvalidMaterial { element: 0 })
    );

    let mut bad_load = truss_bar();
    bad_load.loads[0].force[0] = f64::NAN;
    assert_eq!(
        bad_load.validate(),
        Err(arc_cae::solver::SolverError::NonFiniteLoad { node: 1 })
    );
}
