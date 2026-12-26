use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::CaeError;
use crate::parts::{Frame, Id, SectionProperties};

mod balance;
mod skyline;

use balance::check_equilibrium;
use skyline::{
    Skyline, congruence_12, local_axes, local_stiffness_12, mat_vec_12, norm3, rotation_12,
};

const STATIONS: usize = 4;
const DENOISE_TOL: f64 = 1e-6;
const NUMERICAL_TOL: f64 = 1e-12;
const NOISE_PA: f64 = 1.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StationStress {
    pub at_m: f64,
    #[serde(rename = "axial_Pa")]
    pub axial_pa: f64,
    #[serde(rename = "bending_y_Pa")]
    pub bending_y_pa: f64,
    #[serde(rename = "bending_z_Pa")]
    pub bending_z_pa: f64,
    #[serde(rename = "shear_Pa")]
    pub shear_pa: f64,
    #[serde(rename = "torsion_Pa")]
    pub torsion_pa: f64,
    #[serde(rename = "von_mises_Pa")]
    pub von_mises_pa: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolvedMember {
    pub member: String,
    #[serde(rename = "sigma_max_Pa")]
    pub sigma_max_pa: f64,
    pub delta_max_m: f64,
    #[serde(default)]
    pub stress: Vec<StationStress>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SolvedReaction {
    pub node: String,
    #[serde(rename = "force_N")]
    pub force_n: [f64; 3],
    #[serde(rename = "moment_Nm", default)]
    pub moment_nm: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameSolution {
    pub load_case: String,
    pub elements_per_member: u32,
    pub members: Vec<SolvedMember>,
    pub delta_max_m: f64,
    pub delta_max_member: String,
    pub reactions: Vec<SolvedReaction>,
    #[serde(rename = "applied_N")]
    pub applied_n: [f64; 3],
    pub equilibrium_error: f64,
    pub refine_delta_change: f64,
    pub refine_sigma_change: f64,
}

struct SubElement {
    n1: usize,
    n2: usize,
    transform: [[f64; 12]; 12],
    local: [[f64; 12]; 12],
    global: [[f64; 12]; 12],
}

struct MemberMesh {
    id: String,
    length: f64,
    props: SectionProperties,
    nodes: Vec<usize>,
    elements: Vec<usize>,
}

struct BuiltMesh {
    total_dofs: usize,
    elements: Vec<SubElement>,
    meshes: Vec<MemberMesh>,
    restrained: Vec<bool>,
    support_nodes: Vec<usize>,
    load: Vec<f64>,
}

struct MeshRun {
    members: Vec<SolvedMember>,
    reactions: BTreeMap<usize, [f64; 6]>,
}

fn dof_map(n1: usize, n2: usize) -> [usize; 12] {
    let a = n1 * 6;
    let b = n2 * 6;
    [
        a,
        a + 1,
        a + 2,
        a + 3,
        a + 4,
        a + 5,
        b,
        b + 1,
        b + 2,
        b + 3,
        b + 4,
        b + 5,
    ]
}

fn end_station_stress(
    at_m: f64,
    [
        axial_n,
        shear_y_n,
        shear_z_n,
        twist_nm,
        moment_y_nm,
        moment_z_nm,
    ]: [f64; 6],
    mesh: &MemberMesh,
) -> Result<StationStress, CaeError> {
    let props = &mesh.props;
    let axial_pa = axial_n.abs() / props.area_m2;
    let bending_y_pa = moment_y_nm.abs() * props.cz_m / props.iy_m4;
    let bending_z_pa = moment_z_nm.abs() * props.cy_m / props.iz_m4;
    let bending_pa = if props.axisymmetric {
        bending_y_pa.hypot(bending_z_pa)
    } else {
        bending_y_pa + bending_z_pa
    };
    let shear_pa = (shear_y_n / props.shear_area_y_m2).hypot(shear_z_n / props.shear_area_z_m2);
    let normal = axial_pa + bending_pa;
    let torsion_pa = match props.twist_m3 {
        Some(modulus) => twist_nm.abs() / modulus,
        None if twist_nm.abs() * props.cy_m.max(props.cz_m) / props.j_m4
            <= NOISE_PA + (normal + shear_pa) * 1e-9 =>
        {
            0.0
        }
        None => {
            return Err(CaeError::Validation(format!(
                "member {} carries {:.3} N m of torque, and its wall is too thick for the thin-wall torsion formula; make the wall at most a fifth of the narrow side, or use a rect or pipe profile",
                mesh.id,
                twist_nm.abs()
            )));
        }
    };
    let across = shear_pa + torsion_pa;
    let von_mises_pa = (normal * normal + 3.0 * across * across).sqrt();
    Ok(StationStress {
        at_m,
        axial_pa,
        bending_y_pa,
        bending_z_pa,
        shear_pa,
        torsion_pa,
        von_mises_pa,
    })
}

fn build_mesh(
    frame: &Frame,
    load_case: &str,
    elements_per_member: u32,
) -> Result<BuiltMesh, CaeError> {
    if elements_per_member == 0 {
        return Err(CaeError::Validation(
            "elements_per_member must be at least 1".to_owned(),
        ));
    }
    let n_elem = usize::try_from(elements_per_member)
        .map_err(|conv_err| CaeError::Validation(format!("elements_per_member: {conv_err}")))?;
    let node_index: BTreeMap<&Id, usize> = frame
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (&n.id, i))
        .collect();
    let mut coords: Vec<[f64; 3]> = frame.nodes.iter().map(|n| n.at()).collect();
    let mut elements: Vec<SubElement> = Vec::with_capacity(frame.members.len() * n_elem);
    let mut meshes: Vec<MemberMesh> = Vec::with_capacity(frame.members.len());
    for member in &frame.members {
        let i1 = *node_index
            .get(&member.n1)
            .ok_or_else(|| CaeError::Validation(format!("unknown node {}", member.n1)))?;
        let i2 = *node_index
            .get(&member.n2)
            .ok_or_else(|| CaeError::Validation(format!("unknown node {}", member.n2)))?;
        let p1 = coords.get(i1).copied().unwrap_or([0.0; 3]);
        let p2 = coords.get(i2).copied().unwrap_or([0.0; 3]);
        let axis = [p2[0] - p1[0], p2[1] - p1[1], p2[2] - p1[2]];
        let length = norm3(axis);
        if !length.is_finite() || length <= 0.0 {
            return Err(CaeError::Validation(format!(
                "member {} has zero or non-finite length",
                member.id
            )));
        }
        let material = frame
            .material(&member.material)
            .ok_or_else(|| CaeError::Validation(format!("unknown material {}", member.material)))?;
        let section = frame
            .section(&member.section)
            .ok_or_else(|| CaeError::Validation(format!("unknown section {}", member.section)))?;
        let props = section.properties()?;
        let transform = rotation_12(local_axes(axis, member.normal));
        let le = length / f64::from(elements_per_member);
        let local = local_stiffness_12(
            le,
            member.kind,
            member.theory,
            material.e_pa,
            material.shear_pa(),
            &props,
        );
        let global = congruence_12(&transform, &local);
        let mut chain = Vec::with_capacity(n_elem + 1);
        chain.push(i1);
        for k in 1..n_elem {
            let t = f64::from(u32::try_from(k).unwrap_or(0)) / f64::from(elements_per_member);
            let idx = coords.len();
            coords.push([
                p1[0] + t * axis[0],
                p1[1] + t * axis[1],
                p1[2] + t * axis[2],
            ]);
            chain.push(idx);
        }
        chain.push(i2);
        let mut elem_ids = Vec::with_capacity(n_elem);
        for pair in chain.windows(2) {
            if let [a, b] = pair {
                let id = elements.len();
                elements.push(SubElement {
                    n1: *a,
                    n2: *b,
                    transform,
                    local,
                    global,
                });
                elem_ids.push(id);
            }
        }
        meshes.push(MemberMesh {
            id: member.id.as_str().to_owned(),
            length,
            props,
            nodes: chain,
            elements: elem_ids,
        });
    }
    let total_dofs = coords.len() * 6;
    let mut restrained = vec![false; total_dofs];
    let mut support_nodes = Vec::new();
    for support in frame.supports.as_deref().unwrap_or(&[]) {
        let n_idx = *node_index.get(&support.node).ok_or_else(|| {
            CaeError::Validation(format!("unknown support node {}", support.node))
        })?;
        support_nodes.push(n_idx);
        for dof in &support.dofs {
            if let Some(slot) = restrained.get_mut(n_idx * 6 + dof.index()) {
                *slot = true;
            }
        }
    }
    let mut load = vec![0.0; total_dofs];
    let selected = frame
        .load_cases
        .as_deref()
        .and_then(|cases| cases.iter().find(|c| c.id.as_str() == load_case))
        .ok_or_else(|| CaeError::UnknownCase(load_case.to_owned()))?;
    for nodal in &selected.loads {
        let n_idx = *node_index
            .get(&nodal.node)
            .ok_or_else(|| CaeError::Validation(format!("unknown load node {}", nodal.node)))?;
        for (comp, value) in nodal.components().into_iter().enumerate() {
            if let Some(slot) = load.get_mut(n_idx * 6 + comp) {
                *slot += value;
            }
        }
    }
    Ok(BuiltMesh {
        total_dofs,
        elements,
        meshes,
        restrained,
        support_nodes,
        load,
    })
}

fn solve_displacements(built: &BuiltMesh) -> Result<Vec<f64>, CaeError> {
    let mut global_to_free: Vec<Option<usize>> = vec![None; built.total_dofs];
    let mut free_to_global: Vec<usize> = Vec::with_capacity(built.total_dofs);
    for (g, &fixed) in built.restrained.iter().enumerate() {
        if !fixed {
            if let Some(slot) = global_to_free.get_mut(g) {
                *slot = Some(free_to_global.len());
            }
            free_to_global.push(g);
        }
    }
    let n_free = free_to_global.len();
    let mut first_col: Vec<usize> = (0..n_free).collect();
    for elem in &built.elements {
        let map = dof_map(elem.n1, elem.n2);
        let mut free_dofs = [usize::MAX; 12];
        let mut count = 0usize;
        let mut min_dof = usize::MAX;
        for g in map {
            if let Some(Some(f)) = global_to_free.get(g) {
                if let Some(slot) = free_dofs.get_mut(count) {
                    *slot = *f;
                }
                count += 1;
                if *f < min_dof {
                    min_dof = *f;
                }
            }
        }
        for f in free_dofs.iter().take(count) {
            if let Some(slot) = first_col.get_mut(*f)
                && min_dof < *slot
            {
                *slot = min_dof;
            }
        }
    }
    let mut skyline = Skyline::from_profile(first_col);
    for elem in &built.elements {
        let map = dof_map(elem.n1, elem.n2);
        for (global_row, g_row) in elem.global.iter().zip(map) {
            let Some(Some(f_row)) = global_to_free.get(g_row) else {
                continue;
            };
            for (&val, g_col) in global_row.iter().zip(map) {
                let Some(Some(f_col)) = global_to_free.get(g_col) else {
                    continue;
                };
                if *f_row >= *f_col {
                    skyline.add_lower(*f_row, *f_col, val);
                }
            }
        }
    }
    let rhs: Vec<f64> = free_to_global
        .iter()
        .map(|g| built.load.get(*g).copied().unwrap_or(0.0))
        .collect();
    let reduced_sol = if n_free == 0 {
        Vec::new()
    } else {
        skyline.factor_in_place()?;
        skyline.solve_factored(&rhs)?
    };
    let mut displacements = vec![0.0; built.total_dofs];
    for (local, &global) in free_to_global.iter().enumerate() {
        if let Some(slot) = displacements.get_mut(global) {
            *slot = reduced_sol.get(local).copied().unwrap_or(0.0);
        }
    }
    Ok(displacements)
}

fn solve_mesh(
    frame: &Frame,
    load_case: &str,
    elements_per_member: u32,
) -> Result<MeshRun, CaeError> {
    let built = build_mesh(frame, load_case, elements_per_member)?;
    let displacements = solve_displacements(&built)?;
    let mut internal = vec![0.0; built.total_dofs];
    let mut elem_forces: Vec<[f64; 12]> = Vec::with_capacity(built.elements.len());
    for elem in &built.elements {
        let map = dof_map(elem.n1, elem.n2);
        let mut u_global = [0.0; 12];
        for (dst, g) in u_global.iter_mut().zip(map) {
            *dst = displacements.get(g).copied().unwrap_or(0.0);
        }
        let u_local = mat_vec_12(&elem.transform, &u_global);
        let f_local = mat_vec_12(&elem.local, &u_local);
        let f_global = mat_vec_12(&elem.global, &u_global);
        for (g, fg) in map.into_iter().zip(f_global) {
            if let Some(slot) = internal.get_mut(g) {
                *slot += fg;
            }
        }
        elem_forces.push(f_local);
    }
    let mut reactions = BTreeMap::new();
    for &n_idx in &built.support_nodes {
        let base = n_idx * 6;
        let mut wrench = [0.0; 6];
        for (axis, slot) in wrench.iter_mut().enumerate() {
            let dof = base + axis;
            if built.restrained.get(dof).copied().unwrap_or(false) {
                *slot = internal.get(dof).copied().unwrap_or(0.0)
                    - built.load.get(dof).copied().unwrap_or(0.0);
            }
        }
        reactions.insert(n_idx, wrench);
    }
    let members = extract_members(
        &built.meshes,
        &displacements,
        &elem_forces,
        elements_per_member,
    )?;
    Ok(MeshRun { members, reactions })
}

fn extract_members(
    meshes: &[MemberMesh],
    displacements: &[f64],
    elem_forces: &[[f64; 12]],
    elements_per_member: u32,
) -> Result<Vec<SolvedMember>, CaeError> {
    let mut members = Vec::with_capacity(meshes.len());
    for mesh in meshes {
        let mut delta_max_m = 0.0_f64;
        for &n_idx in &mesh.nodes {
            let base = n_idx * 6;
            let ux = displacements.get(base).copied().unwrap_or(0.0);
            let uy = displacements.get(base + 1).copied().unwrap_or(0.0);
            let uz = displacements.get(base + 2).copied().unwrap_or(0.0);
            delta_max_m = delta_max_m.max(norm3([ux, uy, uz]));
        }
        let le = mesh.length / f64::from(elements_per_member);
        let mut samples = Vec::with_capacity(mesh.elements.len() + 1);
        let mut sigma_max_pa = 0.0_f64;
        for (idx, &e_id) in mesh.elements.iter().enumerate() {
            let fl = elem_forces.get(e_id).copied().unwrap_or([0.0; 12]);
            let x_start = le * f64::from(u32::try_from(idx).unwrap_or(0));
            let [fx, fy, fz, mx, my, mz, rest @ ..] = fl;
            let s0 = end_station_stress(x_start, [-fx, -fy, -fz, -mx, -my, -mz], mesh)?;
            sigma_max_pa = sigma_max_pa.max(s0.von_mises_pa);
            if idx == 0 {
                samples.push(s0);
            }
            let s1 = end_station_stress(x_start + le, rest, mesh)?;
            sigma_max_pa = sigma_max_pa.max(s1.von_mises_pa);
            samples.push(s1);
        }
        let mut stress = Vec::with_capacity(STATIONS);
        for idx in 0..STATIONS {
            let target_x = mesh.length * f64::from(u32::try_from(idx).unwrap_or(0))
                / f64::from(u32::try_from(STATIONS - 1).unwrap_or(1));
            if let Some(nearest) = samples.iter().min_by(|a, b| {
                (a.at_m - target_x)
                    .abs()
                    .total_cmp(&(b.at_m - target_x).abs())
            }) {
                let mut picked = nearest.clone();
                picked.at_m = target_x;
                stress.push(picked);
            }
        }
        members.push(SolvedMember {
            member: mesh.id.clone(),
            sigma_max_pa,
            delta_max_m,
            stress,
        });
    }
    Ok(members)
}

fn denoise(force: [f64; 3], scale: f64) -> [f64; 3] {
    let tol = DENOISE_TOL * scale;
    [
        if force[0].abs() < tol { 0.0 } else { force[0] },
        if force[1].abs() < tol { 0.0 } else { force[1] },
        if force[2].abs() < tol { 0.0 } else { force[2] },
    ]
}

pub(crate) fn solve_frame_refined(
    frame: &Frame,
    load_case: &str,
    elements_per_member: u32,
) -> Result<FrameSolution, CaeError> {
    let coarse = solve_mesh(frame, load_case, elements_per_member)?;
    let fine = solve_mesh(frame, load_case, elements_per_member.saturating_mul(2))?;
    let peak = fine
        .members
        .iter()
        .max_by(|a, b| a.delta_max_m.total_cmp(&b.delta_max_m))
        .ok_or_else(|| CaeError::Validation("frame has no members".to_owned()))?;
    let coarse_delta = coarse
        .members
        .iter()
        .map(|m| m.delta_max_m)
        .fold(0.0_f64, f64::max);
    let refine_delta_change =
        (peak.delta_max_m - coarse_delta).abs() / peak.delta_max_m.max(NUMERICAL_TOL);
    let sigma_ref = fine
        .members
        .iter()
        .map(|m| m.sigma_max_pa)
        .fold(1.0_f64, f64::max);
    let refine_sigma_change = fine
        .members
        .iter()
        .zip(&coarse.members)
        .map(|(f, c)| (f.sigma_max_pa - c.sigma_max_pa).abs() / sigma_ref)
        .fold(0.0_f64, f64::max);
    let selected = frame
        .load_cases
        .as_deref()
        .and_then(|cases| cases.iter().find(|c| c.id.as_str() == load_case))
        .ok_or_else(|| CaeError::UnknownCase(load_case.to_owned()))?;
    let balance = check_equilibrium(frame, &selected.loads, &fine.reactions);
    let reactions: Vec<SolvedReaction> = fine
        .reactions
        .iter()
        .filter_map(|(&idx, &wrench)| {
            frame.nodes.get(idx).map(|node| SolvedReaction {
                node: node.id.as_str().to_owned(),
                force_n: denoise([wrench[0], wrench[1], wrench[2]], balance.force_scale),
                moment_nm: denoise([wrench[3], wrench[4], wrench[5]], balance.moment_scale),
            })
        })
        .collect();
    Ok(FrameSolution {
        load_case: load_case.to_owned(),
        elements_per_member,
        delta_max_m: peak.delta_max_m,
        delta_max_member: peak.member.clone(),
        members: fine.members,
        reactions,
        applied_n: balance.applied_n,
        equilibrium_error: balance.error,
        refine_delta_change,
        refine_sigma_change,
    })
}
