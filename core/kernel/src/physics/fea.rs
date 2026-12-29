use crate::geom::Vec3;

use crate::physics::error::PhysicsError;
use crate::physics::sparse::{CsrMatrix, LinearSolveReport, dot, pcg_solve, solve_dense};

const MIN_ELEMENT_LEN: f64 = 1e-12;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarElement {
    pub n0: usize,
    pub n1: usize,
    pub youngs_modulus_pa: f64,
    pub area_m2: f64,
    pub density_kg_m3: f64,
    pub yield_stress_pa: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DirichletDof {
    pub node: usize,
    pub axis: usize,
    pub value_m: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodalLoad {
    pub node: usize,
    pub force_n: Vec3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrussModel {
    pub nodes: Vec<Vec3>,
    pub elements: Vec<BarElement>,
    pub constraints: Vec<DirichletDof>,
    pub loads: Vec<NodalLoad>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ElementResult {
    pub length_m: f64,
    pub axial_strain: f64,
    pub axial_stress_pa: f64,
    pub axial_force_n: f64,
    pub safety_factor: f64,
    pub strain_energy_j: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrussSolution {
    pub displacements: Vec<Vec3>,
    pub global_u: Vec<f64>,
    pub element_results: Vec<ElementResult>,
    pub internal_energy_j: f64,
    pub external_work_j: f64,
    pub energy_balance_error: f64,
    pub min_safety_factor: f64,
    pub max_displacement_m: f64,
    pub reactions_n: Vec<Vec3>,
    pub solve_report: LinearSolveReport,
}

fn validate_element(
    elem_idx: usize,
    elem: &BarElement,
    nodes: &[Vec3],
) -> Result<(Vec3, f64), PhysicsError> {
    let p0 = nodes
        .get(elem.n0)
        .copied()
        .ok_or(PhysicsError::IndexOutOfBounds {
            index: elem.n0,
            size: nodes.len(),
        })?;
    let p1 = nodes
        .get(elem.n1)
        .copied()
        .ok_or(PhysicsError::IndexOutOfBounds {
            index: elem.n1,
            size: nodes.len(),
        })?;
    if !p0.is_finite() || !p1.is_finite() {
        return Err(PhysicsError::NonFiniteValue { context: "node coordinate" });
    }
    if !elem.youngs_modulus_pa.is_finite() || elem.youngs_modulus_pa <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "youngs_modulus_pa",
            value: elem.youngs_modulus_pa,
        });
    }
    if !elem.area_m2.is_finite() || elem.area_m2 <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "area_m2",
            value: elem.area_m2,
        });
    }
    if !elem.density_kg_m3.is_finite() || elem.density_kg_m3 < 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "density_kg_m3",
            value: elem.density_kg_m3,
        });
    }
    if !elem.yield_stress_pa.is_finite() || elem.yield_stress_pa <= 0.0 {
        return Err(PhysicsError::InvalidParameter {
            name: "yield_stress_pa",
            value: elem.yield_stress_pa,
        });
    }
    if elem.n0 == elem.n1 {
        return Err(PhysicsError::ZeroLengthElement { element: elem_idx });
    }
    let delta = p1 - p0;
    let len = delta.norm();
    if !len.is_finite() || len <= MIN_ELEMENT_LEN {
        return Err(PhysicsError::ZeroLengthElement { element: elem_idx });
    }
    Ok((delta.scale(1.0 / len), len))
}

