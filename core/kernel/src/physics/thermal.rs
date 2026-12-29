use crate::geom::TopoId;
use crate::mesh::TriMesh;

use crate::physics::error::PhysicsError;
use crate::physics::sparse::{CsrMatrix, LinearSolveReport, pcg_solve, solve_dense};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThermalConductance {
    pub n0: usize,
    pub n1: usize,
    pub conductance_w_k: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConvectiveBc {
    pub node: usize,
    pub h_w_m2k: f64,
    pub area_m2: f64,
    pub ambient_k: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixedTempBc {
    pub node: usize,
    pub temp_k: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThermalModel {
    pub n_nodes: usize,
    pub capacities_j_k: Vec<f64>,
    pub heat_sources_w: Vec<f64>,
    pub conductances: Vec<ThermalConductance>,
    pub convective_bcs: Vec<ConvectiveBc>,
    pub fixed_temps: Vec<FixedTempBc>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThermalSteadySolution {
    pub temperatures_k: Vec<f64>,
    pub total_heat_in_w: f64,
    pub total_heat_out_w: f64,
    pub power_balance_error_w: f64,
    pub max_temp_k: f64,
    pub solve_report: LinearSolveReport,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ThermalTransientSolution {
    pub times_s: Vec<f64>,
    pub history_k: Vec<Vec<f64>>,
    pub final_temperatures_k: Vec<f64>,
    pub final_power_balance_error_w: f64,
}

pub fn biot_number(
    h_w_m2k: f64,
    char_length_m: f64,
    k_w_mk: f64,
) -> Result<f64, PhysicsError> {
    if !h_w_m2k.is_finite() || h_w_m2k < 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "h_w_m2k",
            value: h_w_m2k,
        });
    }
    if !char_length_m.is_finite() || char_length_m <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "char_length_m",
            value: char_length_m,
        });
    }
    if !k_w_mk.is_finite() || k_w_mk <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "k_w_mk",
            value: k_w_mk,
        });
    }
    Ok(h_w_m2k * char_length_m / k_w_mk)
}

pub fn bar_conductance(
    k_w_mk: f64,
    area_m2: f64,
    length_m: f64,
) -> Result<f64, PhysicsError> {
    if !k_w_mk.is_finite() || k_w_mk <= 0.0 {
        return Err(PhysicsError::InvalidParameter { name: "k_w_mk", value: k_w_mk });
    }
    if !area_m2.is_finite() || area_m2 <= 0.0 {
        return Err(PhysicsError::InvalidParameter { name: "area_m2", value: area_m2 });
    }
    if !length_m.is_finite() || length_m <= 0.0 {
        return Err(PhysicsError::InvalidParameter { name: "length_m", value: length_m });
    }
    Ok(k_w_mk * area_m2 / length_m)
}

pub fn mesh_face_area(mesh: &TriMesh, topo_id: TopoId) -> Result<f64, PhysicsError> {
    mesh.validate_buffers()
        .map_err(|err| PhysicsError::MeshFailure {
            detail: err.to_string(),
        })?;
    let mut area = 0.0;
    for ti in 0..mesh.triangle_count() {
        let ([a, b, c], tag) = mesh.triangle(ti).map_err(|err| PhysicsError::MeshFailure {
            detail: err.to_string(),
        })?;
        if tag == topo_id {
            area += 0.5 * (b - a).cross(c - a).norm();
        }
    }
    Ok(area)
}

struct ThermalAssembly {
    is_fixed: Vec<bool>,
    fixed_val: Vec<f64>,
    free_nodes: Vec<usize>,
    triplets: Vec<(usize, usize, f64)>,
    rhs: Vec<f64>,
}

