use proptest::prelude::{ProptestConfig, Strategy, prop_assert, proptest};

use arc_cfd::network::{LAMINAR_RE, TURBULENT_RE};
use arc_cfd::{
    Boundary, Branch, FlowCase, Fluid, HeatDirection, HeatSink, Medium, Network, Node, NodeFlow,
    NodePressure, WallHeat, convection, fluid, friction, heat, plate_fin_nusselt, properties,
    solve,
};

fn water_fluid() -> Fluid {
    Fluid {
        name: "water".to_owned(),
        density_kg_m3: 998.2,
        viscosity_pa_s: 1.002e-3,
        conductivity_w_mk: Some(0.613),
        specific_heat_j_kgk: Some(4179.0),
    }
}

fn pipe_network(
    diameter_m: f64,
    length_m: f64,
    roughness_m: f64,
    flow_kg_s: f64,
    heat_w: Option<f64>,
) -> Network {
    Network {
        fluid: water_fluid(),
        nodes: vec![Node { id: "A".to_owned() }, Node { id: "B".to_owned() }],
        branches: vec![Branch {
            id: "P1".to_owned(),
            from_node: "A".to_owned(),
            to_node: "B".to_owned(),
            length_m,
            diameter_m,
            roughness_m,
            fittings: Vec::new(),
            heat: heat_w.map(|q| WallHeat {
                heat_w: Some(q),
                wall_temperature_c: None,
            }),
        }],
        flow_cases: vec![FlowCase {
            id: "FC1".to_owned(),
            pressures: vec![NodePressure {
                node: "B".to_owned(),
                pressure_pa: 0.0,
            }],
            flows: vec![NodeFlow {
                node: "A".to_owned(),
                flow_kg_s,
            }],
            available_head_pa: None,
            velocity_limit_m_s: None,
            inlet_temperature_c: heat_w.map(|_| 20.0),
            ambient_temperature_c: None,
            temperature_limit_c: None,
        }],
        heat_sinks: Vec::new(),
    }
}

