use std::f64::consts::PI;

use arc_kernel::geom::{TopoId, Vec3};
use arc_kernel::mesh::TriMesh;
use arc_kernel::physics::{
    BarElement, ConservationNetwork, ConvectiveBc, CsrMatrix, DirichletDof, DirichletNode,
    FixedTempBc, FlowSource, NetworkBranch, NodalLoad, PhysicsError, PortPair,
    ThermalConductance, ThermalModel, TrussModel, assemble_truss_matrices, bar_conductance,
    biot_number, cavitation_margin, choked_mass_flux, colebrook_friction_factor,
    darcy_weisbach_drop_pa, haaland_friction_factor, isentropic_relations, mach_from_area_ratio,
    mesh_face_area, pcg_solve, reynolds_number, seal_certificate, solve_modes, solve_network,
    solve_thermal_steady, solve_thermal_transient, solve_truss_static,
};
use arc_kernel::units::Dims;

const S355_E_PA: f64 = 210.0e9;
const S355_RHO_KG_M3: f64 = 7850.0;
const S355_YIELD_PA: f64 = 355.0e6;

fn check(cond: bool, msg: &'static str) -> Result<(), String> {
    if cond {
        Ok(())
    } else {
        Err(msg.to_owned())
    }
}

fn launch_tower_bay() -> TrussModel {
    let w = 4.0;
    let h = 6.0;
    let nodes = vec![
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(w, 0.0, 0.0),
        Vec3::new(w, w, 0.0),
        Vec3::new(0.0, w, 0.0),
        Vec3::new(0.0, 0.0, h),
        Vec3::new(w, 0.0, h),
        Vec3::new(w, w, h),
        Vec3::new(0.0, w, h),
    ];

    let col_area = 0.012;
    let brace_area = 0.004;
    let beam_area = 0.006;
    let make_bar = |n0: usize, n1: usize, area_m2: f64| BarElement {
        n0,
        n1,
        youngs_modulus_pa: S355_E_PA,
        area_m2,
        density_kg_m3: S355_RHO_KG_M3,
        yield_stress_pa: S355_YIELD_PA,
    };

    let elements = vec![
        make_bar(0, 4, col_area),
        make_bar(1, 5, col_area),
        make_bar(2, 6, col_area),
        make_bar(3, 7, col_area),
        make_bar(4, 5, beam_area),
        make_bar(5, 6, beam_area),
        make_bar(6, 7, beam_area),
        make_bar(7, 4, beam_area),
        make_bar(4, 6, brace_area),
        make_bar(5, 7, brace_area),
        make_bar(0, 5, brace_area),
        make_bar(1, 4, brace_area),
        make_bar(1, 6, brace_area),
        make_bar(2, 5, brace_area),
        make_bar(2, 7, brace_area),
        make_bar(3, 6, brace_area),
        make_bar(3, 4, brace_area),
        make_bar(0, 7, brace_area),
    ];

    let mut constraints = Vec::new();
    for node in 0..4 {
        for axis in 0..3 {
            constraints.push(DirichletDof {
                node,
                axis,
                value_m: 0.0,
            });
        }
    }

    let loads = vec![
        NodalLoad {
            node: 4,
            force_n: Vec3::new(35_000.0, 0.0, -250_000.0),
        },
        NodalLoad {
            node: 5,
            force_n: Vec3::new(35_000.0, 0.0, -250_000.0),
        },
        NodalLoad {
            node: 6,
            force_n: Vec3::new(35_000.0, 0.0, -250_000.0),
        },
        NodalLoad {
            node: 7,
            force_n: Vec3::new(35_000.0, 0.0, -250_000.0),
        },
    ];

    TrussModel {
        nodes,
        elements,
        constraints,
        loads,
    }
}