fn validate_and_assemble(model: &ThermalModel) -> Result<ThermalAssembly, PhysicsError> {
    let n = model.n_nodes;
    if n == 0 {
        return Err(PhysicsError::EmptyModel { context: "thermal model" });
    }
    if model.heat_sources_w.len() != n {
        return Err(PhysicsError::DimensionMismatch {
            expected: n,
            got: model.heat_sources_w.len(),
        });
    }
    if !model.capacities_j_k.is_empty() && model.capacities_j_k.len() != n {
        return Err(PhysicsError::DimensionMismatch {
            expected: n,
            got: model.capacities_j_k.len(),
        });
    }
    for &q in &model.heat_sources_w {
        if !q.is_finite() {
            return Err(PhysicsError::NonFiniteValue { context: "heat source" });
        }
    }
    for &c in &model.capacities_j_k {
        if !c.is_finite() || c < 0.0 {
            return Err(PhysicsError::InvalidParameter {
                name: "capacity_j_k",
                value: c,
            });
        }
    }

    let mut is_fixed = vec![false; n];
    let mut fixed_val = vec![0.0; n];
    for bc in &model.fixed_temps {
        if bc.node >= n {
            return Err(PhysicsError::IndexOutOfBounds { index: bc.node, size: n });
        }
        if !bc.temp_k.is_finite() {
            return Err(PhysicsError::NonFiniteValue { context: "fixed temp" });
        }
        if let Some(flag) = is_fixed.get_mut(bc.node) {
            *flag = true;
        }
        if let Some(val) = fixed_val.get_mut(bc.node) {
            *val = bc.temp_k;
        }
    }

    let mut free_map: Vec<Option<usize>> = vec![None; n];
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
    let mut rhs = vec![0.0; n_free];
    for (fi, &node) in free_nodes.iter().enumerate() {
        if let (Some(slot), Some(&q)) = (rhs.get_mut(fi), model.heat_sources_w.get(node)) {
            *slot = q;
        }
    }

    let mut triplets = Vec::new();
    for cond in &model.conductances {
        if cond.n0 >= n {
            return Err(PhysicsError::IndexOutOfBounds { index: cond.n0, size: n });
        }
        if cond.n1 >= n {
            return Err(PhysicsError::IndexOutOfBounds { index: cond.n1, size: n });
        }
        if !cond.conductance_w_k.is_finite() || cond.conductance_w_k <= 0.0 {
            return Err(PhysicsError::InvalidParameter {
                name: "conductance_w_k",
                value: cond.conductance_w_k,
            });
        }
        let g = cond.conductance_w_k;
        let m0 = free_map.get(cond.n0).copied().flatten();
        let m1 = free_map.get(cond.n1).copied().flatten();
        match (m0, m1) {
            (Some(i), Some(j)) => {
                triplets.push((i, i, g));
                triplets.push((j, j, g));
                triplets.push((i, j, -g));
                triplets.push((j, i, -g));
            }
            (Some(i), None) => {
                let t1 = fixed_val.get(cond.n1).copied().unwrap_or(0.0);
                triplets.push((i, i, g));
                if let Some(slot) = rhs.get_mut(i) {
                    *slot += g * t1;
                }
            }
            (None, Some(j)) => {
                let t0 = fixed_val.get(cond.n0).copied().unwrap_or(0.0);
                triplets.push((j, j, g));
                if let Some(slot) = rhs.get_mut(j) {
                    *slot += g * t0;
                }
            }
            (None, None) => {}
        }
    }

    for bc in &model.convective_bcs {
        if bc.node >= n {
            return Err(PhysicsError::IndexOutOfBounds { index: bc.node, size: n });
        }
        if !bc.h_w_m2k.is_finite() || bc.h_w_m2k < 0.0 {
            return Err(PhysicsError::InvalidParameter {
                name: "h_w_m2k",
                value: bc.h_w_m2k,
            });
        }
        if !bc.area_m2.is_finite() || bc.area_m2 < 0.0 {
            return Err(PhysicsError::InvalidParameter {
                name: "area_m2",
                value: bc.area_m2,
            });
        }
        if !bc.ambient_k.is_finite() {
            return Err(PhysicsError::NonFiniteValue { context: "ambient temp" });
        }
        let g = bc.h_w_m2k * bc.area_m2;
        if let Some(i) = free_map.get(bc.node).copied().flatten() {
            triplets.push((i, i, g));
            if let Some(slot) = rhs.get_mut(i) {
                *slot += g * bc.ambient_k;
            }
        }
    }

    Ok(ThermalAssembly {
        is_fixed,
        fixed_val,
        free_nodes,
        triplets,
        rhs,
    })
}

