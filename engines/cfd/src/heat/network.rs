use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::f64::consts::PI;

use crate::error::CfdError;
use crate::network::{
    Branch, BranchResult, FlowCase, Fluid, HeatSink, Network, NetworkSolution, PIVOT_FLOOR, is_zero,
};

use super::{
    AirSource, Boundary, BranchHeat, Correlation, HeatDirection, HeatSolution, Medium,
    NodeTemperature, SinkHeat, convection, plate_fin_nusselt, properties,
};

#[derive(Clone, Copy, Debug)]
struct ThermalMedium {
    density: f64,
    specific_heat: f64,
    viscosity: f64,
    conductivity: f64,
}

impl ThermalMedium {
    fn prandtl(self) -> f64 {
        self.viscosity * self.specific_heat / self.conductivity
    }
}

fn network_medium(fluid: &Fluid) -> Result<ThermalMedium, CfdError> {
    let (Some(conductivity), Some(specific_heat)) =
        (fluid.conductivity_w_mk, fluid.specific_heat_j_kgk)
    else {
        return Err(CfdError::HeatInvalid(
            "heat in the network needs fluid conductivity and specific heat".to_owned(),
        ));
    };
    Ok(ThermalMedium {
        density: fluid.density_kg_m3,
        specific_heat,
        viscosity: fluid.viscosity_pa_s,
        conductivity,
    })
}

fn compute_sink_heat(
    sink: &HeatSink,
    air: ThermalMedium,
    mass_flow: f64,
    inlet_c: f64,
    source: AirSource,
) -> Result<SinkHeat, CfdError> {
    if mass_flow <= 0.0 {
        return Err(CfdError::HeatInvalid(format!(
            "heat sink {} has no air flow through it",
            sink.id
        )));
    }
    let spacing = sink.spacing_m();
    let channels = f64::from(sink.fin_count.saturating_sub(1));
    let velocity = mass_flow / (air.density * channels * spacing * sink.fin_height_m);
    let reynolds = air.density * velocity * spacing / air.viscosity * spacing / sink.base_length_m;
    let nusselt = plate_fin_nusselt(reynolds, air.prandtl())?;
    let h = nusselt * air.conductivity / spacing;
    let corrected = sink.fin_height_m + sink.fin_thickness_m / 2.0;
    let mlc = (2.0 * h / (sink.conductivity_w_mk * sink.fin_thickness_m)).sqrt() * corrected;
    let fin_eff = if mlc.is_nan() {
        return Err(CfdError::HeatInvalid(format!(
            "heat sink {} has a non-finite fin parameter",
            sink.id
        )));
    } else if mlc.is_infinite() && mlc.is_sign_positive() {
        0.0
    } else if mlc <= 0.0 {
        1.0
    } else {
        mlc.tanh() / mlc
    };
    let fin_area = 2.0 * corrected * sink.base_length_m;
    let fin_count = f64::from(sink.fin_count);
    let base_area = (sink.base_width_m - fin_count * sink.fin_thickness_m) * sink.base_length_m;
    let total = fin_count * fin_area + base_area;
    let surface_eff = 1.0 - fin_count * fin_area / total * (1.0 - fin_eff);
    let resistance = 1.0 / (surface_eff * h * total);
    let rise = sink.heat_load_w / (mass_flow * air.specific_heat);
    Ok(SinkHeat {
        id: sink.id.clone(),
        heat_w: sink.heat_load_w,
        mass_flow_kg_s: mass_flow,
        channel_velocity_m_s: velocity,
        channel_reynolds: reynolds,
        nusselt,
        h_w_m2k: h,
        fin_efficiency: fin_eff,
        surface_efficiency: surface_eff,
        resistance_k_w: resistance,
        inlet_temperature_c: inlet_c,
        outlet_temperature_c: inlet_c + rise,
        base_temperature_c: inlet_c + rise / 2.0 + sink.heat_load_w * resistance,
        air: source,
    })
}

