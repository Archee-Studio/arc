use std::collections::BTreeMap;
use std::f64::consts::PI;

use arc_cfd::{
    AirSource, Boundary, Branch, CfdError, Correlation, FlowCase, Fluid, HeatDirection, HeatSink,
    Medium, Network, Node, NodeFlow, NodePressure, WallHeat, convection, fluid, heat, heat_data,
    judge, plate_fin_nusselt, properties, solve, swamee_jain,
};

use crate::support::{assert_rel, parallel, water};

fn heated_pipe(
    medium: Fluid,
    mass_flow: f64,
    wall: WallHeat,
    length: f64,
    diameter: f64,
    limit: Option<f64>,
) -> Network {
    Network {
        fluid: medium,
        nodes: vec![Node { id: "A".to_owned() }, Node { id: "B".to_owned() }],
        branches: vec![Branch {
            id: "P1".to_owned(),
            from_node: "A".to_owned(),
            to_node: "B".to_owned(),
            length_m: length,
            diameter_m: diameter,
            roughness_m: 0.0,
            fittings: Vec::new(),
            heat: Some(wall),
        }],
        flow_cases: vec![FlowCase {
            id: "FC1".to_owned(),
            pressures: vec![NodePressure {
                node: "B".to_owned(),
                pressure_pa: 0.0,
            }],
            flows: vec![NodeFlow {
                node: "A".to_owned(),
                flow_kg_s: mass_flow,
            }],
            available_head_pa: None,
            velocity_limit_m_s: None,
            inlet_temperature_c: Some(20.0),
            ambient_temperature_c: None,
            temperature_limit_c: limit,
        }],
        heat_sinks: Vec::new(),
    }
}

fn default_sink() -> HeatSink {
    HeatSink {
        id: "HS1".to_owned(),
        base_width_m: 0.1,
        base_length_m: 0.1,
        fin_height_m: 0.03,
        fin_thickness_m: 0.001,
        fin_count: 21,
        conductivity_w_mk: 200.0,
        heat_load_w: 50.0,
        approach_velocity_m_s: Some(2.0),
        branch: None,
    }
}

fn free_air(sink: HeatSink, limit: Option<f64>) -> Network {
    Network {
        fluid: water(),
        nodes: vec![Node { id: "A".to_owned() }, Node { id: "B".to_owned() }],
        branches: vec![Branch {
            id: "P1".to_owned(),
            from_node: "A".to_owned(),
            to_node: "B".to_owned(),
            length_m: 1.0,
            diameter_m: 0.05,
            roughness_m: 0.0,
            fittings: Vec::new(),
            heat: None,
        }],
        flow_cases: vec![FlowCase {
            id: "FC1".to_owned(),
            pressures: vec![NodePressure {
                node: "B".to_owned(),
                pressure_pa: 0.0,
            }],
            flows: vec![NodeFlow {
                node: "A".to_owned(),
                flow_kg_s: 1.0,
            }],
            available_head_pa: None,
            velocity_limit_m_s: None,
            inlet_temperature_c: None,
            ambient_temperature_c: Some(25.0),
            temperature_limit_c: limit,
        }],
        heat_sinks: vec![sink],
    }
}

#[test]
fn pipe_heating_outlet_and_wall_temperature() {
    let water40 = fluid(Medium::Water, 40.0).unwrap_or_else(|e| panic!("{e}"));
    let q_per_m = 1e6 * PI * (0.04_f64 * 0.04_f64 - 0.02_f64 * 0.02_f64) / 4.0;
    let q_total = q_per_m * 17.7;
    let net = heated_pipe(
        water40,
        0.1,
        WallHeat {
            heat_w: Some(q_total),
            wall_temperature_c: None,
        },
        17.7,
        0.02,
        None,
    );
    let sol = solve(&net, "FC1").unwrap_or_else(|e| panic!("{e}"));
    let found = heat(&net, &sol)
        .unwrap_or_else(|e| panic!("{e}"))
        .unwrap_or_else(|| panic!("expected heat"));
    let branch = found
        .branches
        .first()
        .unwrap_or_else(|| panic!("no branch"));
    assert!((branch.outlet_temperature_c - 60.0).abs() <= 0.2);
    let flux = q_total / (PI * 0.02 * 17.7);
    assert_rel(flux, 15_000.0, 1e-3, "flux");
    assert_eq!(branch.correlation, Correlation::Gnielinski);
    assert_rel(
        branch.wall_temperature_c,
        branch.outlet_temperature_c + flux / branch.h_w_m2k,
        1e-12,
        "wall",
    );
    assert_rel(branch.h_w_m2k, 2000.0, 0.02, "h");
    assert!((branch.wall_temperature_c - 67.5).abs() <= 0.3);
    assert!(found.energy_balance <= 1e-9);
}

