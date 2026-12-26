use std::collections::BTreeMap;
use std::f64::consts::PI;

use arc_cfd::{
    Branch, CfdError, FlowCase, Network, Node, NodePressure, Regime, SolveOptions, fittings,
    friction, solve, solve_with_options,
};

use crate::support::{STEEL, assert_rel, default_one_pipe, oil, one_pipe, parallel, water};

fn hand_drop(
    density: f64,
    viscosity: f64,
    mass_flow: f64,
    length: f64,
    diameter: f64,
    roughness: f64,
    k: f64,
) -> f64 {
    let area = PI * diameter * diameter / 4.0;
    let velocity = mass_flow / (density * area);
    let reynolds = density * velocity * diameter / viscosity;
    let factor = if reynolds < 2300.0 {
        64.0 / reynolds
    } else {
        let denom = (roughness / diameter / 3.7 + 5.74 / reynolds.powf(0.9)).log10();
        0.25 / (denom * denom)
    };
    (factor * length / diameter + k) * density * velocity * velocity / 2.0
}

#[test]
fn one_turbulent_pipe_matches_hand_darcy_calc() {
    let w = water();
    let sol = solve(&default_one_pipe(), "FC1").unwrap_or_else(|e| panic!("{e}"));
    let branch = sol.branches.first().unwrap_or_else(|| panic!("no branch"));
    let expected = hand_drop(
        w.density_kg_m3,
        w.viscosity_pa_s,
        3.0,
        10.0,
        0.05,
        STEEL,
        0.0,
    );
    assert_eq!(branch.regime, Regime::Turbulent);
    assert_rel(branch.mass_flow_kg_s, 3.0, 1e-9, "mass_flow");
    assert_rel(branch.pressure_drop_pa, expected, 0.005, "pressure_drop");
    assert_rel(sol.pressure_spread_pa(), expected, 0.005, "pressure_spread");
}

#[test]
fn minor_losses_add_k_times_dynamic_pressure() {
    let w = water();
    let fitted = vec!["elbow_90_standard".to_owned(), "gate_valve_open".to_owned()];
    let table = fittings().unwrap_or_else(|e| panic!("{e}"));
    let k: f64 = fitted
        .iter()
        .filter_map(|name| table.get(name))
        .map(|f| f.k)
        .sum();
    let net = one_pipe(w.clone(), 3.0, fitted, Some(50_000.0), Some(3.0));
    let sol = solve(&net, "FC1").unwrap_or_else(|e| panic!("{e}"));
    let branch = sol.branches.first().unwrap_or_else(|| panic!("no branch"));
    let expected = hand_drop(w.density_kg_m3, w.viscosity_pa_s, 3.0, 10.0, 0.05, STEEL, k);
    assert_rel(branch.minor_k, k, 1e-12, "minor_k");
    assert_rel(branch.pressure_drop_pa, expected, 0.005, "pressure_drop");
}

#[test]
fn laminar_pipe_follows_hagen_poiseuille() {
    let fluid = oil();
    let area = PI * 0.05_f64 * 0.05_f64 / 4.0;
    let mass_flow = fluid.density_kg_m3 * area * 1.0;
    let net = one_pipe(fluid.clone(), mass_flow, Vec::new(), None, None);
    let sol = solve(&net, "FC1").unwrap_or_else(|e| panic!("{e}"));
    let branch = sol.branches.first().unwrap_or_else(|| panic!("no branch"));
    let vol_flow = mass_flow / fluid.density_kg_m3;
    let expected = 128.0 * fluid.viscosity_pa_s * 10.0 * vol_flow / (PI * 0.05_f64.powi(4));
    assert_eq!(branch.regime, Regime::Laminar);
    assert_rel(branch.reynolds, 440.0, 1e-6, "reynolds");
    assert_rel(branch.pressure_drop_pa, expected, 1e-6, "pressure_drop");
}

#[test]
fn friction_factor_blends_without_a_jump() {
    assert_rel(friction(2300.0, 0.001), 64.0 / 2300.0, 1e-12, "re=2300");
    assert_rel(
        friction(2299.999, 0.001),
        friction(2300.001, 0.001),
        1e-5,
        "2300 blend",
    );
    assert_rel(
        friction(3999.999, 0.001),
        friction(4000.001, 0.001),
        1e-5,
        "4000 blend",
    );
}