pub fn free_sink(sink: &HeatSink, case: &FlowCase) -> Result<SinkHeat, CfdError> {
    let (Some(ambient), Some(velocity)) = (case.ambient_temperature_c, sink.approach_velocity_m_s)
    else {
        return Err(CfdError::HeatInvalid(format!(
            "heat sink {} needs an approach velocity and an ambient",
            sink.id
        )));
    };
    let point = properties(Medium::Air, ambient)?;
    let air = ThermalMedium {
        density: point.density_kg_m3,
        specific_heat: point.specific_heat_j_kgk,
        viscosity: point.viscosity_pa_s,
        conductivity: point.conductivity_w_mk,
    };
    let mass_flow = air.density * velocity * sink.base_width_m * sink.fin_height_m;
    compute_sink_heat(sink, air, mass_flow, ambient, AirSource::Table)
}

pub fn branch_heat(
    branch: &Branch,
    result: &BranchResult,
    fluid: &Fluid,
    inlet_c: f64,
) -> Result<BranchHeat, CfdError> {
    let Some(wall) = branch.heat else {
        return Err(CfdError::HeatInvalid(format!(
            "branch {} has no wall heat",
            branch.id
        )));
    };
    let props = network_medium(fluid)?;
    let mass_flow = result.mass_flow_kg_s.abs();
    if is_zero(mass_flow) {
        if wall.heat_w.is_some_and(|q| !is_zero(q)) {
            return Err(CfdError::HeatInvalid(format!(
                "branch {} takes heat but carries no flow",
                branch.id
            )));
        }
        let held = wall.wall_temperature_c.unwrap_or(inlet_c);
        return Ok(BranchHeat {
            id: branch.id.clone(),
            heat_w: 0.0,
            inlet_temperature_c: inlet_c,
            outlet_temperature_c: inlet_c,
            wall_temperature_c: held,
            nusselt: 0.0,
            h_w_m2k: 0.0,
            correlation: Correlation::Laminar,
        });
    }
    let capacity = mass_flow * props.specific_heat;
    let area = PI * branch.diameter_m * branch.length_m;
    let roughness = branch.roughness_m / branch.diameter_m;
    let (heat_w, outlet_c, wall_c, found, h) = match wall.wall_temperature_c {
        None => {
            let heat_w = wall.heat_w.unwrap_or(0.0);
            let dir = if heat_w >= 0.0 {
                HeatDirection::Heating
            } else {
                HeatDirection::Cooling
            };
            let found = convection(
                result.reynolds,
                props.prandtl(),
                roughness,
                Boundary::Flux,
                dir,
            )?;
            let h = found.nusselt * props.conductivity / branch.diameter_m;
            let outlet = inlet_c + heat_w / capacity;
            let film = heat_w / (h * area);
            let hottest = if heat_w >= 0.0 {
                inlet_c.max(outlet) + film
            } else {
                (inlet_c + film).max(outlet + film)
            };
            (heat_w, outlet, hottest, found, h)
        }
        Some(held) => {
            let dir = if held >= inlet_c {
                HeatDirection::Heating
            } else {
                HeatDirection::Cooling
            };
            let found = convection(
                result.reynolds,
                props.prandtl(),
                roughness,
                Boundary::Wall,
                dir,
            )?;
            let h = found.nusselt * props.conductivity / branch.diameter_m;
            let outlet = held - (held - inlet_c) * (-h * area / capacity).exp();
            let heat_w = capacity * (outlet - inlet_c);
            (heat_w, outlet, held, found, h)
        }
    };
    Ok(BranchHeat {
        id: branch.id.clone(),
        heat_w,
        inlet_temperature_c: inlet_c,
        outlet_temperature_c: outlet_c,
        wall_temperature_c: wall_c,
        nusselt: found.nusselt,
        h_w_m2k: h,
        correlation: found.correlation,
    })
}

struct DuctedGraph {
    into_sum: Vec<f64>,
    out_sum: Vec<f64>,
    out_offsets: Vec<usize>,
    out_edges: Vec<(usize, usize)>,
}

