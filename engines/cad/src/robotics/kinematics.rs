use std::collections::BTreeMap;

use arc_kernel::geom::{Transform3, Vec3};
use arc_kernel::math::Interval;

use crate::robotics::error::RoboticsError;
use crate::robotics::model::{JointKind, Payload, RobotModel};
use crate::robotics::validate::{ValidatedRobot, validate_robot};

const LIMIT_EPS: f64 = 1e-9;

#[derive(Debug, Clone, PartialEq)]
pub struct TorqueMargin {
    pub required_nm: f64,
    pub limit_nm: f64,
    pub utilization: f64,
    pub utilization_bound: Interval,
    pub within_limit: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GravityReport {
    pub joint_torques_nm: BTreeMap<String, f64>,
    pub safety_margins: BTreeMap<String, TorqueMargin>,
    pub all_within_limits: bool,
}

pub(crate) fn validate_config(
    tree: &ValidatedRobot,
    config: &BTreeMap<String, f64>,
) -> Result<(), RoboticsError> {
    for (name, val) in config {
        if !tree.joint_indices.contains_key(name) {
            return Err(RoboticsError::UnknownJointInConfig {
                joint: name.clone(),
            });
        }
        if !val.is_finite() {
            return Err(RoboticsError::NonFiniteConfig {
                joint: name.clone(),
                value: *val,
            });
        }
    }
    Ok(())
}

fn joint_motion(kind: JointKind, axis: Vec3, q: f64) -> Result<Transform3, RoboticsError> {
    match kind {
        JointKind::Fixed => Ok(Transform3::IDENTITY),
        JointKind::Revolute
        | JointKind::Continuous
        | JointKind::Universal
        | JointKind::Spherical => Ok(Transform3::from_axis_angle(axis, q, Vec3::ZERO)?),
        JointKind::Prismatic | JointKind::Planar => {
            let dir = axis.try_normalize()?;
            Ok(Transform3::from_translation(dir.scale(q))?)
        }
    }
}

pub(crate) fn compute_poses_indexed(
    model: &RobotModel,
    tree: &ValidatedRobot,
    config: &BTreeMap<String, f64>,
    check_limits: bool,
) -> Result<Vec<Transform3>, RoboticsError> {
    validate_config(tree, config)?;
    let mut poses = vec![Transform3::IDENTITY; tree.link_count];

    for l_idx in tree.topo_order.iter().copied() {
        let Some(j_idx) = tree.parent_joint.get(l_idx).copied().flatten() else {
            if let Some(slot) = poses.get_mut(l_idx) {
                *slot = Transform3::IDENTITY;
            }
            continue;
        };
        let joint = model.joints.get(j_idx).ok_or(RoboticsError::NoRootLink)?;
        let p_idx = tree
            .link_indices
            .get(&joint.parent)
            .copied()
            .ok_or_else(|| RoboticsError::UnknownLink {
                joint: joint.name.clone(),
                link: joint.parent.clone(),
            })?;
        let q = config.get(&joint.name).copied().unwrap_or(0.0);
        if check_limits && joint.kind.is_bounded_1dof() {
            let limits = joint
                .limits
                .ok_or_else(|| RoboticsError::MissingJointLimits {
                    joint: joint.name.clone(),
                })?;
            if q < limits.lower - LIMIT_EPS || q > limits.upper + LIMIT_EPS {
                return Err(RoboticsError::JointLimitExceeded {
                    joint: joint.name.clone(),
                    value: q,
                    lower: limits.lower,
                    upper: limits.upper,
                });
            }
        }
        let motion = joint_motion(joint.kind, joint.axis, q)?;
        let parent_pose = poses.get(p_idx).copied().unwrap_or(Transform3::IDENTITY);
        let child_pose = parent_pose.compose(&joint.origin).compose(&motion);
        if let Some(slot) = poses.get_mut(l_idx) {
            *slot = child_pose;
        }
    }
    Ok(poses)
}

pub fn forward_kinematics(
    model: &RobotModel,
    config: &BTreeMap<String, f64>,
) -> Result<BTreeMap<String, Transform3>, RoboticsError> {
    let tree = validate_robot(model)?;
    let poses = compute_poses_indexed(model, &tree, config, true)?;
    let mut out = BTreeMap::new();
    for (link, pose) in model.links.iter().zip(poses) {
        out.insert(link.name.clone(), pose);
    }
    Ok(out)
}

pub fn gravity_torques(
    model: &RobotModel,
    config: &BTreeMap<String, f64>,
    gravity_world: Vec3,
    payload: Option<&Payload>,
) -> Result<GravityReport, RoboticsError> {
    if !gravity_world.is_finite() {
        return Err(RoboticsError::InvalidGravity);
    }
    let tree = validate_robot(model)?;
    let poses = compute_poses_indexed(model, &tree, config, true)?;
    let mut forces = vec![Vec3::ZERO; tree.link_count];
    let mut moments = vec![Vec3::ZERO; tree.link_count];

    for (idx, link) in model.links.iter().enumerate() {
        if let Some(inertial) = &link.inertial {
            let f = gravity_world.scale(-inertial.mass_kg);
            let pose = poses.get(idx).copied().unwrap_or(Transform3::IDENTITY);
            let r = pose.apply_vector(inertial.com);
            if let Some(fs) = forces.get_mut(idx) {
                *fs = *fs + f;
            }
            if let Some(ms) = moments.get_mut(idx) {
                *ms = *ms + r.cross(f);
            }
        }
    }

    if let Some(pl) = payload {
        if !pl.mass_kg.is_finite() || pl.mass_kg < 0.0 || !pl.com_offset.is_finite() {
            return Err(RoboticsError::InvalidPayload {
                mass_kg: pl.mass_kg,
            });
        }
        let pl_idx = tree
            .link_indices
            .get(&pl.link)
            .copied()
            .ok_or_else(|| RoboticsError::UnknownLink {
                joint: String::from("payload"),
                link: pl.link.clone(),
            })?;
        let f = gravity_world.scale(-pl.mass_kg);
        let pose = poses.get(pl_idx).copied().unwrap_or(Transform3::IDENTITY);
        let r = pose.apply_vector(pl.com_offset);
        if let Some(fs) = forces.get_mut(pl_idx) {
            *fs = *fs + f;
        }
        if let Some(ms) = moments.get_mut(pl_idx) {
            *ms = *ms + r.cross(f);
        }
    }

    let mut joint_torques_nm = BTreeMap::new();
    let mut safety_margins = BTreeMap::new();
    let mut all_within_limits = true;

    for l_idx in tree.topo_order.iter().rev().copied() {
        let Some(j_idx) = tree.parent_joint.get(l_idx).copied().flatten() else {
            continue;
        };
        let joint = model.joints.get(j_idx).ok_or(RoboticsError::NoRootLink)?;
        let p_idx = tree
            .link_indices
            .get(&joint.parent)
            .copied()
            .ok_or_else(|| RoboticsError::UnknownLink {
                joint: joint.name.clone(),
                link: joint.parent.clone(),
            })?;
        let child_f = forces.get(l_idx).copied().unwrap_or(Vec3::ZERO);
        let child_m = moments.get(l_idx).copied().unwrap_or(Vec3::ZERO);
        let parent_pose = poses.get(p_idx).copied().unwrap_or(Transform3::IDENTITY);
        let child_pose = poses.get(l_idx).copied().unwrap_or(Transform3::IDENTITY);

        if joint.kind.is_actuated() {
            let j_pose = parent_pose.compose(&joint.origin);
            let axis_w = j_pose.apply_vector(joint.axis);
            let tau = match joint.kind {
                JointKind::Prismatic | JointKind::Planar => child_f.dot(axis_w),
                JointKind::Fixed => 0.0,
                _ => child_m.dot(axis_w),
            };
            let limits = joint
                .limits
                .ok_or_else(|| RoboticsError::MissingJointLimits {
                    joint: joint.name.clone(),
                })?;
            let tau_abs = tau.abs();
            let utilization_bound =
                Interval::point(tau_abs)?.try_div(Interval::point(limits.effort_nm)?)?;
            let within_limit = utilization_bound.hi() <= 1.0 + LIMIT_EPS;
            if !within_limit {
                all_within_limits = false;
            }
            joint_torques_nm.insert(joint.name.clone(), tau);
            safety_margins.insert(
                joint.name.clone(),
                TorqueMargin {
                    required_nm: tau,
                    limit_nm: limits.effort_nm,
                    utilization: tau_abs / limits.effort_nm,
                    utilization_bound,
                    within_limit,
                },
            );
        }

        let d = child_pose.translation() - parent_pose.translation();
        if let Some(pf) = forces.get_mut(p_idx) {
            *pf = *pf + child_f;
        }
        if let Some(pm) = moments.get_mut(p_idx) {
            *pm = *pm + child_m + d.cross(child_f);
        }
    }

    Ok(GravityReport {
        joint_torques_nm,
        safety_margins,
        all_within_limits,
    })
}

pub fn check_gravity_torque_margins(
    model: &RobotModel,
    config: &BTreeMap<String, f64>,
    gravity_world: Vec3,
    payload: Option<&Payload>,
) -> Result<GravityReport, RoboticsError> {
    let report = gravity_torques(model, config, gravity_world, payload)?;
    for (joint, margin) in &report.safety_margins {
        if !margin.within_limit {
            return Err(RoboticsError::TorqueLimitExceeded {
                joint: joint.clone(),
                required_nm: margin.required_nm,
                limit_nm: margin.limit_nm,
            });
        }
    }
    Ok(report)
}