fn parallel_network(
    d_feed: f64,
    d_a: f64,
    d_b: f64,
    p_in: f64,
    q_a: Option<f64>,
    q_b: Option<f64>,
) -> Network {
    let has_heat = q_a.is_some() || q_b.is_some();
    Network {
        fluid: water_fluid(),
        nodes: vec![
            Node { id: "A".to_owned() },
            Node { id: "B".to_owned() },
            Node { id: "C".to_owned() },
        ],
        branches: vec![
            Branch {
                id: "FEED".to_owned(),
                from_node: "A".to_owned(),
                to_node: "B".to_owned(),
                length_m: 5.0,
                diameter_m: d_feed,
                roughness_m: 4.5e-5,
                fittings: Vec::new(),
                heat: None,
            },
            Branch {
                id: "BA".to_owned(),
                from_node: "B".to_owned(),
                to_node: "C".to_owned(),
                length_m: 12.0,
                diameter_m: d_a,
                roughness_m: 1.5e-5,
                fittings: Vec::new(),
                heat: q_a.map(|q| WallHeat {
                    heat_w: Some(q),
                    wall_temperature_c: None,
                }),
            },
            Branch {
                id: "BB".to_owned(),
                from_node: "B".to_owned(),
                to_node: "C".to_owned(),
                length_m: 12.0,
                diameter_m: d_b,
                roughness_m: 1.5e-5,
                fittings: Vec::new(),
                heat: q_b.map(|q| WallHeat {
                    heat_w: Some(q),
                    wall_temperature_c: None,
                }),
            },
        ],
        flow_cases: vec![FlowCase {
            id: "FC1".to_owned(),
            pressures: vec![
                NodePressure {
                    node: "A".to_owned(),
                    pressure_pa: p_in,
                },
                NodePressure {
                    node: "C".to_owned(),
                    pressure_pa: 0.0,
                },
            ],
            flows: Vec::new(),
            available_head_pa: None,
            velocity_limit_m_s: None,
            inlet_temperature_c: has_heat.then_some(25.0),
            ambient_temperature_c: None,
            temperature_limit_c: None,
        }],
        heat_sinks: Vec::new(),
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 64,
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0x6366_6431),
        ..ProptestConfig::default()
    })]

    #[test]
    fn parallel_networks_conserve_mass_and_head_loss(
        d_feed in 0.04_f64..0.12,
        d_a in 0.02_f64..0.08,
        d_b in 0.02_f64..0.08,
        p_in in 100.0_f64..200_000.0,
    ) {
        let net = parallel_network(d_feed, d_a, d_b, p_in, None, None);
        let sol = solve(&net, "FC1").map_err(|err| proptest::test_runner::TestCaseError::fail(err.to_string()))?;
        prop_assert!(sol.mass_balance <= 1e-8, "mass balance {}", sol.mass_balance);
        prop_assert!(sol.residual <= 1e-9, "residual {}", sol.residual);
        let feed = sol.branches.first().map_or(0.0, |b| b.mass_flow_kg_s);
        let ba = sol.branches.get(1).map_or(0.0, |b| b.mass_flow_kg_s);
        let bb = sol.branches.get(2).map_or(0.0, |b| b.mass_flow_kg_s);
        prop_assert!(feed.is_finite() && ba.is_finite() && bb.is_finite());
        prop_assert!(feed > 0.0 && ba > 0.0 && bb > 0.0);
        prop_assert!((feed - (ba + bb)).abs() <= 1e-7 * feed.max(1.0));
        let p_a = sol.nodes.first().map_or(0.0, |n| n.pressure_pa);
        let p_b = sol.nodes.get(1).map_or(0.0, |n| n.pressure_pa);
        let p_c = sol.nodes.get(2).map_or(0.0, |n| n.pressure_pa);
        prop_assert!(p_a >= p_b && p_b >= p_c);
        let dp_a = sol.branches.get(1).map_or(0.0, |b| b.pressure_drop_pa);
        let dp_b = sol.branches.get(2).map_or(0.0, |b| b.pressure_drop_pa);
        prop_assert!((dp_a - dp_b).abs() <= 1e-6 * p_in.max(1.0));
        prop_assert!(((p_b - p_c) - dp_a).abs() <= 1e-6 * p_in.max(1.0));
    }

    #[test]
    fn pressure_drop_is_monotone_in_flow_and_roughness(
        d in 0.02_f64..0.1,
        l in 1.0_f64..50.0,
        m1 in 0.1_f64..4.0,
        dm in 0.05_f64..4.0,
        r1 in 0.0_f64..5e-4,
        dr in 0.0_f64..5e-4,
    ) {
        let s1 = solve(&pipe_network(d, l, r1, m1, None), "FC1")
            .map_err(|err| proptest::test_runner::TestCaseError::fail(err.to_string()))?;
        let s2 = solve(&pipe_network(d, l, r1, m1 + dm, None), "FC1")
            .map_err(|err| proptest::test_runner::TestCaseError::fail(err.to_string()))?;
        let s3 = solve(&pipe_network(d, l, r1 + dr, m1, None), "FC1")
            .map_err(|err| proptest::test_runner::TestCaseError::fail(err.to_string()))?;
        let dp1 = s1.branches.first().map_or(0.0, |b| b.pressure_drop_pa);
        let dp2 = s2.branches.first().map_or(0.0, |b| b.pressure_drop_pa);
        let dp3 = s3.branches.first().map_or(0.0, |b| b.pressure_drop_pa);
        prop_assert!(dp2 > dp1, "dp must increase with flow: {dp1} -> {dp2}");
        prop_assert!(dp3 >= dp1 - 1e-9, "dp must be non-decreasing with roughness: {dp1} -> {dp3}");
    }

    #[test]
    fn friction_is_positive_finite_and_continuous_at_boundaries(
        re in (1.0_f64..1e7).prop_map(|x| x),
        eps in 0.0_f64..0.05,
    ) {
        let f = friction(re, eps);
        prop_assert!(f.is_finite() && f > 0.0);
        let f_lam_lo = friction(LAMINAR_RE - 1e-4, eps);
        let f_lam_hi = friction(LAMINAR_RE + 1e-4, eps);
        prop_assert!((f_lam_lo - f_lam_hi).abs() / f_lam_lo <= 1e-4);
        let f_turb_lo = friction(TURBULENT_RE - 1e-4, eps);
        let f_turb_hi = friction(TURBULENT_RE + 1e-4, eps);
        prop_assert!((f_turb_lo - f_turb_hi).abs() / f_turb_hi <= 1e-4);
    }

    #[test]
    fn convection_nusselt_is_positive_finite_and_continuous(
        re in 10.0_f64..8e6,
        pr in 0.6_f64..100.0,
        eps in 0.0_f64..0.02,
    ) {
        let flux = convection(re, pr, eps, Boundary::Flux, HeatDirection::Heating)
            .map_err(|err| proptest::test_runner::TestCaseError::fail(err.to_string()))?;
        let wall = convection(re, pr, eps, Boundary::Wall, HeatDirection::Cooling)
            .map_err(|err| proptest::test_runner::TestCaseError::fail(err.to_string()))?;
        prop_assert!(flux.nusselt.is_finite() && flux.nusselt > 0.0);
        prop_assert!(wall.nusselt.is_finite() && wall.nusselt > 0.0);
        let lo = convection(2299.999, pr, eps, Boundary::Flux, HeatDirection::Heating)
            .map_err(|err| proptest::test_runner::TestCaseError::fail(err.to_string()))?;
        let hi = convection(2300.001, pr, eps, Boundary::Flux, HeatDirection::Heating)
            .map_err(|err| proptest::test_runner::TestCaseError::fail(err.to_string()))?;
        prop_assert!((lo.nusselt - hi.nusselt).abs() / lo.nusselt <= 1e-4);
    }

    #[test]
    fn energy_conserved_in_heated_parallel_networks(
        p_in in 1_000.0_f64..80_000.0,
        q_a in -5_000.0_f64..15_000.0,
        q_b in -5_000.0_f64..15_000.0,
    ) {
        let net = parallel_network(0.08, 0.05, 0.03, p_in, Some(q_a), Some(q_b));
        let sol = solve(&net, "FC1")
            .map_err(|err| proptest::test_runner::TestCaseError::fail(err.to_string()))?;
        let h_opt = heat(&net, &sol)
            .map_err(|err| proptest::test_runner::TestCaseError::fail(err.to_string()))?;
        let h = h_opt.ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected heat"))?;
        prop_assert!(h.energy_balance.is_finite() && h.energy_balance <= 1e-6);
        prop_assert!(h.max_temperature_c().is_finite());
        for node in &h.nodes {
            prop_assert!(node.temperature_c.is_finite());
        }
    }

    #[test]
    fn plate_fin_nusselt_is_monotone_in_reynolds_and_bounded(
        re1 in 1e-2_f64..1e4,
        factor in 1.1_f64..5.0,
        pr in 0.5_f64..20.0,
    ) {
        let nu1 = plate_fin_nusselt(re1, pr)
            .map_err(|err| proptest::test_runner::TestCaseError::fail(err.to_string()))?;
        let nu2 = plate_fin_nusselt(re1 * factor, pr)
            .map_err(|err| proptest::test_runner::TestCaseError::fail(err.to_string()))?;
        prop_assert!(nu1.is_finite() && nu2.is_finite());
        prop_assert!(nu1 > 0.0 && nu2 > nu1);
    }

    #[test]
    fn ducted_heat_sink_conserves_energy_and_bounds_fin_efficiency(
        heat_load in 1.0_f64..200.0,
        flow in 0.005_f64..0.1,
        fin_count in 4_u32..25,
    ) {
        let air = fluid(Medium::Air, 25.0)
            .map_err(|err| proptest::test_runner::TestCaseError::fail(err.to_string()))?;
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
                pressures: vec![NodePressure { node: "B".to_owned(), pressure_pa: 0.0 }],
                flows: vec![NodeFlow { node: "A".to_owned(), flow_kg_s: flow }],
                available_head_pa: None,
                velocity_limit_m_s: None,
                inlet_temperature_c: Some(25.0),
                ambient_temperature_c: None,
                temperature_limit_c: None,
            }],
            heat_sinks: vec![HeatSink {
                id: "HS1".to_owned(),
                base_width_m: 0.1,
                base_length_m: 0.1,
                fin_height_m: 0.03,
                fin_thickness_m: 0.001,
                fin_count,
                conductivity_w_mk: 200.0,
                heat_load_w: heat_load,
                approach_velocity_m_s: None,
                branch: Some("DUCT".to_owned()),
            }],
        };
        let sol = solve(&net, "FC1")
            .map_err(|err| proptest::test_runner::TestCaseError::fail(err.to_string()))?;
        let h_opt = heat(&net, &sol)
            .map_err(|err| proptest::test_runner::TestCaseError::fail(err.to_string()))?;
        let h = h_opt.ok_or_else(|| proptest::test_runner::TestCaseError::fail("expected heat"))?;
        let sink = h.sinks.first().ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing sink"))?;
        prop_assert!(h.energy_balance <= 1e-9);
        prop_assert!(sink.fin_efficiency > 0.0 && sink.fin_efficiency <= 1.0);
        prop_assert!(sink.surface_efficiency > 0.0 && sink.surface_efficiency <= 1.0);
        prop_assert!(sink.resistance_k_w > 0.0 && sink.resistance_k_w.is_finite());
        prop_assert!(sink.base_temperature_c > sink.inlet_temperature_c);
    }

    #[test]
    fn nonfinite_and_invalid_inputs_are_rejected(bad in proptest::sample::select(vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -1.0])) {
        let mut net = pipe_network(0.05, 10.0, 0.0, 1.0, None);
        net.fluid.density_kg_m3 = bad;
        prop_assert!(net.validate().is_err());

        let mut net2 = pipe_network(0.05, 10.0, 0.0, 1.0, None);
        if let Some(b) = net2.branches.first_mut() {
            b.diameter_m = bad;
        }
        prop_assert!(net2.validate().is_err());

        if !bad.is_finite() {
            prop_assert!(properties(Medium::Air, bad).is_err());
            prop_assert!(properties(Medium::Water, bad).is_err());
        }
    }
}