fn build_ducted_graph(
    network: &Network,
    node_index: &HashMap<&str, usize>,
    branch_results: &HashMap<&str, &BranchResult>,
) -> DuctedGraph {
    let n_nodes = network.nodes.len();
    let mut into_sum = vec![0.0; n_nodes];
    let mut out_sum = vec![0.0; n_nodes];
    let mut out_degree = vec![0usize; n_nodes];
    let mut moving_ends: Vec<(usize, usize, usize)> = Vec::with_capacity(network.branches.len());
    for (b_idx, branch) in network.branches.iter().enumerate() {
        let Some(res) = branch_results.get(branch.id.as_str()) else {
            continue;
        };
        if is_zero(res.mass_flow_kg_s) {
            continue;
        }
        let from_idx = node_index
            .get(branch.from_node.as_str())
            .copied()
            .unwrap_or(0);
        let to_idx = node_index
            .get(branch.to_node.as_str())
            .copied()
            .unwrap_or(0);
        let (start, end) = if res.mass_flow_kg_s >= 0.0 {
            (from_idx, to_idx)
        } else {
            (to_idx, from_idx)
        };
        let flow = res.mass_flow_kg_s.abs();
        if let Some(slot) = out_sum.get_mut(start) {
            *slot += flow;
        }
        if let Some(slot) = into_sum.get_mut(end) {
            *slot += flow;
        }
        if let Some(deg) = out_degree.get_mut(start) {
            *deg += 1;
        }
        moving_ends.push((b_idx, start, end));
    }
    let mut out_offsets = vec![0usize; n_nodes + 1];
    for idx in 0..n_nodes {
        let prev = out_offsets.get(idx).copied().unwrap_or(0);
        let deg = out_degree.get(idx).copied().unwrap_or(0);
        if let Some(next) = out_offsets.get_mut(idx + 1) {
            *next = prev + deg;
        }
    }
    let total_moving = out_offsets.get(n_nodes).copied().unwrap_or(0);
    let mut out_edges = vec![(0usize, 0usize); total_moving];
    let mut cursor = out_offsets
        .get(..n_nodes)
        .map_or_else(Vec::new, <[usize]>::to_vec);
    for (b_idx, start, end) in moving_ends {
        if let Some(pos) = cursor.get_mut(start) {
            if let Some(slot) = out_edges.get_mut(*pos) {
                *slot = (b_idx, end);
            }
            *pos += 1;
        }
    }
    DuctedGraph {
        into_sum,
        out_sum,
        out_offsets,
        out_edges,
    }
}

#[derive(Clone, Copy)]
struct ReadyNode {
    pressure: f64,
    node: usize,
}

impl PartialEq for ReadyNode {
    fn eq(&self, other: &Self) -> bool {
        self.node == other.node && self.pressure.to_bits() == other.pressure.to_bits()
    }
}

impl Eq for ReadyNode {}

impl Ord for ReadyNode {
    fn cmp(&self, other: &Self) -> Ordering {
        self.pressure
            .total_cmp(&other.pressure)
            .then_with(|| other.node.cmp(&self.node))
    }
}

