use crate::units::Dims;

use crate::physics::error::PhysicsError;
use crate::physics::sparse::{CsrMatrix, LinearSolveReport, pcg_solve, solve_dense};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PortPair {
    pub effort: Dims,
    pub flow: Dims,
}

impl PortPair {
    pub fn new(effort: Dims, flow: Dims) -> Result<Self, PhysicsError> {
        let pair = Self { effort, flow };
        if !pair.is_power_conjugate() {
            return Err(PhysicsError::NonConjugatePortPair);
        }
        Ok(pair)
    }

    #[must_use]
    pub const fn is_power_conjugate(self) -> bool {
        let Some(prod) = self.effort.checked_mul(self.flow) else {
            return false;
        };
        let [a0, a1, a2, a3, a4, a5, a6, a7] = prod.0;
        let [b0, b1, b2, b3, b4, b5, b6, b7] = Dims::POWER.0;
        a0 == b0 && a1 == b1 && a2 == b2 && a3 == b3 && a4 == b4 && a5 == b5 && a6 == b6 && a7 == b7
    }

    #[must_use]
    pub const fn electrical() -> Self {
        Self {
            effort: Dims::VOLTAGE,
            flow: Dims::CURRENT,
        }
    }

    #[must_use]
    pub const fn thermal() -> Self {
        Self {
            effort: Dims::TEMPERATURE,
            flow: Dims([12, 6, -18, 0, -6, 0, 0, 0]),
        }
    }