#[test]
fn junction_rejects_a_dropped_branch() {
    for pressure in [100., 1000., 10000., 100000.] {
        for left in [0.025, 0.04, 0.065] {
            for right in [0.025, 0.04, 0.065] {
                let net = parallel_network(0.08, left, right, pressure, None, None);
                let sol = solve(&net, "FC1").expect("parallel network");
                let [feed, a, b] = sol.branches.as_slice() else {
                    unreachable!()
                };
                let balance = |last: f64| {
                    let residual = feed.mass_flow_kg_s - a.mass_flow_kg_s - last;
                    residual.is_finite() && residual.abs() <= 1e-7 * feed.mass_flow_kg_s.max(1.)
                };
                assert!(balance(b.mass_flow_kg_s));
                assert!(!balance(0.));
            }
        }
    }
}

#[test]
fn degenerate_and_boundary_inputs_stay_finite() {
    assert_eq!(arc_cfd::friction(0.0, 0.0), 0.0);
    assert_eq!(arc_cfd::friction(-5.0, 0.0), 0.0);
    assert_eq!(arc_cfd::friction(f64::NAN, 0.0), 0.0);
    assert_eq!(arc_cfd::swamee_jain(0.0, 0.0), 0.0);
    assert_eq!(arc_cfd::swamee_jain(-1.0, 0.0), 0.0);
    assert_eq!(plate_fin_nusselt(0.0, 0.7).unwrap(), 0.0);
    assert_eq!(plate_fin_nusselt(-10.0, 0.7).unwrap(), 0.0);
    assert_eq!(plate_fin_nusselt(100.0, 0.0).unwrap(), 0.0);

    let single_fin = HeatSink {
        id: "S1".to_owned(),
        base_width_m: 0.1,
        base_length_m: 0.1,
        fin_height_m: 0.02,
        fin_thickness_m: 0.002,
        fin_count: 1,
        conductivity_w_mk: 200.0,
        heat_load_w: 10.0,
        approach_velocity_m_s: Some(1.0),
        branch: None,
    };
    assert_eq!(single_fin.spacing_m(), 0.0);

    let mut bad_temp = pipe_network(0.05, 10.0, 0.0, 1.0, None);
    if let Some(case) = bad_temp.flow_cases.first_mut() {
        case.temperature_limit_c = Some(-300.0);
    }
    assert!(bad_temp.validate().is_err());

    let zero_len = [arc_cfd::DuctRun {
        id: "R1".to_owned(),
        points_m: vec![[0.0, 0.0, 0.0], [0.0, 0.0, 0.0]],
        diameter_m: 0.05,
    }];
    assert!(arc_cfd::idealize_runs(&zero_len, &[]).is_err());

    let bad_dia = [arc_cfd::DuctRun {
        id: "R1".to_owned(),
        points_m: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
        diameter_m: 0.0,
    }];
    assert!(arc_cfd::idealize_runs(&bad_dia, &[]).is_err());

    let zero_flow = parallel_network(0.08, 0.05, 0.03, 0.0, None, None);
    let sol = solve(&zero_flow, "FC1").unwrap();
    assert!(sol.branches.iter().all(|b| b.mass_flow_kg_s.is_finite()));
    assert!(sol.branches.iter().all(|b| b.mass_flow_kg_s.abs() <= 1e-8));
}