impl PartialOrd for ReadyNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn advection_order(graph: &DuctedGraph, node_pressure: &[f64]) -> Vec<usize> {
    let n_nodes = node_pressure.len();
    let mut in_degree = vec![0usize; n_nodes];
    for &(_, end_node) in &graph.out_edges {
        if let Some(slot) = in_degree.get_mut(end_node) {
            *slot += 1;
        }
    }
    let mut ready = BinaryHeap::new();
    for (idx, &deg) in in_degree.iter().enumerate() {
        if deg == 0 {
            let pressure = node_pressure.get(idx).copied().unwrap_or(0.0);
            ready.push(ReadyNode {
                pressure,
                node: idx,
            });
        }
    }
    let mut placed = vec![false; n_nodes];
    let mut order = Vec::with_capacity(n_nodes);
    while let Some(item) = ready.pop() {
        if let Some(flag) = placed.get_mut(item.node) {
            *flag = true;
        }
        order.push(item.node);
        let start = graph.out_offsets.get(item.node).copied().unwrap_or(0);
        let end = graph
            .out_offsets
            .get(item.node + 1)
            .copied()
            .unwrap_or(start);
        if let Some(edges) = graph.out_edges.get(start..end) {
            for &(_, next) in edges {
                if let Some(deg) = in_degree.get_mut(next) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        let pressure = node_pressure.get(next).copied().unwrap_or(0.0);
                        ready.push(ReadyNode {
                            pressure,
                            node: next,
                        });
                    }
                }
            }
        }
    }
    if order.len() < n_nodes {
        let mut rest: Vec<usize> = placed
            .iter()
            .enumerate()
            .filter_map(|(idx, &done)| (!done).then_some(idx))
            .collect();
        rest.sort_by(|&a, &b| {
            let pa = node_pressure.get(a).copied().unwrap_or(0.0);
            let pb = node_pressure.get(b).copied().unwrap_or(0.0);
            pb.total_cmp(&pa).then_with(|| a.cmp(&b))
        });
        order.extend(rest);
    }
    order
}