pub fn assemble_truss_matrices(
    nodes: &[Vec3],
    elements: &[BarElement],
) -> Result<(CsrMatrix, Vec<f64>), PhysicsError> {
    if nodes.is_empty() {
        return Err(PhysicsError::EmptyModel { context: "truss nodes" });
    }
    if elements.is_empty() {
        return Err(PhysicsError::EmptyModel { context: "truss elements" });
    }
    let n_dof = nodes.len().checked_mul(3).ok_or(PhysicsError::DimensionMismatch {
        expected: usize::MAX,
        got: nodes.len(),
    })?;
    let mut triplets = Vec::with_capacity(elements.len().saturating_mul(36));
    let mut m_diag = vec![0.0; n_dof];

    for (idx, elem) in elements.iter().enumerate() {
        let (dir, len) = validate_element(idx, elem, nodes)?;
        let c = [dir.x, dir.y, dir.z];
        let k_axial = elem.youngs_modulus_pa * elem.area_m2 / len;
        let half_mass = 0.5 * elem.density_kg_m3 * elem.area_m2 * len;

        let base0 = elem.n0.saturating_mul(3);
        let base1 = elem.n1.saturating_mul(3);

        for a in 0..3 {
            if let Some(m0) = m_diag.get_mut(base0.saturating_add(a)) {
                *m0 += half_mass;
            }
            if let Some(m1) = m_diag.get_mut(base1.saturating_add(a)) {
                *m1 += half_mass;
            }
            let ca = c.get(a).copied().unwrap_or(0.0);
            for b in 0..3 {
                let cb = c.get(b).copied().unwrap_or(0.0);
                let val = k_axial * ca * cb;
                let g0a = base0.saturating_add(a);
                let g0b = base0.saturating_add(b);
                let g1a = base1.saturating_add(a);
                let g1b = base1.saturating_add(b);
                triplets.push((g0a, g0b, val));
                triplets.push((g1a, g1b, val));
                triplets.push((g0a, g1b, -val));
                triplets.push((g1a, g0b, -val));
            }
        }
    }

    let k_global = CsrMatrix::from_triplets(n_dof, n_dof, &triplets)?;
    Ok((k_global, m_diag))
}