fn compute_power_balance(model: &ThermalModel, temps: &[f64], is_fixed: &[bool]) -> (f64, f64) {
    let mut q_in = 0.0;
    let mut q_out = 0.0;
    for (node, &q) in model.heat_sources_w.iter().enumerate() {
        if !is_fixed.get(node).copied().unwrap_or(false) {
            if q >= 0.0 {
                q_in += q;
            } else {
                q_out -= q;
            }
        }
    }
    for bc in &model.convective_bcs {
        if !is_fixed.get(bc.node).copied().unwrap_or(false) {
            let t = temps.get(bc.node).copied().unwrap_or(0.0);
            let q = bc.h_w_m2k * bc.area_m2 * (t - bc.ambient_k);
            if q >= 0.0 {
                q_out += q;
            } else {
                q_in -= q;
            }
        }
    }
    for cond in &model.conductances {
        let f0 = is_fixed.get(cond.n0).copied().unwrap_or(false);
        let f1 = is_fixed.get(cond.n1).copied().unwrap_or(false);
        let t0 = temps.get(cond.n0).copied().unwrap_or(0.0);
        let t1 = temps.get(cond.n1).copied().unwrap_or(0.0);
        match (f0, f1) {
            (false, true) => {
                let q = cond.conductance_w_k * (t0 - t1);
                if q >= 0.0 {
                    q_out += q;
                } else {
                    q_in -= q;
                }
            }
            (true, false) => {
                let q = cond.conductance_w_k * (t1 - t0);
                if q >= 0.0 {
                    q_out += q;
                } else {
                    q_in -= q;
                }
            }
            _ => {}
        }
    }
    (q_in, q_out)
}

pub fn solve_thermal_steady(
    model: &ThermalModel,
    tol: f64,
    max_iter: usize,
) -> Result<ThermalSteadySolution, PhysicsError> {
    if !tol.is_finite() || tol <= 0.0 {
        return Err(PhysicsError::InvalidParameter { name: "tol", value: tol });
    }
    if max_iter == 0 {
        return Err(PhysicsError::InvalidParameter { name: "max_iter", value: 0.0 });
    }
    let asm = validate_and_assemble(model)?;
    let n_free = asm.free_nodes.len();
    let g_mat = CsrMatrix::from_triplets(n_free, n_free, &asm.triplets)?;
    let solve_report = if n_free <= 128 {
        let dense = g_mat.to_dense()?;
        solve_dense(n_free, &dense, &asm.rhs, 1e-13)?
    } else {
        pcg_solve(&g_mat, &asm.rhs, tol, max_iter)?
    };

    let mut temperatures_k = asm.fixed_val;
    for (fi, &node) in asm.free_nodes.iter().enumerate() {
        if let (Some(slot), Some(&t)) = (temperatures_k.get_mut(node), solve_report.solution.get(fi)) {
            *slot = t;
        }
    }
    let max_temp_k = temperatures_k
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let (total_heat_in_w, total_heat_out_w) =
        compute_power_balance(model, &temperatures_k, &asm.is_fixed);
    let power_balance_error_w = (total_heat_in_w - total_heat_out_w).abs();

    Ok(ThermalSteadySolution {
        temperatures_k,
        total_heat_in_w,
        total_heat_out_w,
        power_balance_error_w,
        max_temp_k,
        solve_report,
    })
}