    #[must_use]
    pub const fn hydraulic_volume() -> Self {
        Self {
            effort: Dims::PRESSURE,
            flow: Dims([18, 0, -6, 0, 0, 0, 0, 0]),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NetworkBranch {
    pub n0: usize,
    pub n1: usize,
    pub conductance: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DirichletNode {
    pub node: usize,
    pub effort: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlowSource {
    pub node: usize,
    pub flow: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConservationNetwork {
    pub n_nodes: usize,
    pub port_pair: PortPair,
    pub branches: Vec<NetworkBranch>,
    pub fixed_nodes: Vec<DirichletNode>,
    pub flow_sources: Vec<FlowSource>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NetworkSolution {
    pub efforts: Vec<f64>,
    pub branch_flows: Vec<f64>,
    pub node_residuals: Vec<f64>,
    pub max_conservation_error: f64,
    pub solve_report: LinearSolveReport,
}

pub fn solve_network(
    net: &ConservationNetwork,
    tol: f64,
    max_iter: usize,
) -> Result<NetworkSolution, PhysicsError> {
    if net.n_nodes == 0 {
        return Err(PhysicsError::EmptyModel { context: "conservation network" });
    }
    if !net.port_pair.is_power_conjugate() {
        return Err(PhysicsError::NonConjugatePortPair);
    }
    if !tol.is_finite() || tol <= 0.0 {
        return Err(PhysicsError::InvalidParameter { name: "tol", value: tol });
    }
    if max_iter == 0 {
        return Err(PhysicsError::InvalidParameter { name: "max_iter", value: 0.0 });
    }

    let mut is_fixed = vec![false; net.n_nodes];
    let mut fixed_val = vec![0.0; net.n_nodes];
    for bc in &net.fixed_nodes {
        if bc.node >= net.n_nodes {
            return Err(PhysicsError::IndexOutOfBounds {
                index: bc.node,
                size: net.n_nodes,
            });
        }
        if !bc.effort.is_finite() {
            return Err(PhysicsError::NonFiniteValue { context: "dirichlet effort" });
        }
        if let Some(flag) = is_fixed.get_mut(bc.node) {
            *flag = true;
        }
        if let Some(val) = fixed_val.get_mut(bc.node) {
            *val = bc.effort;
        }
    }

    let mut free_map: Vec<Option<usize>> = vec![None; net.n_nodes];
    let mut free_nodes = Vec::new();
    for (node, &fixed) in is_fixed.iter().enumerate() {
        if !fixed {
            if let Some(slot) = free_map.get_mut(node) {
                *slot = Some(free_nodes.len());
            }
            free_nodes.push(node);
        }
    }
    let n_free = free_nodes.len();

    let mut injected = vec![0.0; net.n_nodes];
    for src in &net.flow_sources {
        if src.node >= net.n_nodes {
            return Err(PhysicsError::IndexOutOfBounds {
                index: src.node,
                size: net.n_nodes,
            });
        }
        if !src.flow.is_finite() {
            return Err(PhysicsError::NonFiniteValue { context: "flow source" });
        }
        if let Some(slot) = injected.get_mut(src.node) {
            *slot += src.flow;
        }
    }

    let mut triplets = Vec::new();
    let mut rhs = vec![0.0; n_free];
    for (f_idx, &node) in free_nodes.iter().enumerate() {
        if let (Some(r), Some(&inj)) = (rhs.get_mut(f_idx), injected.get(node)) {
            *r = inj;
        }
    }

    for branch in &net.branches {
        if branch.n0 >= net.n_nodes {
            return Err(PhysicsError::IndexOutOfBounds {
                index: branch.n0,
                size: net.n_nodes,
            });
        }
        if branch.n1 >= net.n_nodes {
            return Err(PhysicsError::IndexOutOfBounds {
                index: branch.n1,
                size: net.n_nodes,
            });
        }
        if !branch.conductance.is_finite() || branch.conductance <= 0.0 {
            return Err(PhysicsError::InvalidParameter {
                name: "conductance",
                value: branch.conductance,
            });
        }
        let g = branch.conductance;
        let m0 = free_map.get(branch.n0).copied().flatten();
        let m1 = free_map.get(branch.n1).copied().flatten();
        match (m0, m1) {
            (Some(i), Some(j)) => {
                triplets.push((i, i, g));
                triplets.push((j, j, g));
                triplets.push((i, j, -g));
                triplets.push((j, i, -g));
            }
            (Some(i), None) => {
                let e1 = fixed_val.get(branch.n1).copied().unwrap_or(0.0);
                triplets.push((i, i, g));
                if let Some(r) = rhs.get_mut(i) {
                    *r += g * e1;
                }
            }
            (None, Some(j)) => {
                let e0 = fixed_val.get(branch.n0).copied().unwrap_or(0.0);
                triplets.push((j, j, g));
                if let Some(r) = rhs.get_mut(j) {
                    *r += g * e0;
                }
            }
            (None, None) => {}
        }
    }

    let csr = CsrMatrix::from_triplets(n_free, n_free, &triplets)?;
    let solve_report = if n_free <= 128 {
        let dense = csr.to_dense()?;
        solve_dense(n_free, &dense, &rhs, 1e-13)?
    } else {
        pcg_solve(&csr, &rhs, tol, max_iter)?
    };

    let mut efforts = fixed_val;
    for (f_idx, &node) in free_nodes.iter().enumerate() {
        if let (Some(slot), Some(&val)) = (efforts.get_mut(node), solve_report.solution.get(f_idx)) {
            *slot = val;
        }
    }

    let mut branch_flows = Vec::with_capacity(net.branches.len());
    let mut net_flow = injected;
    for branch in &net.branches {
        let e0 = efforts.get(branch.n0).copied().unwrap_or(0.0);
        let e1 = efforts.get(branch.n1).copied().unwrap_or(0.0);
        let flow = branch.conductance * (e0 - e1);
        branch_flows.push(flow);
        if let Some(n0) = net_flow.get_mut(branch.n0) {
            *n0 -= flow;
        }
        if let Some(n1) = net_flow.get_mut(branch.n1) {
            *n1 += flow;
        }
    }

    let mut max_conservation_error = 0.0_f64;
    let mut node_residuals = vec![0.0; net.n_nodes];
    for &node in &free_nodes {
        let res = net_flow.get(node).copied().unwrap_or(0.0);
        if let Some(slot) = node_residuals.get_mut(node) {
            *slot = res;
        }
        let abs_res = res.abs();
        if abs_res > max_conservation_error {
            max_conservation_error = abs_res;
        }
    }

    Ok(NetworkSolution {
        efforts,
        branch_flows,
        node_residuals,
        max_conservation_error,
        solve_report,
    })
}