#[test]
fn turbulent_branch_uses_gnielinski_by_hand() {
    let water40 = fluid(Medium::Water, 40.0).unwrap_or_else(|e| panic!("{e}"));
    let k = water40.conductivity_w_mk.unwrap_or(0.0);
    let cp = water40.specific_heat_j_kgk.unwrap_or(0.0);
    let net = heated_pipe(
        water40.clone(),
        0.1,
        WallHeat {
            heat_w: None,
            wall_temperature_c: Some(80.0),
        },
        5.0,
        0.02,
        None,
    );
    let sol = solve(&net, "FC1").unwrap_or_else(|e| panic!("{e}"));
    let got = heat(&net, &sol)
        .unwrap_or_else(|e| panic!("{e}"))
        .unwrap_or_else(|| panic!("expected heat"));
    let branch = got.branches.first().unwrap_or_else(|| panic!("no branch"));
    let prandtl = water40.viscosity_pa_s * cp / k;
    let reynolds = 4.0 * 0.1 / (PI * 0.02 * water40.viscosity_pa_s);
    let f = swamee_jain(reynolds, 0.0);
    let nu = (f / 8.0) * (reynolds - 1000.0) * prandtl
        / (1.0 + 12.7 * (f / 8.0).sqrt() * (prandtl.powf(2.0 / 3.0) - 1.0));
    let h = nu * k / 0.02;
    let outlet = 80.0 - 60.0 * (-h * PI * 0.02 * 5.0 / (0.1 * cp)).exp();
    assert_eq!(branch.correlation, Correlation::Gnielinski);
    assert_rel(branch.nusselt, nu, 1e-9, "nu");
    assert_rel(branch.outlet_temperature_c, outlet, 1e-9, "outlet");
    assert!((branch.wall_temperature_c - 80.0).abs() <= 1e-12);
}

#[test]
fn laminar_branch_holds_nu_366_and_436() {
    let water40 = fluid(Medium::Water, 40.0).unwrap_or_else(|e| panic!("{e}"));
    let k = water40.conductivity_w_mk.unwrap_or(0.0);
    let cp = water40.specific_heat_j_kgk.unwrap_or(0.0);
    let held = heated_pipe(
        water40.clone(),
        0.01,
        WallHeat {
            heat_w: None,
            wall_temperature_c: Some(80.0),
        },
        2.0,
        0.02,
        None,
    );
    let got = heat(
        &held,
        &solve(&held, "FC1").unwrap_or_else(|e| panic!("{e}")),
    )
    .unwrap_or_else(|e| panic!("{e}"))
    .unwrap_or_else(|| panic!("expected heat"));
    let branch = got.branches.first().unwrap_or_else(|| panic!("no branch"));
    let h = 3.66 * k / 0.02;
    let outlet = 80.0 - 60.0 * (-h * PI * 0.02 * 2.0 / (0.01 * cp)).exp();
    assert_eq!(branch.correlation, Correlation::Laminar);
    assert_rel(branch.nusselt, 3.66, 1e-12, "laminar wall Nu");
    assert_rel(branch.outlet_temperature_c, outlet, 1e-12, "outlet");

    let fluxed = heated_pipe(
        water40,
        0.01,
        WallHeat {
            heat_w: Some(500.0),
            wall_temperature_c: None,
        },
        2.0,
        0.02,
        None,
    );
    let flux_got = heat(
        &fluxed,
        &solve(&fluxed, "FC1").unwrap_or_else(|e| panic!("{e}")),
    )
    .unwrap_or_else(|e| panic!("{e}"))
    .unwrap_or_else(|| panic!("expected heat"));
    let fb = flux_got
        .branches
        .first()
        .unwrap_or_else(|| panic!("no branch"));
    assert_rel(fb.nusselt, 4.36, 1e-12, "laminar flux Nu");
}

