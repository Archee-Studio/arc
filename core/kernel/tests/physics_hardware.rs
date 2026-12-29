use std::f64::consts::PI;

use arc_kernel::geom::{TopoId, Vec3};
use arc_kernel::mesh::TriMesh;
use arc_kernel::physics::{ConservationNetwork, ConvectiveBc, CsrMatrix, DirichletNode, FixedTempBc, FlowSource, NetworkBranch, PhysicsError, PortPair, ThermalConductance, ThermalModel, bar_conductance, biot_number, mesh_face_area, pcg_solve, solve_network, solve_thermal_steady, solve_thermal_transient};
use arc_kernel::units::Dims;

fn check(cond: bool, msg: &'static str) -> Result<(), String> {
    if cond {
        Ok(())
    } else {
        Err(msg.to_owned())
    }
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
fn rejects_invalid_inputs() {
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