pub fn solve_thermal_transient(
    model: &ThermalModel,
    initial_temps_k: &[f64],
    dt_s: f64,
    n_steps: usize,
    tol: f64,
    max_iter: usize,
) -> Result<ThermalTransientSolution, PhysicsError> {
    if initial_temps_k.len() != model.n_nodes {
        return Err(PhysicsError::DimensionMismatch {
            expected: model.n_nodes,
            got: initial_temps_k.len(),
        });
    }
    if model.capacities_j_k.len() != model.n_nodes {
        return Err(PhysicsError::DimensionMismatch {
            expected: model.n_nodes,
            got: model.capacities_j_k.len(),
        });
    }
    if !dt_s.is_finite() || dt_s <= 0.0 {
        return Err(PhysicsError::InvalidParameter { name: "dt_s", value: dt_s });
    }
    if !tol.is_finite() || tol <= 0.0 {
        return Err(PhysicsError::InvalidParameter { name: "tol", value: tol });
    }
    if max_iter == 0 {
        return Err(PhysicsError::InvalidParameter { name: "max_iter", value: 0.0 });
    }
    for &t in initial_temps_k {
        if !t.is_finite() {
            return Err(PhysicsError::NonFiniteValue { context: "initial temp" });
        }
    }

    let asm = validate_and_assemble(model)?;
    let n_free = asm.free_nodes.len();
    let mut triplets = asm.triplets;
    let mut c_over_dt = vec![0.0; n_free];
    for (fi, &node) in asm.free_nodes.iter().enumerate() {
        let cap = model.capacities_j_k.get(node).copied().unwrap_or(0.0);
        let coeff = cap / dt_s;
        if let Some(slot) = c_over_dt.get_mut(fi) {
            *slot = coeff;
        }
        if coeff > 0.0 {
            triplets.push((fi, fi, coeff));
        }
    }

    let a_mat = CsrMatrix::from_triplets(n_free, n_free, &triplets)?;
    let dense_opt = if n_free <= 128 {
        Some(a_mat.to_dense()?)
    } else {
        None
    };

    let mut current = initial_temps_k.to_vec();
    for (node, &fixed) in asm.is_fixed.iter().enumerate() {
        if fixed
            && let (Some(slot), Some(&val)) = (current.get_mut(node), asm.fixed_val.get(node))
        {
            *slot = val;
        }
    }

    let mut times_s = Vec::with_capacity(n_steps.saturating_add(1));
    let mut history_k = Vec::with_capacity(n_steps.saturating_add(1));
    times_s.push(0.0);
    history_k.push(current.clone());

    let mut step_rhs = vec![0.0; n_free];
    for step in 1..=n_steps {
        for (fi, &node) in asm.free_nodes.iter().enumerate() {
            let base = asm.rhs.get(fi).copied().unwrap_or(0.0);
            let coeff = c_over_dt.get(fi).copied().unwrap_or(0.0);
            let t_prev = current.get(node).copied().unwrap_or(0.0);
            if let Some(slot) = step_rhs.get_mut(fi) {
                *slot = base + coeff * t_prev;
            }
        }
        let report = match &dense_opt {
            Some(dense) => solve_dense(n_free, dense, &step_rhs, 1e-13)?,
            None => pcg_solve(&a_mat, &step_rhs, tol, max_iter)?,
        };
        for (fi, &node) in asm.free_nodes.iter().enumerate() {
            if let (Some(slot), Some(&t_new)) = (current.get_mut(node), report.solution.get(fi)) {
                *slot = t_new;
            }
        }
        let step_f = f64::from(u32::try_from(step).unwrap_or(u32::MAX));
        times_s.push(step_f * dt_s);
        history_k.push(current.clone());
    }

    let (q_in, q_out) = compute_power_balance(model, &current, &asm.is_fixed);
    let mut storage_rate = 0.0;
    if history_k.len() >= 2
        && let (Some(prev), Some(last)) = (
            history_k.get(history_k.len().saturating_sub(2)),
            history_k.last(),
        )
    {
        for (node, &cap) in model.capacities_j_k.iter().enumerate() {
            if !asm.is_fixed.get(node).copied().unwrap_or(false) {
                let t_prev = prev.get(node).copied().unwrap_or(0.0);
                let t_last = last.get(node).copied().unwrap_or(0.0);
                storage_rate += cap * (t_last - t_prev) / dt_s;
            }
        }
    }
    let final_power_balance_error_w = (q_in - q_out - storage_rate).abs();

    Ok(ThermalTransientSolution {
        times_s,
        history_k,
        final_temperatures_k: current,
        final_power_balance_error_w,
    })
}