pub fn solve_truss_static(
    model: &TrussModel,
    tol: f64,
    max_iter: usize,
) -> Result<TrussSolution, PhysicsError> {
    if !tol.is_finite() || tol <= 0.0 {
        return Err(PhysicsError::InvalidParameter { name: "tol", value: tol });
    }
    if max_iter == 0 {
        return Err(PhysicsError::InvalidParameter { name: "max_iter", value: 0.0 });
    }
    let (k_global, _m_diag) = assemble_truss_matrices(&model.nodes, &model.elements)?;
    let n_nodes = model.nodes.len();
    let n_dof = n_nodes.saturating_mul(3);

    let mut is_fixed = vec![false; n_dof];
    let mut fixed_val = vec![0.0; n_dof];
    for bc in &model.constraints {
        if bc.node >= n_nodes {
            return Err(PhysicsError::IndexOutOfBounds {
                index: bc.node,
                size: n_nodes,
            });
        }
        if bc.axis >= 3 {
            return Err(PhysicsError::InvalidAxis { axis: bc.axis });
        }
        if !bc.value_m.is_finite() {
            return Err(PhysicsError::NonFiniteValue { context: "dirichlet displacement" });
        }
        let dof = bc.node.saturating_mul(3).saturating_add(bc.axis);
        if let Some(flag) = is_fixed.get_mut(dof) {
            *flag = true;
        }
        if let Some(val) = fixed_val.get_mut(dof) {
            *val = bc.value_m;
        }
    }

    let mut f_ext = vec![0.0; n_dof];
    for load in &model.loads {
        if load.node >= n_nodes {
            return Err(PhysicsError::IndexOutOfBounds {
                index: load.node,
                size: n_nodes,
            });
        }
        if !load.force_n.is_finite() {
            return Err(PhysicsError::NonFiniteValue { context: "nodal load" });
        }
        let base = load.node.saturating_mul(3);
        if let Some(fx) = f_ext.get_mut(base) {
            *fx += load.force_n.x;
        }
        if let Some(fy) = f_ext.get_mut(base.saturating_add(1)) {
            *fy += load.force_n.y;
        }
        if let Some(fz) = f_ext.get_mut(base.saturating_add(2)) {
            *fz += load.force_n.z;
        }
    }

    let mut free_map: Vec<Option<usize>> = vec![None; n_dof];
    let mut free_dofs = Vec::new();
    for (dof, &fixed) in is_fixed.iter().enumerate() {
        if !fixed {
            if let Some(slot) = free_map.get_mut(dof) {
                *slot = Some(free_dofs.len());
            }
            free_dofs.push(dof);
        }
    }
    let n_free = free_dofs.len();

    let mut k_ff_triplets = Vec::new();
    let mut f_ff = vec![0.0; n_free];
    for (fi, &gdof) in free_dofs.iter().enumerate() {
        if let (Some(slot), Some(&fv)) = (f_ff.get_mut(fi), f_ext.get(gdof)) {
            *slot = fv;
        }
        let (Some(&start), Some(&end)) = (
            k_global.row_ptr().get(gdof),
            k_global.row_ptr().get(gdof.saturating_add(1)),
        ) else {
            return Err(PhysicsError::IndexOutOfBounds { index: gdof, size: n_dof });
        };
        let (Some(cols), Some(vals)) = (
            k_global.col_idx().get(start..end),
            k_global.values().get(start..end),
        ) else {
            return Err(PhysicsError::IndexOutOfBounds {
                index: end,
                size: k_global.values().len(),
            });
        };
        for (&col, &val) in cols.iter().zip(vals.iter()) {
            match free_map.get(col).copied().flatten() {
                Some(fj) => k_ff_triplets.push((fi, fj, val)),
                None => {
                    let ud = fixed_val.get(col).copied().unwrap_or(0.0);
                    if let Some(slot) = f_ff.get_mut(fi) {
                        *slot -= val * ud;
                    }
                }
            }
        }
    }

    let k_ff = CsrMatrix::from_triplets(n_free, n_free, &k_ff_triplets)?;
    let solve_report = if n_free <= 128 {
        let dense = k_ff.to_dense()?;
        solve_dense(n_free, &dense, &f_ff, 1e-12)?
    } else {
        pcg_solve(&k_ff, &f_ff, tol, max_iter)?
    };

    let mut global_u = fixed_val;
    for (fi, &gdof) in free_dofs.iter().enumerate() {
        if let (Some(slot), Some(&uv)) = (global_u.get_mut(gdof), solve_report.solution.get(fi)) {
            *slot = uv;
        }
    }

    let mut displacements = Vec::with_capacity(n_nodes);
    let mut max_displacement_m = 0.0_f64;
    for node in 0..n_nodes {
        let base = node.saturating_mul(3);
        let d = Vec3::new(
            global_u.get(base).copied().unwrap_or(0.0),
            global_u.get(base.saturating_add(1)).copied().unwrap_or(0.0),
            global_u.get(base.saturating_add(2)).copied().unwrap_or(0.0),
        );
        let mag = d.norm();
        if mag > max_displacement_m {
            max_displacement_m = mag;
        }
        displacements.push(d);
    }

    let ku = k_global.matvec(&global_u)?;
    let mut reactions_n = Vec::with_capacity(n_nodes);
    let mut f_total = vec![0.0; n_dof];
    for node in 0..n_nodes {
        let base = node.saturating_mul(3);
        let mut r = [0.0; 3];
        for axis in 0..3 {
            let dof = base.saturating_add(axis);
            let f_val = f_ext.get(dof).copied().unwrap_or(0.0);
            let ku_val = ku.get(dof).copied().unwrap_or(0.0);
            let is_c = is_fixed.get(dof).copied().unwrap_or(false);
            let react = if is_c { ku_val - f_val } else { 0.0 };
            if let Some(slot) = r.get_mut(axis) {
                *slot = react;
            }
            if let Some(ft) = f_total.get_mut(dof) {
                *ft = f_val + react;
            }
        }
        let [rx, ry, rz] = r;
        reactions_n.push(Vec3::new(rx, ry, rz));
    }

    let mut element_results = Vec::with_capacity(model.elements.len());
    let mut min_safety_factor = f64::INFINITY;
    for (idx, elem) in model.elements.iter().enumerate() {
        let (dir, len) = validate_element(idx, elem, &model.nodes)?;
        let u0 = displacements.get(elem.n0).copied().unwrap_or(Vec3::ZERO);
        let u1 = displacements.get(elem.n1).copied().unwrap_or(Vec3::ZERO);
        let elongation = (u1 - u0).dot(dir);
        let axial_strain = elongation / len;
        let axial_stress_pa = elem.youngs_modulus_pa * axial_strain;
        let axial_force_n = axial_stress_pa * elem.area_m2;
        let abs_stress = axial_stress_pa.abs();
        let safety_factor = if abs_stress == 0.0 {
            f64::INFINITY
        } else {
            elem.yield_stress_pa / abs_stress
        };
        if safety_factor < min_safety_factor {
            min_safety_factor = safety_factor;
        }
        let strain_energy_j = 0.5 * axial_force_n * elongation;
        element_results.push(ElementResult {
            length_m: len,
            axial_strain,
            axial_stress_pa,
            axial_force_n,
            safety_factor,
            strain_energy_j,
        });
    }

    let internal_energy_j = 0.5 * dot(&global_u, &ku);
    let external_work_j = 0.5 * dot(&f_total, &global_u);
    let energy_balance_error = (internal_energy_j - external_work_j).abs();

    Ok(TrussSolution {
        displacements,
        global_u,
        element_results,
        internal_energy_j,
        external_work_j,
        energy_balance_error,
        min_safety_factor,
        max_displacement_m,
        reactions_n,
        solve_report,
    })
}
