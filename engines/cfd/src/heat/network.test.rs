use super::{DuctedGraph, advection_order};

#[test]
fn advection_order_respects_directed_flow_over_pressure() {
    let graph = DuctedGraph {
        into_sum: vec![0.0, 1.0, 1.0],
        out_sum: vec![1.0, 1.0, 0.0],
        out_offsets: vec![0, 1, 2, 2],
        out_edges: vec![(0, 1), (1, 2)],
    };
    let order = advection_order(&graph, &[0.0, 50.0, 100.0]);
    assert_eq!(order, vec![0, 1, 2]);
}

#[test]
fn compute_sink_heat_handles_zero_convection_without_nan() {
    let sink = crate::network::HeatSink {
        id: "S".to_owned(),
        base_width_m: 0.1,
        base_length_m: 0.1,
        fin_height_m: 0.02,
        fin_thickness_m: 0.002,
        fin_count: 5,
        conductivity_w_mk: 200.0,
        heat_load_w: 0.0,
        approach_velocity_m_s: None,
        branch: Some("B".to_owned()),
    };
    let zero_k = super::ThermalMedium {
        density: 1.2,
        specific_heat: 1005.0,
        viscosity: 1.8e-5,
        conductivity: 0.0,
    };
    let res =
        super::compute_sink_heat(&sink, zero_k, 0.01, 25.0, super::AirSource::Network).unwrap();
    assert_eq!(res.fin_efficiency, 1.0);
}

#[test]
fn compute_sink_heat_returns_zero_fin_efficiency_for_infinite_mlc() {
    let sink = crate::network::HeatSink {
        id: "S".to_owned(),
        base_width_m: 0.1,
        base_length_m: 0.1,
        fin_height_m: 0.02,
        fin_thickness_m: 1e-150,
        fin_count: 5,
        conductivity_w_mk: 1e-200,
        heat_load_w: 0.0,
        approach_velocity_m_s: None,
        branch: Some("B".to_owned()),
    };
    let air = super::ThermalMedium {
        density: 1.2,
        specific_heat: 1005.0,
        viscosity: 1.8e-5,
        conductivity: 0.026,
    };
    let res = super::compute_sink_heat(&sink, air, 0.01, 25.0, super::AirSource::Network).unwrap();
    assert_eq!(res.fin_efficiency, 0.0);
}
