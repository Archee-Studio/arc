use std::collections::BTreeMap;
use std::f64::consts::PI;

use crate::error::CfdError;
use crate::network::{
    BranchResult, F_LAM_2300, LAMINAR_RE, MAX_ITERATIONS, Network, NetworkSolution, NodeResult,
    PIVOT_FLOOR, SWAMEE_JAIN_NUM, TOLERANCE, TURBULENT_RE, is_zero, minor_k, regime, swamee_jain,
};

mod linear;
mod order;
mod sparse;

use linear::{check_reachable, solve_step_schur};
use sparse::SparseLdl;

const START_VELOCITY_M_S: f64 = 1.0;
const MIN_STEP: f64 = 1.0 / 1024.0;
const DERIVATIVE_STEP: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolveOptions {
    pub tolerance: f64,
    pub max_iterations: usize,
}

impl Default for SolveOptions {
    fn default() -> Self {
        Self {
            tolerance: TOLERANCE,
            max_iterations: MAX_ITERATIONS,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum NodeSlot {
    Fixed(f64),
    Free(usize),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct CompiledBranch {
    pub(super) from: NodeSlot,
    pub(super) to: NodeSlot,
    pub(super) l_over_d: f64,
    pub(super) eps_div_37: f64,
    pub(super) trans_slope: f64,
    pub(super) minor_k: f64,
    pub(super) inv_rho_area: f64,
    pub(super) re_coeff: f64,
    pub(super) dyn_coeff: f64,
}

impl CompiledBranch {
    fn friction_fast(self, reynolds: f64) -> f64 {
        if reynolds < LAMINAR_RE {
            return 64.0 / reynolds;
        }
        if reynolds > TURBULENT_RE {
            let ln_u = (self.eps_div_37 + 5.74 / reynolds.powf(0.9)).ln();
            return SWAMEE_JAIN_NUM / (ln_u * ln_u);
        }
        F_LAM_2300 + (reynolds - LAMINAR_RE) * self.trans_slope
    }

    pub(super) fn state(self, mass_flow: f64) -> (f64, f64, f64, f64) {
        let velocity = mass_flow * self.inv_rho_area;
        if is_zero(velocity) {
            return (0.0, 0.0, 0.0, 0.0);
        }
        let abs_v = velocity.abs();
        let reynolds = self.re_coeff * abs_v;
        let factor = self.friction_fast(reynolds);
        let loss = factor * self.l_over_d + self.minor_k;
        let drop = loss * self.dyn_coeff * velocity * abs_v;
        (velocity, reynolds, factor, drop)
    }

    fn drop_pa(self, mass_flow: f64) -> f64 {
        let velocity = mass_flow * self.inv_rho_area;
        if is_zero(velocity) {
            return 0.0;
        }
        let abs_v = velocity.abs();
        let reynolds = self.re_coeff * abs_v;
        let factor = self.friction_fast(reynolds);
        (factor * self.l_over_d + self.minor_k) * self.dyn_coeff * velocity * abs_v
    }

    fn drop_and_slope(self, mass_flow: f64, scale: f64) -> (f64, f64) {
        let velocity = mass_flow * self.inv_rho_area;
        if is_zero(velocity) {
            let step = DERIVATIVE_STEP * scale;
            return (0.0, self.drop_pa(step) / step);
        }
        let abs_v = velocity.abs();
        let reynolds = self.re_coeff * abs_v;
        let (factor, eff_term) = if reynolds < LAMINAR_RE {
            let f = 64.0 / reynolds;
            (f, f * self.l_over_d + 2.0 * self.minor_k)
        } else if reynolds > TURBULENT_RE {
            let t = 5.74 / reynolds.powf(0.9);
            let u = self.eps_div_37 + t;
            let ln_u = u.ln();
            let f = SWAMEE_JAIN_NUM / (ln_u * ln_u);
            let re_df = 1.8 * f * t / (u * ln_u);
            (f, (2.0 * f + re_df) * self.l_over_d + 2.0 * self.minor_k)
        } else {
            let f = F_LAM_2300 + (reynolds - LAMINAR_RE) * self.trans_slope;
            let re_df = reynolds * self.trans_slope;
            (f, (2.0 * f + re_df) * self.l_over_d + 2.0 * self.minor_k)
        };
        let loss = factor * self.l_over_d + self.minor_k;
        let dyn_abs = self.dyn_coeff * abs_v;
        (
            loss * dyn_abs * velocity,
            self.inv_rho_area * dyn_abs * eff_term,
        )
    }

    fn slope(self, mass_flow: f64, scale: f64) -> f64 {
        self.drop_and_slope(mass_flow, scale).1
    }
}

pub(super) struct Scratch {
    pub(super) flows: Vec<f64>,
    pub(super) pressures: Vec<f64>,
    pub(super) current: Vec<f64>,
    pub(super) drops: Vec<f64>,
    pub(super) trial_m: Vec<f64>,
    pub(super) trial_p: Vec<f64>,
    pub(super) trial_r: Vec<f64>,
    pub(super) trial_drops: Vec<f64>,
    pub(super) slopes: Vec<f64>,
    pub(super) step_m: Vec<f64>,
    pub(super) step_p: Vec<f64>,
}

impl Scratch {
    fn new(branch_count: usize, free_count: usize) -> Self {
        let unknowns = branch_count + free_count;
        Self {
            flows: vec![0.0; branch_count],
            pressures: vec![0.0; free_count],
            current: vec![0.0; unknowns],
            drops: vec![0.0; branch_count],
            trial_m: vec![0.0; branch_count],
            trial_p: vec![0.0; free_count],
            trial_r: vec![0.0; unknowns],
            trial_drops: vec![0.0; branch_count],
            slopes: vec![0.0; branch_count],
            step_m: vec![0.0; branch_count],
            step_p: vec![0.0; free_count],
        }
    }
}

fn slot_pressure(slot: NodeSlot, free_pressures: &[f64]) -> f64 {
    match slot {
        NodeSlot::Fixed(p) => p,
        NodeSlot::Free(idx) => free_pressures.get(idx).copied().unwrap_or(0.0),
    }
}

fn finish_node_balance(
    branches: &[CompiledBranch],
    supply_free: &[f64],
    flows: &[f64],
    balance: &mut [f64],
) {
    balance.copy_from_slice(supply_free);
    for (idx, branch) in branches.iter().enumerate() {
        let flow = flows.get(idx).copied().unwrap_or(0.0);
        if let NodeSlot::Free(to) = branch.to
            && let Some(cell) = balance.get_mut(to)
        {
            *cell += flow;
        }
        if let NodeSlot::Free(from) = branch.from
            && let Some(cell) = balance.get_mut(from)
        {
            *cell -= flow;
        }
    }
}

fn eval_residuals(
    branches: &[CompiledBranch],
    supply_free: &[f64],
    flows: &[f64],
    pressures: &[f64],
    out_r: &mut [f64],
    out_drops: &mut [f64],
) {
    let count = branches.len();
    for (idx, branch) in branches.iter().enumerate() {
        let flow = flows.get(idx).copied().unwrap_or(0.0);
        let drop = branch.drop_pa(flow);
        if let Some(slot) = out_drops.get_mut(idx) {
            *slot = drop;
        }
        let p_from = slot_pressure(branch.from, pressures);
        let p_to = slot_pressure(branch.to, pressures);
        if let Some(res) = out_r.get_mut(idx) {
            *res = p_from - p_to - drop;
        }
    }
    if let Some(balance) = out_r.get_mut(count..) {
        finish_node_balance(branches, supply_free, flows, balance);
    }
}

fn eval_residuals_and_slopes(
    branches: &[CompiledBranch],
    supply_free: &[f64],
    scale: f64,
    scratch: &mut Scratch,
) {
    let count = branches.len();
    for (idx, branch) in branches.iter().enumerate() {
        let flow = scratch.flows.get(idx).copied().unwrap_or(0.0);
        let (drop, slope) = branch.drop_and_slope(flow, scale);
        if let Some(slot) = scratch.drops.get_mut(idx) {
            *slot = drop;
        }
        if let Some(slot) = scratch.slopes.get_mut(idx) {
            *slot = slope;
        }
        let p_from = slot_pressure(branch.from, &scratch.pressures);
        let p_to = slot_pressure(branch.to, &scratch.pressures);
        if let Some(res) = scratch.current.get_mut(idx) {
            *res = p_from - p_to - drop;
        }
    }
    if let Some(balance) = scratch.current.get_mut(count..) {
        finish_node_balance(branches, supply_free, &scratch.flows, balance);
    }
}

fn residual_norm(
    values: &[f64],
    ref_flows: &[f64],
    ref_drops: &[f64],
    count: usize,
    supplied: f64,
    fixed_spread: f64,
) -> f64 {
    let max_flow = ref_flows
        .iter()
        .map(|value| value.abs())
        .fold(0.0_f64, f64::max);
    let flow_ref = supplied.max(max_flow).max(PIVOT_FLOOR);
    let max_drop = ref_drops
        .iter()
        .map(|value| value.abs())
        .fold(0.0_f64, f64::max);
    let drop_ref = fixed_spread.max(max_drop).max(PIVOT_FLOOR);
    let head_norm = values.get(..count).map_or(0.0, |slice| {
        slice
            .iter()
            .map(|value| value.abs() / drop_ref)
            .fold(0.0_f64, f64::max)
    });
    let flow_norm = values.get(count..).map_or(0.0, |slice| {
        slice
            .iter()
            .map(|value| value.abs() / flow_ref)
            .fold(0.0_f64, f64::max)
    });
    head_norm.max(flow_norm)
}

pub fn solve(network: &Network, case_id: &str) -> Result<NetworkSolution, CfdError> {
    solve_with_options(network, case_id, SolveOptions::default())
}

pub fn solve_with_options(
    network: &Network,
    case_id: &str,
    options: SolveOptions,
) -> Result<NetworkSolution, CfdError> {
    network.validate()?;
    if !options.tolerance.is_finite() || options.tolerance <= 0.0 {
        return Err(CfdError::Validation(
            "tolerance must be finite and positive".to_owned(),
        ));
    }
    if options.max_iterations == 0 {
        return Err(CfdError::Validation(
            "max_iterations must be at least 1".to_owned(),
        ));
    }
    let case = network.case(case_id)?;
    let fluid = &network.fluid;
    let node_count = network.nodes.len();
    let mut node_index = BTreeMap::new();
    for (idx, node) in network.nodes.iter().enumerate() {
        node_index.insert(node.id.as_str(), idx);
    }
    let mut fixed_indices = Vec::with_capacity(case.pressures.len());
    let mut fixed_values = vec![None; node_count];
    let mut fixed_sum = 0.0;
    let mut fixed_min = f64::INFINITY;
    let mut fixed_max = f64::NEG_INFINITY;
    for pressure in &case.pressures {
        if let Some(&idx) = node_index.get(pressure.node.as_str()) {
            fixed_indices.push(idx);
            if let Some(slot) = fixed_values.get_mut(idx) {
                *slot = Some(pressure.pressure_pa);
            }
        }
        fixed_sum += pressure.pressure_pa;
        fixed_min = fixed_min.min(pressure.pressure_pa);
        fixed_max = fixed_max.max(pressure.pressure_pa);
    }
    check_reachable(network, &node_index, &fixed_indices)?;
    let mut node_supply = vec![0.0; node_count];
    let mut supplied_abs = 0.0;
    for flow in &case.flows {
        if let Some(&idx) = node_index.get(flow.node.as_str())
            && let Some(slot) = node_supply.get_mut(idx)
        {
            *slot = flow.flow_kg_s;
        }
        supplied_abs += flow.flow_kg_s.abs();
    }
    let supplied = supplied_abs / 2.0;
    let fixed_spread = fixed_max - fixed_min;
    let mut slots = Vec::with_capacity(node_count);
    let mut supply_free = Vec::new();
    for idx in 0..node_count {
        if let Some(Some(p)) = fixed_values.get(idx).copied() {
            slots.push(NodeSlot::Fixed(p));
        } else {
            let free_idx = supply_free.len();
            slots.push(NodeSlot::Free(free_idx));
            supply_free.push(node_supply.get(idx).copied().unwrap_or(0.0));
        }
    }
    let free_count = supply_free.len();
    let branch_count = network.branches.len();
    let mut compiled = Vec::with_capacity(branch_count);
    let mut scratch = Scratch::new(branch_count, free_count);
    for (idx, branch) in network.branches.iter().enumerate() {
        let from_idx = node_index
            .get(branch.from_node.as_str())
            .copied()
            .unwrap_or(0);
        let to_idx = node_index
            .get(branch.to_node.as_str())
            .copied()
            .unwrap_or(0);
        let area = PI * branch.diameter_m * branch.diameter_m / 4.0;
        let k = minor_k(branch)?;
        let rel_roughness = branch.roughness_m / branch.diameter_m;
        let f_turb_4000 = swamee_jain(TURBULENT_RE, rel_roughness);
        compiled.push(CompiledBranch {
            from: slots.get(from_idx).copied().unwrap_or(NodeSlot::Fixed(0.0)),
            to: slots.get(to_idx).copied().unwrap_or(NodeSlot::Fixed(0.0)),
            l_over_d: branch.length_m / branch.diameter_m,
            eps_div_37: rel_roughness / 3.7,
            trans_slope: (f_turb_4000 - F_LAM_2300) / (TURBULENT_RE - LAMINAR_RE),
            minor_k: k,
            inv_rho_area: 1.0 / (fluid.density_kg_m3 * area),
            re_coeff: fluid.density_kg_m3 * branch.diameter_m / fluid.viscosity_pa_s,
            dyn_coeff: 0.5 * fluid.density_kg_m3,
        });
        if let Some(flow) = scratch.flows.get_mut(idx) {
            *flow = if is_zero(fixed_spread) && is_zero(supplied) {
                0.0
            } else {
                fluid.density_kg_m3 * area * START_VELOCITY_M_S
            };
        }
    }
    let fixed_len = u32::try_from(case.pressures.len()).map_or(1.0, f64::from);
    scratch.pressures.fill(fixed_sum / fixed_len);
    let init_max_flow = scratch
        .flows
        .iter()
        .map(|value| value.abs())
        .fold(0.0_f64, f64::max);
    eval_residuals_and_slopes(
        &compiled,
        &supply_free,
        supplied.max(init_max_flow),
        &mut scratch,
    );
    let mut norm = residual_norm(
        &scratch.current,
        &scratch.flows,
        &scratch.drops,
        branch_count,
        supplied,
        fixed_spread,
    );
    let mut ldl = SparseLdl::build(free_count, &compiled);
    let mut iterations = 0usize;
    while norm > options.tolerance {
        if iterations >= options.max_iterations {
            return Err(CfdError::Unconverged {
                iterations,
                residual: norm,
            });
        }
        iterations += 1;
        solve_step_schur(&compiled, free_count, &mut ldl, &mut scratch)?;
        let mut damping = 1.0;
        loop {
            for idx in 0..branch_count {
                let m = scratch.flows.get(idx).copied().unwrap_or(0.0);
                let dm = scratch.step_m.get(idx).copied().unwrap_or(0.0);
                if let Some(cell) = scratch.trial_m.get_mut(idx) {
                    *cell = m + damping * dm;
                }
            }
            for idx in 0..free_count {
                let p = scratch.pressures.get(idx).copied().unwrap_or(0.0);
                let dp = scratch.step_p.get(idx).copied().unwrap_or(0.0);
                if let Some(cell) = scratch.trial_p.get_mut(idx) {
                    *cell = p + damping * dp;
                }
            }
            eval_residuals(
                &compiled,
                &supply_free,
                &scratch.trial_m,
                &scratch.trial_p,
                &mut scratch.trial_r,
                &mut scratch.trial_drops,
            );
            let trial_norm = residual_norm(
                &scratch.trial_r,
                &scratch.flows,
                &scratch.drops,
                branch_count,
                supplied,
                fixed_spread,
            );
            if (trial_norm.is_finite() && trial_norm < norm) || damping <= MIN_STEP {
                break;
            }
            damping *= 0.5;
        }
        std::mem::swap(&mut scratch.flows, &mut scratch.trial_m);
        std::mem::swap(&mut scratch.pressures, &mut scratch.trial_p);
        std::mem::swap(&mut scratch.current, &mut scratch.trial_r);
        std::mem::swap(&mut scratch.drops, &mut scratch.trial_drops);
        norm = residual_norm(
            &scratch.current,
            &scratch.flows,
            &scratch.drops,
            branch_count,
            supplied,
            fixed_spread,
        );
        if !norm.is_finite() {
            return Err(CfdError::Unconverged {
                iterations,
                residual: norm,
            });
        }
        if norm > options.tolerance {
            let max_flow = scratch
                .flows
                .iter()
                .map(|value| value.abs())
                .fold(0.0_f64, f64::max);
            let scale = supplied.max(max_flow);
            for (idx, branch) in compiled.iter().enumerate() {
                let flow = scratch.flows.get(idx).copied().unwrap_or(0.0);
                if let Some(slot) = scratch.slopes.get_mut(idx) {
                    *slot = branch.slope(flow, scale);
                }
            }
        }
    }
    if !norm.is_finite() {
        return Err(CfdError::Unconverged {
            iterations,
            residual: norm,
        });
    }
    let max_flow = scratch
        .flows
        .iter()
        .map(|value| value.abs())
        .fold(0.0_f64, f64::max);
    let throughput = supplied.max(max_flow).max(PIVOT_FLOOR);
    let balance = scratch.current.get(branch_count..).map_or(0.0, |slice| {
        slice
            .iter()
            .map(|value| value.abs())
            .fold(0.0_f64, f64::max)
    }) / throughput;
    let mut branches = Vec::with_capacity(branch_count);
    for (idx, (branch, item)) in network.branches.iter().zip(compiled.iter()).enumerate() {
        let flow = scratch.flows.get(idx).copied().unwrap_or(0.0);
        let (velocity, reynolds, factor, drop) = item.state(flow);
        branches.push(BranchResult {
            id: branch.id.clone(),
            mass_flow_kg_s: flow,
            velocity_m_s: velocity,
            reynolds,
            friction_factor: factor,
            regime: regime(reynolds),
            minor_k: item.minor_k,
            pressure_drop_pa: drop,
        });
    }
    let mut nodes = Vec::with_capacity(node_count);
    for (idx, node) in network.nodes.iter().enumerate() {
        let slot = slots.get(idx).copied().unwrap_or(NodeSlot::Fixed(0.0));
        nodes.push(NodeResult {
            id: node.id.clone(),
            pressure_pa: slot_pressure(slot, &scratch.pressures),
        });
    }
    Ok(NetworkSolution {
        case: case.id.clone(),
        branches,
        nodes,
        iterations,
        residual: norm,
        mass_balance: balance,
    })
}