#[test]
fn launch_tower_truss_static_and_modal() -> Result<(), String> {
    let model = launch_tower_bay();
    let sol = solve_truss_static(&model, 1e-12, 500).map_err(|err| err.to_string())?;

    check(sol.max_displacement_m > 0.0, "max displacement must be positive")?;
    check(sol.max_displacement_m < 0.05, "max displacement exceeds 50 mm")?;
    check(sol.min_safety_factor > 2.0, "safety factor below 2.0")?;
    check(sol.energy_balance_error < 1e-9, "energy balance error too large")?;

    let (k_global, m_diag) =
        assemble_truss_matrices(&model.nodes, &model.elements).map_err(|err| err.to_string())?;
    let constrained: Vec<usize> = (0..12).collect();
    let modal =
        solve_modes(&k_global, &m_diag, &constrained, 2, 1e-10, 500).map_err(|err| err.to_string())?;
    check(modal.modes.len() == 2, "expected 2 modes")?;

    let (Some(m0), Some(m1)) = (modal.modes.first(), modal.modes.get(1)) else {
        return Err("missing extracted modes".to_owned());
    };
    check(m0.frequency_hz > 5.0, "mode 0 frequency too low")?;
    check(m0.frequency_hz < 100.0, "mode 0 frequency too high")?;
    check(m1.frequency_hz >= m0.frequency_hz * (1.0 - 1e-9), "modes out of order")?;
    check(m0.rayleigh_residual < 1e-8, "mode 0 rayleigh residual too large")?;
    check(m1.rayleigh_residual < 1e-8, "mode 1 rayleigh residual too large")?;

    let cert = seal_certificate(
        "fea_modal_launch_tower",
        b"s355_launch_bay_4x4x6",
        m0.rayleigh_residual.max(m1.rayleigh_residual),
        sol.energy_balance_error,
        1e-7,
        &[Dims::FORCE, Dims::LENGTH, Dims::FREQUENCY],
    )
    .map_err(|err| err.to_string())?;
    check(cert.passed, "certificate did not pass")?;
    check(cert.digest_hex().len() == 64, "digest hex length mismatch")?;
    Ok(())
}

#[test]
fn lox_turbopump_feed_line_and_nozzle() -> Result<(), String> {
    let rho_lox = 1141.0;
    let mu_lox = 1.95e-4;
    let diameter = 0.15;
    let length = 3.5;
    let velocity = 8.5;
    let roughness = 1.5e-5;
    let rel_eps = roughness / diameter;

    let re = reynolds_number(rho_lox, velocity, diameter, mu_lox).map_err(|err| err.to_string())?;
    check(re > 5.0e6, "reynolds too low")?;

    let f_haaland = haaland_friction_factor(re, rel_eps).map_err(|err| err.to_string())?;
    let f_colebrook =
        colebrook_friction_factor(re, rel_eps, 1e-10, 64).map_err(|err| err.to_string())?;
    check((f_haaland - f_colebrook).abs() / f_colebrook < 0.02, "haaland vs colebrook drift")?;

    let dp = darcy_weisbach_drop_pa(f_colebrook, length, diameter, rho_lox, velocity)
        .map_err(|err| err.to_string())?;
    check(dp > 5_000.0 && dp < 50_000.0, "pressure drop out of range")?;

    let cav = cavitation_margin(380_000.0, 99_500.0, rho_lox, 9.80665, 12.0)
        .map_err(|err| err.to_string())?;
    check(cav.npsh_available_m > 25.0, "npsh_a too low")?;
    check(cav.margin_m > 13.0, "cavitation margin too low")?;
    check(!cav.cavitating, "unexpected cavitation")?;

    let cav_bad = cavitation_margin(150_000.0, 99_500.0, rho_lox, 9.80665, 12.0)
        .map_err(|err| err.to_string())?;
    check(cav_bad.cavitating, "expected cavitation")?;

    let state = isentropic_relations(2.0, 1.4).map_err(|err| err.to_string())?;
    check((state.area_ratio - 1.6875).abs() < 1e-12, "area ratio mismatch at M=2")?;
    check((state.total_to_static_temp - 1.8).abs() < 1e-12, "T0/T mismatch at M=2")?;
    check(
        (state.total_to_static_pressure - 1.8_f64.powf(3.5)).abs() < 1e-10,
        "P0/P mismatch at M=2",
    )?;

    let m_inv = mach_from_area_ratio(1.6875, 1.4, true, 1e-11, 64).map_err(|err| err.to_string())?;
    check((m_inv - 2.0).abs() < 1e-9, "supersonic mach inversion failed")?;

    let m_sub =
        mach_from_area_ratio(1.6875, 1.4, false, 1e-11, 64).map_err(|err| err.to_string())?;
    check(m_sub > 0.3 && m_sub < 0.45, "subsonic mach inversion out of range")?;

    let g_star = choked_mass_flux(7.0e6, 300.0, 1.4, 287.05).map_err(|err| err.to_string())?;
    check(g_star > 15_000.0 && g_star < 17_000.0, "choked mass flux out of range")?;
    Ok(())
}