#[test]
fn dittus_boelter_and_transition_continuity() {
    let found = convection(6e6, 0.7, 0.0, Boundary::Flux, HeatDirection::Heating)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(found.correlation, Correlation::DittusBoelter);
    assert_rel(
        found.nusselt,
        0.023 * 6e6_f64.powf(0.8) * 0.7_f64.powf(0.4),
        1e-12,
        "heating",
    );
    let cooled = convection(6e6, 0.7, 0.0, Boundary::Flux, HeatDirection::Cooling)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_rel(
        cooled.nusselt,
        0.023 * 6e6_f64.powf(0.8) * 0.7_f64.powf(0.3),
        1e-12,
        "cooling",
    );
    let low = convection(2299.999, 5.0, 0.0, Boundary::Flux, HeatDirection::Heating)
        .unwrap_or_else(|e| panic!("{e}"));
    let high = convection(2300.001, 5.0, 0.0, Boundary::Flux, HeatDirection::Heating)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_rel(low.nusselt, high.nusselt, 1e-5, "2300 transition");
    let edge = convection(2999.999, 5.0, 0.0, Boundary::Flux, HeatDirection::Heating)
        .unwrap_or_else(|e| panic!("{e}"));
    let over = convection(3000.0, 5.0, 0.0, Boundary::Flux, HeatDirection::Heating)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_rel(edge.nusselt, over.nusselt, 1e-5, "3000 transition");
}

#[test]
fn heat_sink_base_temperature_and_limits() {
    let air = properties(Medium::Air, 25.0).unwrap_or_else(|e| panic!("{e}"));
    let spacing = (0.1 - 21.0 * 0.001) / 20.0;
    let mass_flow = air.density_kg_m3 * 2.0 * 0.1 * 0.03;
    let velocity = mass_flow / (air.density_kg_m3 * 20.0 * spacing * 0.03);
    let re_star = air.density_kg_m3 * velocity * spacing / air.viscosity_pa_s * spacing / 0.1;
    let pr = air.prandtl();
    let nu = ((re_star * pr / 2.0).powf(-3.0)
        + (0.664 * re_star.sqrt() * pr.powf(1.0 / 3.0) * (1.0 + 3.65 / re_star.sqrt()).sqrt())
            .powf(-3.0))
    .powf(-1.0 / 3.0);
    let h = nu * air.conductivity_w_mk / spacing;
    let lc = 0.03 + 0.0005;
    let mlc = (2.0 * h / (200.0 * 0.001)).sqrt() * lc;
    let eta_f = mlc.tanh() / mlc;
    let a_f = 2.0 * lc * 0.1;
    let a_t = 21.0 * a_f + (0.1 - 0.021) * 0.1;
    let eta_o = 1.0 - 21.0 * a_f / a_t * (1.0 - eta_f);
    let rise = 50.0 / (mass_flow * air.specific_heat_j_kgk);
    let base = 25.0 + rise / 2.0 + 50.0 / (eta_o * h * a_t);

    let net = free_air(default_sink(), None);
    let found = heat(&net, &solve(&net, "FC1").unwrap_or_else(|e| panic!("{e}")))
        .unwrap_or_else(|e| panic!("{e}"))
        .unwrap_or_else(|| panic!("expected heat"));
    let got = found.sinks.first().unwrap_or_else(|| panic!("no sink"));
    assert_rel(got.channel_reynolds, re_star, 1e-12, "Re*");
    assert_rel(got.nusselt, nu, 1e-12, "Nu");
    assert_rel(got.fin_efficiency, eta_f, 1e-12, "eta_f");
    assert_rel(got.base_temperature_c, base, 1e-12, "Tb");
    assert!(got.fin_efficiency > 0.5 && got.fin_efficiency < 1.0);
    assert!(got.base_temperature_c > 30.0 && got.base_temperature_c < 60.0);

    assert_rel(
        plate_fin_nusselt(1e-3, 0.7).unwrap_or_else(|e| panic!("{e}")),
        1e-3 * 0.7 / 2.0,
        1e-3,
        "low Re*",
    );
    assert_rel(
        plate_fin_nusselt(1e6, 0.7).unwrap_or_else(|e| panic!("{e}")),
        0.664 * 1e3 * 0.7_f64.powf(1.0 / 3.0),
        1e-2,
        "high Re*",
    );
}

