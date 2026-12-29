use std::collections::BTreeMap;

use crate::ecad::error::EcadError;
use crate::ecad::spice::ir::{Circuit, ComponentKind, is_ground_node, normalize_node_str};

pub const KCL_CONSERVATION_TOL_A: f64 = 1e-12;
const SINGULAR_PIVOT_EPS: f64 = 1e-15;

#[derive(Clone, Debug, PartialEq)]
pub struct PowerOverload {
    pub component: String,
    pub dissipated_w: f64,
    pub rating_w: f64,
    pub ratio: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DcOpSolution {
    pub node_voltages: BTreeMap<String, f64>,
    pub source_currents: BTreeMap<String, f64>,
    pub resistor_powers: BTreeMap<String, f64>,
    pub kcl_residuals: BTreeMap<String, f64>,
    pub max_kcl_residual: f64,
    pub kcl_conserved: bool,
    pub overloads: Vec<PowerOverload>,
    pub open_diodes: Vec<String>,
}

fn add_entry(mat: &mut [f64], dim: usize, row: usize, col: usize, delta: f64) -> Result<(), EcadError> {
    let idx = row
        .checked_mul(dim)
        .and_then(|base| base.checked_add(col))
        .ok_or_else(|| EcadError::InvalidCircuit {
            reason: "matrix index overflow".to_owned(),
        })?;
    let cell = mat.get_mut(idx).ok_or_else(|| EcadError::InvalidCircuit {
        reason: "matrix index out of bounds".to_owned(),
    })?;
    *cell += delta;
    Ok(())
}

fn add_rhs(rhs: &mut [f64], row: usize, delta: f64) -> Result<(), EcadError> {
    let cell = rhs.get_mut(row).ok_or_else(|| EcadError::InvalidCircuit {
        reason: "rhs index out of bounds".to_owned(),
    })?;
    *cell += delta;
    Ok(())
}

fn get_entry(mat: &[f64], dim: usize, row: usize, col: usize) -> Result<f64, EcadError> {
    let idx = row
        .checked_mul(dim)
        .and_then(|base| base.checked_add(col))
        .ok_or_else(|| EcadError::InvalidCircuit {
            reason: "matrix index overflow".to_owned(),
        })?;
    mat.get(idx).copied().ok_or_else(|| EcadError::InvalidCircuit {
        reason: "matrix index out of bounds".to_owned(),
    })
}

fn set_entry(mat: &mut [f64], dim: usize, row: usize, col: usize, val: f64) -> Result<(), EcadError> {
    let idx = row
        .checked_mul(dim)
        .and_then(|base| base.checked_add(col))
        .ok_or_else(|| EcadError::InvalidCircuit {
            reason: "matrix index overflow".to_owned(),
        })?;
    let cell = mat.get_mut(idx).ok_or_else(|| EcadError::InvalidCircuit {
        reason: "matrix index out of bounds".to_owned(),
    })?;
    *cell = val;
    Ok(())
}

fn solve_linear_system(mat: &mut [f64], rhs: &mut [f64], dim: usize) -> Result<Vec<f64>, EcadError> {
    for col in 0..dim {
        let mut pivot_row = col;
        let mut pivot_abs = get_entry(mat, dim, col, col)?.abs();
        for row in col.saturating_add(1)..dim {
            let cand = get_entry(mat, dim, row, col)?.abs();
            if cand > pivot_abs {
                pivot_abs = cand;
                pivot_row = row;
            }
        }
        if !pivot_abs.is_finite() || pivot_abs < SINGULAR_PIVOT_EPS {
            return Err(EcadError::SingularMatrix {
                pivot_index: col,
                pivot_abs: format!("{pivot_abs:.3e}"),
            });
        }
        if pivot_row != col {
            for k in col..dim {
                let a = get_entry(mat, dim, col, k)?;
                let b = get_entry(mat, dim, pivot_row, k)?;
                set_entry(mat, dim, col, k, b)?;
                set_entry(mat, dim, pivot_row, k, a)?;
            }
            rhs.swap(col, pivot_row);
        }
        let pivot = get_entry(mat, dim, col, col)?;
        let rhs_col = rhs.get(col).copied().ok_or_else(|| EcadError::InvalidCircuit {
            reason: "rhs index out of bounds".to_owned(),
        })?;
        for row in col.saturating_add(1)..dim {
            let factor = get_entry(mat, dim, row, col)? / pivot;
            if !factor.is_finite() {
                return Err(EcadError::NonFiniteValue {
                    context: "MNA elimination factor",
                });
            }
            if factor == 0.0 {
                continue;
            }
            set_entry(mat, dim, row, col, 0.0)?;
            for k in col.saturating_add(1)..dim {
                let upper = get_entry(mat, dim, col, k)?;
                add_entry(mat, dim, row, k, -factor * upper)?;
            }
            add_rhs(rhs, row, -factor * rhs_col)?;
        }
    }
    let mut x = vec![0.0_f64; dim];
    for row in (0..dim).rev() {
        let mut sum = rhs.get(row).copied().ok_or_else(|| EcadError::InvalidCircuit {
            reason: "rhs index out of bounds".to_owned(),
        })?;
        for k in row.saturating_add(1)..dim {
            let a = get_entry(mat, dim, row, k)?;
            let xk = x.get(k).copied().ok_or_else(|| EcadError::InvalidCircuit {
                reason: "solution index out of bounds".to_owned(),
            })?;
            sum -= a * xk;
        }
        let diag = get_entry(mat, dim, row, row)?;
        let val = sum / diag;
        if !val.is_finite() {
            return Err(EcadError::NonFiniteValue {
                context: "MNA back-substitution",
            });
        }
        let slot = x.get_mut(row).ok_or_else(|| EcadError::InvalidCircuit {
            reason: "solution index out of bounds".to_owned(),
        })?;
        *slot = val;
    }
    Ok(x)
}

fn node_index(node_map: &BTreeMap<String, usize>, node: &str) -> Option<usize> {
    if is_ground_node(node) {
        None
    } else {
        node_map.get(normalize_node_str(node)).copied()
    }
}

pub fn solve_dc_op(circuit: &Circuit) -> Result<DcOpSolution, EcadError> {
    circuit.validate()?;
    if !circuit.has_ground() {
        return Err(EcadError::InvalidCircuit {
            reason: "circuit has no ground node '0'".to_owned(),
        });
    }
    let nodes = circuit.node_names();
    let num_nodes = nodes.len();
    let mut node_map = BTreeMap::new();
    for (idx, name) in nodes.iter().enumerate() {
        let _prev = node_map.insert(name.clone(), idx);
    }
    let mut branch_components: Vec<(usize, String, f64)> = Vec::new();
    let mut open_diodes: Vec<String> = Vec::new();
    for (comp_idx, comp) in circuit.components.iter().enumerate() {
        match comp.kind {
            ComponentKind::VoltageSource => {
                branch_components.push((comp_idx, comp.name.clone(), comp.value));
            }
            ComponentKind::Inductor => {
                branch_components.push((comp_idx, comp.name.clone(), 0.0));
            }
            ComponentKind::Diode => {
                open_diodes.push(comp.name.clone());
            }
            ComponentKind::Resistor | ComponentKind::Capacitor | ComponentKind::CurrentSource => {}
        }
    }
    let num_branches = branch_components.len();
    let dim = num_nodes
        .checked_add(num_branches)
        .ok_or_else(|| EcadError::InvalidCircuit {
            reason: "MNA system dimension overflow".to_owned(),
        })?;
    if dim == 0 {
        return Err(EcadError::InvalidCircuit {
            reason: "circuit has no non-ground nodes".to_owned(),
        });
    }
    let size = dim.checked_mul(dim).ok_or_else(|| EcadError::InvalidCircuit {
        reason: "MNA matrix allocation overflow".to_owned(),
    })?;
    let mut mat = vec![0.0_f64; size];
    let mut rhs = vec![0.0_f64; dim];
    for comp in &circuit.components {
        let p_opt = node_index(&node_map, &comp.node_pos);
        let n_opt = node_index(&node_map, &comp.node_neg);
        match comp.kind {
            ComponentKind::Resistor => {
                let g = 1.0 / comp.value;
                if !g.is_finite() {
                    return Err(EcadError::NonFiniteValue {
                        context: "resistor conductance stamp",
                    });
                }
                if let Some(p) = p_opt {
                    add_entry(&mut mat, dim, p, p, g)?;
                }
                if let Some(n) = n_opt {
                    add_entry(&mut mat, dim, n, n, g)?;
                }
                if let (Some(p), Some(n)) = (p_opt, n_opt) {
                    add_entry(&mut mat, dim, p, n, -g)?;
                    add_entry(&mut mat, dim, n, p, -g)?;
                }
            }
            ComponentKind::CurrentSource => {
                if let Some(p) = p_opt {
                    add_rhs(&mut rhs, p, -comp.value)?;
                }
                if let Some(n) = n_opt {
                    add_rhs(&mut rhs, n, comp.value)?;
                }
            }
            ComponentKind::Capacitor
            | ComponentKind::Diode
            | ComponentKind::VoltageSource
            | ComponentKind::Inductor => {}
        }
    }
    for (b_idx, (comp_idx, _name, voltage_v)) in branch_components.iter().enumerate() {
        let comp = circuit
            .components
            .get(*comp_idx)
            .ok_or_else(|| EcadError::InvalidCircuit {
                reason: "branch component index out of bounds".to_owned(),
            })?;
        let k = num_nodes
            .checked_add(b_idx)
            .ok_or_else(|| EcadError::InvalidCircuit {
                reason: "branch index overflow".to_owned(),
            })?;
        if let Some(p) = node_index(&node_map, &comp.node_pos) {
            add_entry(&mut mat, dim, p, k, 1.0)?;
            add_entry(&mut mat, dim, k, p, 1.0)?;
        }
        if let Some(n) = node_index(&node_map, &comp.node_neg) {
            add_entry(&mut mat, dim, n, k, -1.0)?;
            add_entry(&mut mat, dim, k, n, -1.0)?;
        }
        add_rhs(&mut rhs, k, *voltage_v)?;
    }
    let x = solve_linear_system(&mut mat, &mut rhs, dim)?;
    let mut node_voltages = BTreeMap::new();
    let _gnd = node_voltages.insert("0".to_owned(), 0.0);
    for (idx, name) in nodes.iter().enumerate() {
        let v = x.get(idx).copied().ok_or_else(|| EcadError::InvalidCircuit {
            reason: "node voltage index out of bounds".to_owned(),
        })?;
        let _prev = node_voltages.insert(name.clone(), v);
    }
    let mut source_currents = BTreeMap::new();
    let mut branch_by_comp = BTreeMap::new();
    for (b_idx, (comp_idx, name, _v)) in branch_components.iter().enumerate() {
        let k = num_nodes
            .checked_add(b_idx)
            .ok_or_else(|| EcadError::InvalidCircuit {
                reason: "branch index overflow".to_owned(),
            })?;
        let curr = x.get(k).copied().ok_or_else(|| EcadError::InvalidCircuit {
            reason: "branch current index out of bounds".to_owned(),
        })?;
        let _prev = source_currents.insert(name.clone(), curr);
        let _prev_idx = branch_by_comp.insert(*comp_idx, curr);
    }
    let mut kcl_sums: BTreeMap<String, f64> = BTreeMap::new();
    for name in &nodes {
        let _prev = kcl_sums.insert(name.clone(), 0.0);
    }
    let mut resistor_powers = BTreeMap::new();
    let mut overloads = Vec::new();
    for (comp_idx, comp) in circuit.components.iter().enumerate() {
        let np = normalize_node_str(&comp.node_pos);
        let nn = normalize_node_str(&comp.node_neg);
        let vp = node_voltages.get(np).copied().unwrap_or(0.0);
        let vn = node_voltages.get(nn).copied().unwrap_or(0.0);
        let i_leave_pos = match comp.kind {
            ComponentKind::Resistor => {
                let v_drop = vp - vn;
                let power = (v_drop * v_drop) / comp.value;
                if !power.is_finite() {
                    return Err(EcadError::NonFiniteValue {
                        context: "resistor power dissipation",
                    });
                }
                let _prev = resistor_powers.insert(comp.name.clone(), power);
                if let Some(rating) = comp.power_rating_w
                    && power > rating
                {
                    overloads.push(PowerOverload {
                        component: comp.name.clone(),
                        dissipated_w: power,
                        rating_w: rating,
                        ratio: power / rating,
                    });
                }
                v_drop / comp.value
            }
            ComponentKind::CurrentSource => comp.value,
            ComponentKind::VoltageSource | ComponentKind::Inductor => {
                branch_by_comp.get(&comp_idx).copied().unwrap_or(0.0)
            }
            ComponentKind::Capacitor | ComponentKind::Diode => 0.0,
        };
        if let Some(slot) = kcl_sums.get_mut(np) {
            *slot += i_leave_pos;
        }
        if let Some(slot) = kcl_sums.get_mut(nn) {
            *slot -= i_leave_pos;
        }
    }
    let mut max_kcl_residual = 0.0_f64;
    for residual in kcl_sums.values() {
        let abs_r = residual.abs();
        if abs_r > max_kcl_residual {
            max_kcl_residual = abs_r;
        }
    }
    let kcl_conserved = max_kcl_residual < KCL_CONSERVATION_TOL_A;
    Ok(DcOpSolution {
        node_voltages,
        source_currents,
        resistor_powers,
        kcl_residuals: kcl_sums,
        max_kcl_residual,
        kcl_conserved,
        overloads,
        open_diodes,
    })
}