#[test]
fn flight_controller_pcb_thermal_steady_and_transient() -> Result<(), String> {
    let via_g = bar_conductance(390.0, 12.0 * PI * 0.0002 * 0.0002, 0.0016)
        .map_err(|err| err.to_string())?;
    let spreader_g = bar_conductance(167.0, 0.0004, 0.015).map_err(|err| err.to_string())?;
    let pad_g = bar_conductance(5.0, 0.0012, 0.0005).map_err(|err| err.to_string())?;

    let mut mesh = TriMesh::default();
    let tag_top = TopoId::derive("pcb.chassis.fin", "top", "").map_err(|err| err.to_string())?;
    let v0 = mesh
        .push_vertex(Vec3::new(0.0, 0.0, 0.0))
        .map_err(|err| err.to_string())?;
    let v1 = mesh
        .push_vertex(Vec3::new(0.1, 0.0, 0.0))
        .map_err(|err| err.to_string())?;
    let v2 = mesh
        .push_vertex(Vec3::new(0.1, 0.08, 0.0))
        .map_err(|err| err.to_string())?;
    let v3 = mesh
        .push_vertex(Vec3::new(0.0, 0.08, 0.0))
        .map_err(|err| err.to_string())?;
    mesh.push_triangle([v0, v1, v2], tag_top)
        .map_err(|err| err.to_string())?;
    mesh.push_triangle([v0, v2, v3], tag_top)
        .map_err(|err| err.to_string())?;
    let chassis_area = mesh_face_area(&mesh, tag_top).map_err(|err| err.to_string())?;
    check((chassis_area - 0.008).abs() < 1e-12, "chassis area mismatch")?;

    let bi = biot_number(35.0, 0.003, 167.0).map_err(|err| err.to_string())?;
    check(bi < 0.01, "biot number too high")?;

    let t_amb = 298.15;
    let model = ThermalModel {
        n_nodes: 4,
        capacities_j_k: vec![1.5, 1.2, 8.0, 45.0],
        heat_sources_w: vec![4.5, 3.0, 0.0, 0.0],
        conductances: vec![
            ThermalConductance {
                n0: 0,
                n1: 2,
                conductance_w_k: via_g.max(0.8),
            },
            ThermalConductance {
                n0: 1,
                n1: 2,
                conductance_w_k: 0.75,
            },
            ThermalConductance {
                n0: 2,
                n1: 3,
                conductance_w_k: spreader_g.min(pad_g),
            },
        ],
        convective_bcs: vec![ConvectiveBc {
            node: 3,
            h_w_m2k: 35.0,
            area_m2: chassis_area * 12.0,
            ambient_k: t_amb,
        }],
        fixed_temps: vec![],
    };

    let steady = solve_thermal_steady(&model, 1e-12, 200).map_err(|err| err.to_string())?;
    let t_mcu_c = steady.max_temp_k - 273.15;
    check(t_mcu_c < 105.0, "mcu junction temp exceeded 105 C")?;
    check(steady.power_balance_error_w < 1e-10, "steady power balance error")?;
    check((steady.total_heat_in_w - 7.5).abs() < 1e-12, "heat input mismatch")?;

    let init = vec![t_amb; 4];
    let tr = solve_thermal_transient(&model, &init, 2.0, 250, 1e-12, 200)
        .map_err(|err| err.to_string())?;
    for (t_dyn, t_ss) in tr.final_temperatures_k.iter().zip(steady.temperatures_k.iter()) {
        check((t_dyn - t_ss).abs() < 0.05, "transient did not converge to steady")?;
    }
    check(tr.final_power_balance_error_w < 1e-9, "transient power balance error")?;

    let fixed_model = ThermalModel {
        n_nodes: 2,
        capacities_j_k: vec![],
        heat_sources_w: vec![10.0, 0.0],
        conductances: vec![ThermalConductance {
            n0: 0,
            n1: 1,
            conductance_w_k: 0.5,
        }],
        convective_bcs: vec![],
        fixed_temps: vec![FixedTempBc {
            node: 1,
            temp_k: 300.0,
        }],
    };
    let fx = solve_thermal_steady(&fixed_model, 1e-12, 100).map_err(|err| err.to_string())?;
    let t0 = fx.temperatures_k.first().copied().unwrap_or(0.0);
    check((t0 - 320.0).abs() < 1e-10, "fixed temp solve mismatch")?;
    check(fx.power_balance_error_w < 1e-12, "fixed temp power balance error")?;
    Ok(())
}

