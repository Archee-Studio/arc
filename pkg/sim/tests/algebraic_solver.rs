use std::f64::consts::PI;

use arc_sim::{Constraint, LmOptions, SimError, SolveReport, Variable, solve_lm};

fn run_ok(vars: &[Variable], cs: &[Constraint]) -> Option<SolveReport> {
    let res = solve_lm(vars, cs, &LmOptions::default());
    assert!(res.is_ok(), "unexpected solver error: {res:?}");
    res.ok()
}

#[test]
fn sketch_2d_right_triangle_and_tangent_incircle() {
    let vars = vec![
        Variable::new("x1", 2.6, 0.1, 20.0),
        Variable::new("y2", 4.5, 0.1, 20.0),
        Variable::new("cx", 0.8, 0.01, 10.0),
        Variable::new("cy", 1.2, 0.01, 10.0),
        Variable::new("r", 0.7, 0.01, 10.0),
    ];
    let constraints = vec![
        Constraint::new("leg_x1_eq_3", |v| v.first().copied().unwrap_or(0.0) - 3.0)
            .with_gradient(|_| vec![1.0, 0.0, 0.0, 0.0, 0.0]),
        Constraint::new("hypotenuse_eq_5", |v| {
            let x1 = v.first().copied().unwrap_or(0.0);
            let y2 = v.get(1).copied().unwrap_or(0.0);
            x1.hypot(y2) - 5.0
        }),
        Constraint::new("tangent_x_axis", |v| {
            v.get(3).copied().unwrap_or(0.0) - v.get(4).copied().unwrap_or(0.0)
        }),
        Constraint::new("tangent_y_axis", |v| {
            v.get(2).copied().unwrap_or(0.0) - v.get(4).copied().unwrap_or(0.0)
        }),
        Constraint::new("tangent_hypotenuse", |v| {
            let x1 = v.first().copied().unwrap_or(0.0);
            let y2 = v.get(1).copied().unwrap_or(0.0);
            let cx = v.get(2).copied().unwrap_or(0.0);
            let cy = v.get(3).copied().unwrap_or(0.0);
            let r = v.get(4).copied().unwrap_or(0.0);
            (x1 * y2 - y2 * cx - x1 * cy) / x1.hypot(y2) - r
        }),
    ];
    let Some(report) = run_ok(&vars, &constraints) else { return };
    assert!(report.converged);
    assert!(report.sealed_ok);
    assert!(report.residual_inf < 1e-10);
    assert_eq!(report.rank, 5);
    assert_eq!(report.dof, 0);
    assert!(report.conflicting_constraints.is_empty());
    let expected = [3.0, 4.0, 1.0, 1.0, 1.0];
    for (got, want) in report.values.iter().zip(expected) {
        assert!((got - want).abs() < 1e-10, "got {got}, want {want}");
    }
}

#[test]
fn helical_gear_center_distance_and_ratio_loop() {
    let m_n = 4.0_f64;
    let z1 = 20.0_f64;
    let target_aw = 125.0_f64;
    let vars = vec![
        Variable::new("z2", 38.0, 10.0, 120.0),
        Variable::new("beta_rad", 0.2, 0.01, 0.8),
        Variable::new("a_w", 120.0, 50.0, 300.0),
    ];
    let constraints = vec![
        Constraint::new("gear_ratio_2", move |v| {
            v.first().copied().unwrap_or(0.0) / z1 - 2.0
        }),
        Constraint::new("helical_center_distance", move |v| {
            let z2 = v.first().copied().unwrap_or(0.0);
            let beta = v.get(1).copied().unwrap_or(0.0);
            let aw = v.get(2).copied().unwrap_or(0.0);
            m_n * (z1 + z2) / (2.0 * beta.cos()) - aw
        }),
        Constraint::new("housing_center_span", move |v| {
            v.get(2).copied().unwrap_or(0.0) - target_aw
        }),
    ];
    let Some(report) = run_ok(&vars, &constraints) else { return };
    assert!(report.converged);
    assert!(report.residual_inf < 1e-10);
    assert_eq!(report.rank, 3);
    assert_eq!(report.dof, 0);
    let beta_exact = 0.96_f64.acos();
    let expected = [40.0, beta_exact, 125.0];
    for (got, want) in report.values.iter().zip(expected) {
        assert!((got - want).abs() < 1e-8, "got {got}, want {want}");
    }
}

