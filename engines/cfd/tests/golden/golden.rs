use std::collections::BTreeMap;

use arc_cfd::{HeatSolution, Network, NetworkSolution, heat, judge, solve};

use crate::support::assert_rel;

#[derive(serde::Deserialize)]
struct Golden {
    solution: NetworkSolution,
    heat: Option<HeatSolution>,
    checks: BTreeMap<String, bool>,
}

fn assert_flow_parity(rs_sol: &NetworkSolution, py_sol: &NetworkSolution) {
    assert_eq!(rs_sol.branches.len(), py_sol.branches.len());
    for (rb, pb) in rs_sol.branches.iter().zip(py_sol.branches.iter()) {
        assert_eq!(rb.id, pb.id);
        assert_eq!(rb.regime, pb.regime);
        assert_rel(rb.mass_flow_kg_s, pb.mass_flow_kg_s, 1e-9, "mass_flow");
        assert_rel(rb.velocity_m_s, pb.velocity_m_s, 1e-9, "velocity");
        assert_rel(rb.reynolds, pb.reynolds, 1e-9, "reynolds");
        assert_rel(rb.friction_factor, pb.friction_factor, 1e-9, "friction");
        assert_rel(rb.pressure_drop_pa, pb.pressure_drop_pa, 1e-9, "drop");
    }
    for (rn, pn) in rs_sol.nodes.iter().zip(py_sol.nodes.iter()) {
        assert_eq!(rn.id, pn.id);
        assert_rel(rn.pressure_pa, pn.pressure_pa, 1e-9, "pressure");
    }
}

fn assert_heat_parity(rs_heat: Option<&HeatSolution>, py_heat: Option<&HeatSolution>) {
    assert_eq!(rs_heat.is_some(), py_heat.is_some());
    if let (Some(rh), Some(ph)) = (rs_heat, py_heat) {
        assert_eq!(rh.branches.len(), ph.branches.len());
        for (rb, pb) in rh.branches.iter().zip(ph.branches.iter()) {
            assert_eq!(rb.id, pb.id);
            assert_eq!(rb.correlation, pb.correlation);
            assert_rel(rb.nusselt, pb.nusselt, 1e-9, "Nu");
            assert_rel(rb.h_w_m2k, pb.h_w_m2k, 1e-9, "h");
            assert_rel(rb.outlet_temperature_c, pb.outlet_temperature_c, 1e-9, "To");
            assert_rel(rb.wall_temperature_c, pb.wall_temperature_c, 1e-9, "Tw");
        }
        assert_eq!(rh.sinks.len(), ph.sinks.len());
        for (rs, ps) in rh.sinks.iter().zip(ph.sinks.iter()) {
            assert_eq!(rs.id, ps.id);
            assert_eq!(rs.air, ps.air);
            assert_rel(rs.channel_reynolds, ps.channel_reynolds, 1e-9, "Re*");
            assert_rel(rs.fin_efficiency, ps.fin_efficiency, 1e-9, "eta_f");
            assert_rel(rs.resistance_k_w, ps.resistance_k_w, 1e-9, "R");
            assert_rel(rs.base_temperature_c, ps.base_temperature_c, 1e-9, "Tb");
        }
    }
}

#[test]
fn flow_and_heat_models_match_golden() {
    let blocks = [
        include_str!("data/flow.json"),
        include_str!("data/heat.json"),
    ];
    let golden: Vec<Golden> = serde_json::from_str(include_str!("data/guide_models.json"))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(blocks.len(), golden.len());
    for (block, expected) in blocks.iter().zip(golden.iter()) {
        let net: Network = serde_json::from_str(block).unwrap_or_else(|e| panic!("{e}"));
        let case = net.flow_cases.first().unwrap_or_else(|| panic!("a case"));
        let solution = solve(&net, &case.id).unwrap_or_else(|e| panic!("{e}"));
        assert_flow_parity(&solution, &expected.solution);
        let warm = heat(&net, &solution).unwrap_or_else(|e| panic!("{e}"));
        assert_heat_parity(warm.as_ref(), expected.heat.as_ref());
        let checks: BTreeMap<String, bool> = judge(case, &solution, warm.as_ref(), "model")
            .findings
            .into_iter()
            .map(|finding| (finding.check, finding.pass))
            .collect();
        assert_eq!(checks, expected.checks);
    }
}