#[test]
fn avionics_28v_to_3v3_bus_conservation() -> Result<(), String> {
    let pair = PortPair::electrical();
    check(pair.is_power_conjugate(), "electrical port pair not conjugate")?;

    let net = ConservationNetwork {
        n_nodes: 4,
        port_pair: pair,
        branches: vec![
            NetworkBranch {
                n0: 0,
                n1: 1,
                conductance: 10.0,
            },
            NetworkBranch {
                n0: 1,
                n1: 2,
                conductance: 5.0,
            },
            NetworkBranch {
                n0: 1,
                n1: 3,
                conductance: 0.2,
            },
            NetworkBranch {
                n0: 2,
                n1: 3,
                conductance: 0.5,
            },
        ],
        fixed_nodes: vec![
            DirichletNode {
                node: 0,
                effort: 28.0,
            },
            DirichletNode {
                node: 3,
                effort: 0.0,
            },
        ],
        flow_sources: vec![FlowSource {
            node: 2,
            flow: -1.5,
        }],
    };
    let sol = solve_network(&net, 1e-12, 200).map_err(|err| err.to_string())?;
    check(sol.max_conservation_error < 1e-12, "conservation residual too large")?;
    let v1 = sol.efforts.get(1).copied().unwrap_or(0.0);
    let v2 = sol.efforts.get(2).copied().unwrap_or(0.0);
    check(v1 > v2 && v2 > 0.0, "voltage ordering violated")?;
    check(v1 < 28.0, "voltage exceeds supply")?;
    Ok(())
}

#[test]
fn pcg_solves_large_spd_system() -> Result<(), String> {
    let n = 40usize;
    let mut triplets = Vec::new();
    for i in 0..n {
        triplets.push((i, i, 4.0));
        if i > 0 {
            triplets.push((i, i - 1, -1.0));
            triplets.push((i - 1, i, -1.0));
        }
    }
    let mat = CsrMatrix::from_triplets(n, n, &triplets).map_err(|err| err.to_string())?;
    check(mat.is_symmetric(1e-12).map_err(|err| err.to_string())?, "matrix not symmetric")?;
    let b = vec![1.0; n];
    let rep = pcg_solve(&mat, &b, 1e-12, 200).map_err(|err| err.to_string())?;
    check(rep.relative_residual <= 1e-12, "pcg residual too high")?;
    check(rep.iterations < n, "pcg iteration count too high")?;
    Ok(())
}