fn solve_ducted(
    network: &Network,
    solution: &NetworkSolution,
    case: &FlowCase,
) -> Result<HeatSolution, CfdError> {
    let Some(inlet) = case.inlet_temperature_c else {
        return Err(CfdError::HeatInvalid(format!(
            "flow case {} needs inlet_temperature_C for its heat",
            case.id
        )));
    };
    let props = network_medium(&network.fluid)?;
    let n_nodes = network.nodes.len();
    let mut node_index = HashMap::with_capacity(n_nodes);
    for (idx, node) in network.nodes.iter().enumerate() {
        node_index.insert(node.id.as_str(), idx);
    }
    let mut node_pressure = vec![0.0; n_nodes];
    for item in &solution.nodes {
        if let Some(&idx) = node_index.get(item.id.as_str())
            && let Some(slot) = node_pressure.get_mut(idx)
        {
            *slot = item.pressure_pa;
        }
    }
    let branch_results: HashMap<&str, &BranchResult> = solution
        .branches
        .iter()
        .map(|item| (item.id.as_str(), item))
        .collect();
    let hosted: HashMap<&str, &HeatSink> = network
        .heat_sinks
        .iter()
        .filter_map(|sink| sink.branch.as_deref().map(|host| (host, sink)))
        .collect();
    let fixed: HashSet<&str> = case.pressures.iter().map(|p| p.node.as_str()).collect();
    let supply: HashMap<&str, f64> = case
        .flows
        .iter()
        .map(|f| (f.node.as_str(), f.flow_kg_s))
        .collect();
    let graph = build_ducted_graph(network, &node_index, &branch_results);
    let order = advection_order(&graph, &node_pressure);
    let mut arriving_mass = vec![0.0; n_nodes];
    let mut arriving_enthalpy = vec![0.0; n_nodes];
    let mut temperature = vec![inlet; n_nodes];
    let mut heated = Vec::new();
    let mut sinks = Vec::new();
    let mut added = 0.0;
    let mut leaving_energy = 0.0;
    for node_idx in order {
        let Some(node) = network.nodes.get(node_idx) else {
            continue;
        };
        let name = node.id.as_str();
        let into = graph.into_sum.get(node_idx).copied().unwrap_or(0.0);
        let out = graph.out_sum.get(node_idx).copied().unwrap_or(0.0);
        let (external_in, external_out) = if fixed.contains(name) {
            ((out - into).max(0.0), (into - out).max(0.0))
        } else {
            let q = supply.get(name).copied().unwrap_or(0.0);
            (q.max(0.0), (-q).max(0.0))
        };
        let total_mass = arriving_mass.get(node_idx).copied().unwrap_or(0.0) + external_in;
        let total_enthalpy =
            arriving_enthalpy.get(node_idx).copied().unwrap_or(0.0) + external_in * inlet;
        let here = if is_zero(total_mass) {
            inlet
        } else {
            total_enthalpy / total_mass
        };
        if let Some(slot) = temperature.get_mut(node_idx) {
            *slot = here;
        }
        leaving_energy += external_out * props.specific_heat * (here - inlet);
        let start_pos = graph.out_offsets.get(node_idx).copied().unwrap_or(0);
        let end_pos = graph
            .out_offsets
            .get(node_idx + 1)
            .copied()
            .unwrap_or(start_pos);
        if let Some(edges) = graph.out_edges.get(start_pos..end_pos) {
            for &(b_idx, end_node) in edges {
                let Some(branch) = network.branches.get(b_idx) else {
                    continue;
                };
                let Some(res) = branch_results.get(branch.id.as_str()) else {
                    continue;
                };
                let mass_flow = res.mass_flow_kg_s.abs();
                let mut outlet = here;
                if let Some(&sink) = hosted.get(branch.id.as_str()) {
                    let found =
                        compute_sink_heat(sink, props, mass_flow, here, AirSource::Network)?;
                    outlet = found.outlet_temperature_c;
                    added += sink.heat_load_w;
                    sinks.push(found);
                } else if branch.heat.is_some() {
                    let done = branch_heat(branch, res, &network.fluid, here)?;
                    outlet = done.outlet_temperature_c;
                    added += done.heat_w;
                    heated.push(done);
                }
                if let Some(m) = arriving_mass.get_mut(end_node) {
                    *m += mass_flow;
                }
                if let Some(h_val) = arriving_enthalpy.get_mut(end_node) {
                    *h_val += mass_flow * outlet;
                }
            }
        }
    }
    for branch in &network.branches {
        let Some(res) = branch_results.get(branch.id.as_str()) else {
            continue;
        };
        if !is_zero(res.mass_flow_kg_s) {
            continue;
        }
        if let Some(&sink) = hosted.get(branch.id.as_str()) {
            return Err(CfdError::HeatInvalid(format!(
                "heat sink {} sits in branch {} with no flow",
                sink.id, branch.id
            )));
        }
        if branch.heat.is_some() {
            let start_idx = node_index
                .get(branch.from_node.as_str())
                .copied()
                .unwrap_or(0);
            let start_temp = temperature.get(start_idx).copied().unwrap_or(inlet);
            heated.push(branch_heat(branch, res, &network.fluid, start_temp)?);
        }
    }
    let heat_scale: f64 = heated.iter().map(|b| b.heat_w.abs()).sum::<f64>()
        + sinks.iter().map(|s| s.heat_w).sum::<f64>();
    let scale = heat_scale.max(PIVOT_FLOOR);
    let nodes = network
        .nodes
        .iter()
        .enumerate()
        .map(|(idx, node)| NodeTemperature {
            id: node.id.clone(),
            temperature_c: temperature.get(idx).copied().unwrap_or(inlet),
        })
        .collect();
    Ok(HeatSolution {
        branches: heated,
        sinks,
        nodes,
        energy_balance: (leaving_energy - added).abs() / scale,
    })
}

pub fn solve_heat(network: &Network, solution: &NetworkSolution) -> Result<HeatSolution, CfdError> {
    let case = network.case(&solution.case)?;
    let mut found = if network.ducted_heat() {
        solve_ducted(network, solution, case)?
    } else {
        HeatSolution {
            branches: Vec::new(),
            sinks: Vec::new(),
            nodes: Vec::new(),
            energy_balance: 0.0,
        }
    };
    for sink in &network.heat_sinks {
        if sink.approach_velocity_m_s.is_some() {
            found.sinks.push(free_sink(sink, case)?);
        }
    }
    Ok(found)
}

pub fn heat(
    network: &Network,
    solution: &NetworkSolution,
) -> Result<Option<HeatSolution>, CfdError> {
    if !network.has_heat() {
        return Ok(None);
    }
    solve_heat(network, solution).map(Some)
}

#[cfg(test)]
#[path = "network.test.rs"]
mod tests;