#[test]
fn hot_sink_fails_temperature_check_and_duct_sink_mixes() {
    let judged = |limit: Option<f64>| {
        let net = free_air(default_sink(), limit);
        let solution = solve(&net, "FC1").unwrap_or_else(|e| panic!("{e}"));
        let warm = heat(&net, &solution).unwrap_or_else(|e| panic!("{e}"));
        let case = net.flow_cases.first().unwrap_or_else(|| panic!("a case"));
        judge(case, &solution, warm.as_ref(), "sink").findings
    };
    let hot = judged(Some(30.0));
    assert!(hot.iter().any(|finding| finding.check == "energy_balance"));
    let failed: Vec<&str> = hot
        .iter()
        .filter(|finding| !finding.pass)
        .map(|finding| finding.check.as_str())
        .collect();
    assert_eq!(failed, ["temperature"]);
    assert!(judged(Some(90.0)).iter().all(|finding| finding.pass));

    let air = fluid(Medium::Air, 25.0).unwrap_or_else(|e| panic!("{e}"));
    let cp = air.specific_heat_j_kgk.unwrap_or(0.0);
    let mut duct_sink = default_sink();
    duct_sink.approach_velocity_m_s = None;
    duct_sink.branch = Some("DUCT".to_owned());
    let net = Network {
        fluid: air,
        nodes: vec![Node { id: "A".to_owned() }, Node { id: "B".to_owned() }],
        branches: vec![Branch {
            id: "DUCT".to_owned(),
            from_node: "A".to_owned(),
            to_node: "B".to_owned(),
            length_m: 1.0,
            diameter_m: 0.1,
            roughness_m: 0.0,
            fittings: Vec::new(),
            heat: None,
        }],
        flow_cases: vec![FlowCase {
            id: "FC1".to_owned(),
            pressures: vec![NodePressure {
                node: "B".to_owned(),
                pressure_pa: 0.0,
            }],
            flows: vec![NodeFlow {
                node: "A".to_owned(),
                flow_kg_s: 0.01,
            }],
            available_head_pa: None,
            velocity_limit_m_s: None,
            inlet_temperature_c: Some(25.0),
            ambient_temperature_c: None,
            temperature_limit_c: None,
        }],
        heat_sinks: vec![duct_sink],
    };
    let found = heat(&net, &solve(&net, "FC1").unwrap_or_else(|e| panic!("{e}")))
        .unwrap_or_else(|e| panic!("{e}"))
        .unwrap_or_else(|| panic!("expected heat"));
    let got = found.sinks.first().unwrap_or_else(|| panic!("no sink"));
    assert_eq!(got.air, AirSource::Network);
    assert_rel(
        got.outlet_temperature_c,
        25.0 + 50.0 / (0.01 * cp),
        1e-12,
        "duct outlet",
    );
    let node_temps: BTreeMap<&str, f64> = found
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n.temperature_c))
        .collect();
    assert_rel(
        node_temps.get("B").copied().unwrap_or(0.0),
        got.outlet_temperature_c,
        1e-12,
        "node B temp",
    );
    assert!(found.energy_balance <= 1e-9);
}

#[test]
fn parallel_branches_mix_and_validation_rejects_bad_heat() {
    let mut base = parallel();
    base.fluid = fluid(Medium::Water, 20.0).unwrap_or_else(|e| panic!("{e}"));
    let cp = base.fluid.specific_heat_j_kgk.unwrap_or(0.0);
    for branch in &mut base.branches {
        if branch.id == "WIDE" {
            branch.heat = Some(WallHeat {
                heat_w: Some(2000.0),
                wall_temperature_c: None,
            });
        }
    }
    if let Some(case) = base.flow_cases.first_mut() {
        case.inlet_temperature_c = Some(20.0);
    }
    let sol = solve(&base, "FC1").unwrap_or_else(|e| panic!("{e}"));
    let found = heat(&base, &sol)
        .unwrap_or_else(|e| panic!("{e}"))
        .unwrap_or_else(|| panic!("expected heat"));
    let total = sol
        .branches
        .iter()
        .find(|b| b.id == "FEED")
        .map_or(0.0, |b| b.mass_flow_kg_s);
    let mixed = found
        .nodes
        .iter()
        .find(|n| n.id == "C")
        .map_or(0.0, |n| n.temperature_c);
    assert_rel(mixed, 20.0 + 2000.0 / (total * cp), 1e-6, "mixed outlet");
    assert!(found.energy_balance <= 1e-6);

    assert!(
        WallHeat {
            heat_w: Some(10.0),
            wall_temperature_c: Some(50.0),
        }
        .validate()
        .is_err()
    );
    assert!(
        heated_pipe(
            water(),
            0.1,
            WallHeat {
                heat_w: Some(10.0),
                wall_temperature_c: None,
            },
            1.0,
            0.05,
            None,
        )
        .validate()
        .is_err()
    );
    let mut bad_sink = default_sink();
    bad_sink.fin_count = 200;
    assert!(bad_sink.validate().is_err());
    assert!(matches!(
        properties(Medium::Water, 150.0),
        Err(CfdError::OutOfTable(_))
    ));
    let table = heat_data().unwrap_or_else(|e| panic!("{e}"));
    assert!(table.media.iter().all(|m| !m.citation.is_empty()));
    assert!(
        !table.laminar.citation.is_empty()
            && !table.gnielinski.citation.is_empty()
            && !table.plate_fin.citation.is_empty()
    );
}