#[test]
fn rejects_singular_mechanism_and_invalid_inputs() {
    let mechanism = TrussModel {
        nodes: vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ],
        elements: vec![
            BarElement {
                n0: 0,
                n1: 1,
                youngs_modulus_pa: S355_E_PA,
                area_m2: 0.01,
                density_kg_m3: S355_RHO_KG_M3,
                yield_stress_pa: S355_YIELD_PA,
            },
            BarElement {
                n0: 1,
                n1: 2,
                youngs_modulus_pa: S355_E_PA,
                area_m2: 0.01,
                density_kg_m3: S355_RHO_KG_M3,
                yield_stress_pa: S355_YIELD_PA,
            },
            BarElement {
                n0: 2,
                n1: 3,
                youngs_modulus_pa: S355_E_PA,
                area_m2: 0.01,
                density_kg_m3: S355_RHO_KG_M3,
                yield_stress_pa: S355_YIELD_PA,
            },
            BarElement {
                n0: 3,
                n1: 0,
                youngs_modulus_pa: S355_E_PA,
                area_m2: 0.01,
                density_kg_m3: S355_RHO_KG_M3,
                yield_stress_pa: S355_YIELD_PA,
            },
        ],
        constraints: vec![
            DirichletDof { node: 0, axis: 0, value_m: 0.0 },
            DirichletDof { node: 0, axis: 1, value_m: 0.0 },
            DirichletDof { node: 0, axis: 2, value_m: 0.0 },
            DirichletDof { node: 1, axis: 1, value_m: 0.0 },
            DirichletDof { node: 1, axis: 2, value_m: 0.0 },
            DirichletDof { node: 2, axis: 2, value_m: 0.0 },
            DirichletDof { node: 3, axis: 2, value_m: 0.0 },
        ],
        loads: vec![NodalLoad {
            node: 2,
            force_n: Vec3::new(0.0, -1000.0, 0.0),
        }],
    };
    let mech_res = solve_truss_static(&mechanism, 1e-12, 200);
    assert!(matches!(mech_res, Err(PhysicsError::SingularMatrix { .. })));

    let neg_e = assemble_truss_matrices(
        &[Vec3::ZERO, Vec3::UNIT_X],
        &[BarElement {
            n0: 0,
            n1: 1,
            youngs_modulus_pa: -1.0,
            area_m2: 0.01,
            density_kg_m3: 7850.0,
            yield_stress_pa: 355e6,
        }],
    );
    assert!(matches!(neg_e, Err(PhysicsError::InvalidParameter { .. })));

    let zero_len = assemble_truss_matrices(
        &[Vec3::ZERO, Vec3::ZERO],
        &[BarElement {
            n0: 0,
            n1: 1,
            youngs_modulus_pa: S355_E_PA,
            area_m2: 0.01,
            density_kg_m3: 7850.0,
            yield_stress_pa: 355e6,
        }],
    );
    assert!(matches!(zero_len, Err(PhysicsError::ZeroLengthElement { .. })));

    let neg_cond = solve_thermal_steady(
        &ThermalModel {
            n_nodes: 2,
            capacities_j_k: vec![],
            heat_sources_w: vec![1.0, 0.0],
            conductances: vec![ThermalConductance {
                n0: 0,
                n1: 1,
                conductance_w_k: -0.5,
            }],
            convective_bcs: vec![],
            fixed_temps: vec![FixedTempBc { node: 1, temp_k: 300.0 }],
        },
        1e-12,
        100,
    );
    assert!(matches!(neg_cond, Err(PhysicsError::InvalidParameter { .. })));

    let bad_port = PortPair::new(Dims::FORCE, Dims::TEMPERATURE);
    assert!(matches!(bad_port, Err(PhysicsError::NonConjugatePortPair)));
}