#[test]
fn four_bar_linkage_loop_closure() {
    let ground = 100.0_f64;
    let crank = 30.0_f64;
    let coupler = 90.0_f64;
    let rocker = 70.0_f64;
    let theta2 = PI / 3.0;
    let vars = vec![
        Variable::new("theta3", 0.3, -PI, PI),
        Variable::new("theta4", 1.2, -PI, PI),
    ];
    let constraints = vec![
        Constraint::new("loop_x", move |v| {
            let t3 = v.first().copied().unwrap_or(0.0);
            let t4 = v.get(1).copied().unwrap_or(0.0);
            crank * theta2.cos() + coupler * t3.cos() - rocker * t4.cos() - ground
        }),
        Constraint::new("loop_y", move |v| {
            let t3 = v.first().copied().unwrap_or(0.0);
            let t4 = v.get(1).copied().unwrap_or(0.0);
            crank * theta2.sin() + coupler * t3.sin() - rocker * t4.sin()
        }),
    ];
    let Some(report) = run_ok(&vars, &constraints) else { return };
    assert!(report.converged);
    assert!(report.residual_inf < 1e-10);
    assert_eq!(report.rank, 2);
    assert_eq!(report.dof, 0);
    let t3 = report.values.first().copied().unwrap_or(0.0);
    let t4 = report.values.get(1).copied().unwrap_or(0.0);
    let bx = crank * theta2.cos() + coupler * t3.cos();
    let by = crank * theta2.sin() + coupler * t3.sin();
    let rx = ground + rocker * t4.cos();
    let ry = rocker * t4.sin();
    assert!((bx - rx).hypot(by - ry) < 1e-10);
}

#[test]
fn under_constrained_reports_exact_dof_and_free_variables() {
    let vars = vec![
        Variable::unbounded("x", 1.0),
        Variable::unbounded("y", 2.0),
        Variable::unbounded("z", 7.0),
    ];
    let constraints = vec![Constraint::new("x_plus_y_eq_10", |v| {
        v.first().copied().unwrap_or(0.0) + v.get(1).copied().unwrap_or(0.0) - 10.0
    })];
    let Some(report) = run_ok(&vars, &constraints) else { return };
    assert!(report.converged);
    assert!(report.residual_inf < 1e-10);
    assert_eq!(report.rank, 1);
    assert_eq!(report.dof, 2);
    assert_eq!(report.free_variables.len(), 2);
    assert!(report.free_variables.contains(&2));
    assert!(report.free_variable_names().contains(&"z"));
}

#[test]
fn contradictory_constraints_isolate_exact_conflict_subset() {
    let vars = vec![
        Variable::unbounded("x", 0.0),
        Variable::unbounded("y", 0.0),
    ];
    let constraints = vec![
        Constraint::new("x_eq_10", |v| v.first().copied().unwrap_or(0.0) - 10.0),
        Constraint::new("x_eq_12", |v| v.first().copied().unwrap_or(0.0) - 12.0),
        Constraint::new("y_eq_5", |v| v.get(1).copied().unwrap_or(0.0) - 5.0),
    ];
    let Some(report) = run_ok(&vars, &constraints) else { return };
    assert!(!report.converged);
    assert!(!report.sealed_ok);
    assert_eq!(report.conflicting_constraints, vec![0, 1]);
    assert_eq!(report.conflicting_constraint_names(), vec!["x_eq_10", "x_eq_12"]);
    let y = report.values.get(1).copied().unwrap_or(0.0);
    assert!((y - 5.0).abs() < 1e-10);
    let r2 = report.residuals.get(2).copied().unwrap_or(1.0);
    assert!(r2.abs() < 1e-10);

    let json = report.to_json();
    assert!(json.contains("\"converged\":false"));
    assert!(json.contains("\"conflicting_constraints\":[0,1]"));
    assert!(json.contains("\"sensitivity\""));
}

#[test]
fn coupled_three_way_conflict_excludes_clean_constraint() {
    let vars = vec![
        Variable::unbounded("x", 1.0),
        Variable::unbounded("y", 1.0),
        Variable::unbounded("z", 1.0),
    ];
    let constraints = vec![
        Constraint::new("x_eq_10", |v| v.first().copied().unwrap_or(0.0) - 10.0),
        Constraint::new("y_eq_20", |v| v.get(1).copied().unwrap_or(0.0) - 20.0),
        Constraint::new("sum_eq_35", |v| {
            v.first().copied().unwrap_or(0.0) + v.get(1).copied().unwrap_or(0.0) - 35.0
        }),
        Constraint::new("z_eq_5", |v| v.get(2).copied().unwrap_or(0.0) - 5.0),
    ];
    let Some(report) = run_ok(&vars, &constraints) else { return };
    assert!(!report.converged);
    assert_eq!(report.conflicting_constraints, vec![0, 1, 2]);
    assert!(!report.conflicting_constraints.contains(&3));
    let r3 = report.residuals.get(3).copied().unwrap_or(1.0);
    assert!(r3.abs() < 1e-10);
}