#[test]
fn banded_schur_matches_chain_conservation_at_scale() {
    for len in [10usize, 24, 64] {
        let nodes: Vec<Node> = (0..=len)
            .map(|i| Node {
                id: format!("N{i}"),
            })
            .collect();
        let branches: Vec<Branch> = (0..len)
            .map(|i| Branch {
                id: format!("B{i}"),
                from_node: format!("N{i}"),
                to_node: format!("N{}", i + 1),
                length_m: 1.0 + f64::from(u32::try_from(i % 5).unwrap_or(0)) * 0.25,
                diameter_m: 0.05,
                roughness_m: 4.5e-5,
                fittings: Vec::new(),
                heat: None,
            })
            .collect();
        let net = Network {
            fluid: water_fluid(),
            nodes,
            branches,
            flow_cases: vec![FlowCase {
                id: "CHAIN".to_owned(),
                pressures: vec![
                    NodePressure {
                        node: "N0".to_owned(),
                        pressure_pa: 200_000.0,
                    },
                    NodePressure {
                        node: format!("N{len}"),
                        pressure_pa: 50_000.0,
                    },
                ],
                flows: Vec::new(),
                available_head_pa: None,
                velocity_limit_m_s: None,
                inlet_temperature_c: None,
                ambient_temperature_c: None,
                temperature_limit_c: None,
            }],
            heat_sinks: Vec::new(),
        };
        let sol = solve(&net, "CHAIN").unwrap();
        let first_flow = sol.branches.first().unwrap().mass_flow_kg_s;
        assert!(first_flow > 0.0);
        for b in &sol.branches {
            let rel = (b.mass_flow_kg_s - first_flow).abs() / first_flow;
            assert!(rel < 1e-8, "len={len} branch={} rel={rel}", b.id);
        }
        assert!(sol.mass_balance < 1e-8);
    }
}
