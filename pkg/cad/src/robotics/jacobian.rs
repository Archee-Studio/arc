use std::collections::BTreeMap;

use arc_kernel::geom::{Transform3, Vec3};

use crate::robotics::error::RoboticsError;
use crate::robotics::inertia::sym_eigen_desc;
use crate::robotics::kinematics::{compute_poses_indexed, validate_config};
use crate::robotics::model::{JointKind, RobotModel};
use crate::robotics::validate::{ValidatedRobot, validate_robot};

const SINGULAR_EPS: f64 = 1e-12;
const FD_STEP: f64 = 1e-7;

#[derive(Debug, Clone, PartialEq)]
pub struct Jacobian {
    pub joint_names: Vec<String>,
    pub columns: Vec<[f64; 6]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SingularityReport {
    pub singular_values: Vec<f64>,
    pub min_singular_value: f64,
    pub max_singular_value: f64,
    pub condition_number: f64,
    pub yoshikawa: f64,
    pub linear_manipulability: f64,
    pub is_singular: bool,
}

fn collect_chain(
    model: &RobotModel,
    tree: &ValidatedRobot,
    end_link: &str,
) -> Result<(usize, Vec<usize>), RoboticsError> {
    let end_idx = tree
        .link_indices
        .get(end_link)
        .copied()
        .ok_or_else(|| RoboticsError::UnknownLink {
            joint: String::from("jacobian"),
            link: end_link.to_owned(),
        })?;
    let mut chain = Vec::new();
    let mut cur = end_idx;
    while let Some(j_idx) = tree.parent_joint.get(cur).copied().flatten() {
        chain.push(j_idx);
        let joint = model.joints.get(j_idx).ok_or(RoboticsError::NoRootLink)?;
        cur = tree
            .link_indices
            .get(&joint.parent)
            .copied()
            .ok_or_else(|| RoboticsError::UnknownLink {
                joint: joint.name.clone(),
                link: joint.parent.clone(),
            })?;
    }
    chain.reverse();
    Ok((end_idx, chain))
}

pub fn geometric_jacobian(
    model: &RobotModel,
    config: &BTreeMap<String, f64>,
    end_link: &str,
) -> Result<Jacobian, RoboticsError> {
    let tree = validate_robot(model)?;
    let poses = compute_poses_indexed(model, &tree, config, true)?;
    let (end_idx, chain) = collect_chain(model, &tree, end_link)?;
    let p_ee = poses
        .get(end_idx)
        .copied()
        .unwrap_or(Transform3::IDENTITY)
        .translation();

    let mut joint_names = Vec::new();
    let mut columns = Vec::new();
    for j_idx in chain {
        let joint = model.joints.get(j_idx).ok_or(RoboticsError::NoRootLink)?;
        if !joint.kind.is_actuated() {
            continue;
        }
        let p_idx = tree
            .link_indices
            .get(&joint.parent)
            .copied()
            .ok_or_else(|| RoboticsError::UnknownLink {
                joint: joint.name.clone(),
                link: joint.parent.clone(),
            })?;
        let parent_pose = poses.get(p_idx).copied().unwrap_or(Transform3::IDENTITY);
        let j_pose = parent_pose.compose(&joint.origin);
        let p_j = j_pose.translation();
        let z_j = j_pose.apply_vector(joint.axis).try_normalize()?;
        let (lin, ang) = match joint.kind {
            JointKind::Prismatic | JointKind::Planar => (z_j, Vec3::ZERO),
            JointKind::Fixed => (Vec3::ZERO, Vec3::ZERO),
            _ => (z_j.cross(p_ee - p_j), z_j),
        };
        joint_names.push(joint.name.clone());
        columns.push([lin.x, lin.y, lin.z, ang.x, ang.y, ang.z]);
    }

    Ok(Jacobian {
        joint_names,
        columns,
    })
}

fn so3_log_vec(r_delta: &Transform3) -> Vec3 {
    let [r0, r1, r2] = r_delta.rotation_rows();
    let trace = r0.x + r1.y + r2.z;
    let cos_th = (0.5 * (trace - 1.0)).clamp(-1.0, 1.0);
    let theta = cos_th.acos();
    let v = Vec3::new(r2.y - r1.z, r0.z - r2.x, r1.x - r0.y);
    if theta.abs() < 1e-8 {
        v.scale(0.5)
    } else {
        v.scale(theta / (2.0 * theta.sin()))
    }
}

pub fn numerical_jacobian(
    model: &RobotModel,
    config: &BTreeMap<String, f64>,
    end_link: &str,
) -> Result<Jacobian, RoboticsError> {
    let tree = validate_robot(model)?;
    validate_config(&tree, config)?;
    let (end_idx, chain) = collect_chain(model, &tree, end_link)?;
    let inv_2h = 0.5 / FD_STEP;
    let mut joint_names = Vec::new();
    let mut columns = Vec::new();

    for j_idx in chain {
        let joint = model.joints.get(j_idx).ok_or(RoboticsError::NoRootLink)?;
        if !joint.kind.is_actuated() {
            continue;
        }
        let base_q = config.get(&joint.name).copied().unwrap_or(0.0);
        let mut qp = config.clone();
        let mut qm = config.clone();
        qp.insert(joint.name.clone(), base_q + FD_STEP);
        qm.insert(joint.name.clone(), base_q - FD_STEP);
        let poses_p = compute_poses_indexed(model, &tree, &qp, false)?;
        let poses_m = compute_poses_indexed(model, &tree, &qm, false)?;
        let tp = poses_p.get(end_idx).copied().unwrap_or(Transform3::IDENTITY);
        let tm = poses_m.get(end_idx).copied().unwrap_or(Transform3::IDENTITY);
        let lin = (tp.translation() - tm.translation()).scale(inv_2h);
        let r_delta = tp.compose(&tm.inverse());
        let ang = so3_log_vec(&r_delta).scale(inv_2h);
        joint_names.push(joint.name.clone());
        columns.push([lin.x, lin.y, lin.z, ang.x, ang.y, ang.z]);
    }

    Ok(Jacobian {
        joint_names,
        columns,
    })
}

fn jjt_matrix<const N: usize>(jac: &Jacobian) -> [[f64; N]; N] {
    let mut jjt = [[0.0_f64; N]; N];
    for col in &jac.columns {
        for (r, rv) in jjt.iter_mut().enumerate() {
            let ci = col.get(r).copied().unwrap_or(0.0);
            for (c, cell) in rv.iter_mut().enumerate() {
                let cj = col.get(c).copied().unwrap_or(0.0);
                *cell += ci * cj;
            }
        }
    }
    jjt
}

#[must_use]
pub fn yoshikawa_manipulability(jac: &Jacobian) -> f64 {
    let eigs = sym_eigen_desc(jjt_matrix::<6>(jac));
    let mut prod = 1.0_f64;
    for e in eigs {
        if e <= 0.0 {
            return 0.0;
        }
        prod *= e;
    }
    prod.sqrt()
}

#[must_use]
pub fn linear_manipulability(jac: &Jacobian) -> f64 {
    let eigs = sym_eigen_desc(jjt_matrix::<3>(jac));
    let mut prod = 1.0_f64;
    for e in eigs {
        if e <= 0.0 {
            return 0.0;
        }
        prod *= e;
    }
    prod.sqrt()
}

#[must_use]
pub fn analyze_singularity(jac: &Jacobian, tol: f64) -> SingularityReport {
    let rank_cap = jac.columns.len().min(6);
    let eigs = sym_eigen_desc(jjt_matrix::<6>(jac));
    let mut singular_values = Vec::with_capacity(rank_cap);
    for e in eigs.iter().copied().take(rank_cap) {
        singular_values.push(e.max(0.0).sqrt());
    }
    let max_sv = singular_values.first().copied().unwrap_or(0.0);
    let min_sv = singular_values.last().copied().unwrap_or(0.0);
    let cond = if min_sv <= SINGULAR_EPS {
        f64::INFINITY
    } else {
        max_sv / min_sv
    };
    let thresh = if tol.is_finite() && tol > 0.0 {
        tol
    } else {
        SINGULAR_EPS
    };
    SingularityReport {
        singular_values,
        min_singular_value: min_sv,
        max_singular_value: max_sv,
        condition_number: cond,
        yoshikawa: yoshikawa_manipulability(jac),
        linear_manipulability: linear_manipulability(jac),
        is_singular: rank_cap == 0 || min_sv <= thresh,
    }
}