#[test]
fn redundant_consistent_constraints_converge_and_report_redundancy() {
    let vars = vec![
        Variable::unbounded("x", 0.0),
        Variable::unbounded("y", 0.0),
    ];
    let constraints = vec![
        Constraint::new("x_eq_10", |v| v.first().copied().unwrap_or(0.0) - 10.0),
        Constraint::new("two_x_eq_20", |v| {
            2.0 * v.first().copied().unwrap_or(0.0) - 20.0
        }),
        Constraint::new("y_eq_5", |v| v.get(1).copied().unwrap_or(0.0) - 5.0),
    ];
    let Some(report) = run_ok(&vars, &constraints) else { return };
    assert!(report.converged);
    assert!(report.sealed_ok);
    assert_eq!(report.rank, 2);
    assert_eq!(report.dof, 0);
    assert_eq!(report.redundant_constraints.len(), 1);
    assert!(report.conflicting_constraints.is_empty());
}

#[test]
fn box_bound_conflict_isolates_clamped_constraint() {
    let vars = vec![
        Variable::new("x", 2.0, 0.0, 5.0),
        Variable::new("y", 1.0, 0.0, 10.0),
    ];
    let constraints = vec![
        Constraint::new("x_eq_10", |v| v.first().copied().unwrap_or(0.0) - 10.0),
        Constraint::new("y_eq_3", |v| v.get(1).copied().unwrap_or(0.0) - 3.0),
    ];
    let Some(report) = run_ok(&vars, &constraints) else { return };
    assert!(!report.converged);
    assert!(report.active_bounds.contains(&0));
    assert_eq!(report.conflicting_constraints, vec![0]);
    let x = report.values.first().copied().unwrap_or(0.0);
    let y = report.values.get(1).copied().unwrap_or(0.0);
    assert!((x - 5.0).abs() < 1e-12);
    assert!((y - 3.0).abs() < 1e-10);
}

#[test]
fn sensitivity_matrix_matches_exact_derivatives() {
    let vars = vec![
        Variable::unbounded("x", 2.0),
        Variable::unbounded("y", 3.0),
    ];
    let constraints = vec![
        Constraint::new("quad_x", |v| {
            let x = v.first().copied().unwrap_or(0.0);
            x * x - 4.0
        }),
        Constraint::new("prod_xy", |v| {
            let x = v.first().copied().unwrap_or(0.0);
            let y = v.get(1).copied().unwrap_or(0.0);
            x * y - 6.0
        }),
    ];
    let Some(report) = run_ok(&vars, &constraints) else { return };
    assert!(report.converged);
    let row0 = report.jacobian.first().map(Vec::as_slice).unwrap_or(&[]);
    let row1 = report.jacobian.get(1).map(Vec::as_slice).unwrap_or(&[]);
    assert!((row0.first().copied().unwrap_or(0.0) - 4.0).abs() < 1e-7);
    assert!(row0.get(1).copied().unwrap_or(1.0).abs() < 1e-7);
    assert!((row1.first().copied().unwrap_or(0.0) - 3.0).abs() < 1e-7);
    assert!((row1.get(1).copied().unwrap_or(0.0) - 2.0).abs() < 1e-7);
}

#[test]
fn validation_rejects_invalid_inputs() {
    let opts = LmOptions::default();
    let v_ok = vec![Variable::unbounded("x", 0.0)];
    let c_ok = vec![Constraint::new("x", |v| v.first().copied().unwrap_or(0.0))];
    assert!(matches!(
        solve_lm(&[], &c_ok, &opts),
        Err(SimError::InvalidSpec { field: "variables", .. })
    ));
    assert!(matches!(
        solve_lm(&v_ok, &[], &opts),
        Err(SimError::InvalidSpec { field: "constraints", .. })
    ));
    let v_bad_bounds = vec![Variable::new("x", 1.0, 5.0, 2.0)];
    assert!(matches!(
        solve_lm(&v_bad_bounds, &c_ok, &opts),
        Err(SimError::InvalidSpec { field: "variable.bounds", .. })
    ));
    let c_bad_grad = vec![
        Constraint::new("bad_g", |v| v.first().copied().unwrap_or(0.0))
            .with_gradient(|_| vec![1.0, 2.0]),
    ];
    assert!(matches!(
        solve_lm(&v_ok, &c_bad_grad, &opts),
        Err(SimError::InvalidSpec { field: "constraint.gradient", .. })
    ));
}