#[test]
fn two_parallel_branches_share_one_drop_and_balance_feed() {
    let w = water();
    let sol = solve(&parallel(), "FC1").unwrap_or_else(|e| panic!("{e}"));
    let flows: BTreeMap<&str, _> = sol.branches.iter().map(|b| (b.id.as_str(), b)).collect();
    let pressures: BTreeMap<&str, f64> = sol
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.pressure_pa))
        .collect();
    let wide = flows.get("WIDE").copied().unwrap_or_else(|| panic!("WIDE"));
    let thin = flows.get("THIN").copied().unwrap_or_else(|| panic!("THIN"));
    let feed = flows.get("FEED").copied().unwrap_or_else(|| panic!("FEED"));
    let pb = pressures.get("B").copied().unwrap_or(0.0);
    let pc = pressures.get("C").copied().unwrap_or(0.0);
    assert_rel(
        wide.pressure_drop_pa,
        thin.pressure_drop_pa,
        1e-9,
        "equal dp",
    );
    assert_rel(wide.pressure_drop_pa, pb - pc, 1e-9, "node diff");
    assert_rel(
        feed.mass_flow_kg_s,
        wide.mass_flow_kg_s + thin.mass_flow_kg_s,
        1e-9,
        "feed balance",
    );
    assert!(wide.mass_flow_kg_s > thin.mass_flow_kg_s && thin.mass_flow_kg_s > 0.0);
    for (b, d) in [(wide, 0.05), (thin, 0.03)] {
        let expected = hand_drop(
            w.density_kg_m3,
            w.viscosity_pa_s,
            b.mass_flow_kg_s,
            20.0,
            d,
            0.0,
            0.0,
        );
        assert_rel(b.pressure_drop_pa, expected, 0.005, &b.id);
    }
    assert!(sol.mass_balance <= 1e-9);
}

#[test]
fn iteration_cap_is_unconverged() {
    let err = solve_with_options(
        &parallel(),
        "FC1",
        SolveOptions {
            max_iterations: 1,
            ..SolveOptions::default()
        },
    )
    .err()
    .unwrap_or_else(|| panic!("expected Unconverged"));
    match err {
        CfdError::Unconverged { iterations, .. } => assert_eq!(iterations, 1),
        other => panic!("expected Unconverged, got {other:?}"),
    }
}

#[test]
fn disconnected_node_is_invalid() {
    let net = Network {
        fluid: water(),
        nodes: vec![
            Node { id: "A".to_owned() },
            Node { id: "B".to_owned() },
            Node { id: "C".to_owned() },
            Node { id: "D".to_owned() },
        ],
        branches: vec![
            Branch {
                id: "P1".to_owned(),
                from_node: "A".to_owned(),
                to_node: "B".to_owned(),
                length_m: 1.0,
                diameter_m: 0.05,
                roughness_m: 0.0,
                fittings: Vec::new(),
                heat: None,
            },
            Branch {
                id: "P2".to_owned(),
                from_node: "C".to_owned(),
                to_node: "D".to_owned(),
                length_m: 1.0,
                diameter_m: 0.05,
                roughness_m: 0.0,
                fittings: Vec::new(),
                heat: None,
            },
        ],
        flow_cases: vec![FlowCase {
            id: "FC1".to_owned(),
            pressures: vec![NodePressure {
                node: "A".to_owned(),
                pressure_pa: 0.0,
            }],
            flows: Vec::new(),
            available_head_pa: None,
            velocity_limit_m_s: None,
            inlet_temperature_c: None,
            ambient_temperature_c: None,
            temperature_limit_c: None,
        }],
        heat_sinks: Vec::new(),
    };
    assert!(matches!(
        solve(&net, "FC1"),
        Err(CfdError::UnreachableNodes { .. })
    ));
}

#[test]
fn unknown_nodes_fittings_and_cases_are_rejected() {
    let bad_node = Network {
        fluid: water(),
        nodes: vec![Node { id: "A".to_owned() }, Node { id: "B".to_owned() }],
        branches: vec![Branch {
            id: "P1".to_owned(),
            from_node: "A".to_owned(),
            to_node: "Z".to_owned(),
            length_m: 1.0,
            diameter_m: 0.05,
            roughness_m: 0.0,
            fittings: Vec::new(),
            heat: None,
        }],
        flow_cases: Vec::new(),
        heat_sinks: Vec::new(),
    };
    assert!(bad_node.validate().is_err());
    let bad_fitting = one_pipe(water(), 3.0, vec!["no_such_fitting".to_owned()], None, None);
    assert!(bad_fitting.validate().is_err());
    assert!(matches!(
        solve(&default_one_pipe(), "NOPE"),
        Err(CfdError::UnknownCase(_))
    ));
}

#[test]
fn every_fitting_carries_a_citation() {
    let table = fittings().unwrap_or_else(|e| panic!("{e}"));
    assert!(!table.is_empty());
    assert!(table.values().all(|f| !f.citation.trim().is_empty()));
}
