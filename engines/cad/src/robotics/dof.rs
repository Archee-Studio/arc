use crate::robotics::error::RoboticsError;
use crate::robotics::model::{JointKind, RobotModel};
use crate::robotics::validate::validate_robot;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MechanismClass {
    Overconstrained,
    FullyActuated,
    Underactuated,
    Overactuated,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MobilityWarning {
    Overconstrained { mobility: i64 },
    Underactuated { mobility: i64, actuators: usize },
    RedundantActuation { mobility: i64, actuators: usize },
    ClosedLoopDetected { independent_loops: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JointDofEntry {
    pub name: String,
    pub kind_label: &'static str,
    pub dof: usize,
    pub actuated: bool,
    pub is_loop_closure: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MobilityReport {
    pub body_count: usize,
    pub tree_joint_count: usize,
    pub loop_constraint_count: usize,
    pub total_joint_count: usize,
    pub independent_loops: usize,
    pub total_joint_dof: usize,
    pub constraint_dof_removed: usize,
    pub mobility: i64,
    pub actuated_joint_dof: usize,
    pub tendon_actuator_count: usize,
    pub total_actuators: usize,
    pub class: MechanismClass,
    pub warnings: Vec<MobilityWarning>,
    pub joints: Vec<JointDofEntry>,
}

fn usize_to_i64(val: usize) -> i64 {
    i64::try_from(val).unwrap_or(i64::MAX)
}

pub fn analyze_mobility(model: &RobotModel) -> Result<MobilityReport, RoboticsError> {
    let _tree = validate_robot(model)?;

    let body_count = model.links.len();
    let tree_joint_count = model.joints.len();
    let loop_constraint_count = model.loop_constraints.len();
    let total_joint_count = tree_joint_count.saturating_add(loop_constraint_count);
    let independent_loops = total_joint_count.saturating_sub(body_count.saturating_sub(1));

    let mut total_joint_dof = 0_usize;
    let mut sum_f = 0_usize;
    let mut actuated_joint_dof = 0_usize;
    let mut has_explicit_actuators = false;
    let mut joints = Vec::with_capacity(total_joint_count);

    for j in &model.joints {
        if j.actuator.is_some() {
            has_explicit_actuators = true;
            break;
        }
    }
    let tendon_actuator_count = model
        .tendons
        .iter()
        .filter(|t| t.actuator_force_n > 0.0)
        .count();
    let use_explicit_mode = has_explicit_actuators || tendon_actuator_count > 0;

    for j in &model.joints {
        let dof = j.kind.dof();
        total_joint_dof = total_joint_dof.saturating_add(dof);
        sum_f = sum_f.saturating_add(dof);
        let actuated = if use_explicit_mode {
            j.actuator.is_some()
        } else {
            j.kind != JointKind::Fixed && j.limits.is_some()
        };
        if actuated {
            actuated_joint_dof = actuated_joint_dof.saturating_add(dof);
        }
        joints.push(JointDofEntry {
            name: j.name.clone(),
            kind_label: j.kind.as_sdf_str(),
            dof,
            actuated,
            is_loop_closure: false,
        });
    }

    let mut constraint_dof_removed = 0_usize;
    for lc in &model.loop_constraints {
        let f_loop = lc.joint_dof();
        sum_f = sum_f.saturating_add(f_loop);
        constraint_dof_removed = constraint_dof_removed.saturating_add(lc.removed_dof());
        let label = match f_loop {
            3 => "loop_spherical",
            0 => "loop_weld",
            _ => "loop_distance",
        };
        joints.push(JointDofEntry {
            name: lc.name().to_owned(),
            kind_label: label,
            dof: f_loop,
            actuated: false,
            is_loop_closure: true,
        });
    }

    let n = usize_to_i64(body_count);
    let j = usize_to_i64(total_joint_count);
    let f = usize_to_i64(sum_f);
    let mobility = 6 * (n - 1 - j) + f;

    let total_actuators = actuated_joint_dof.saturating_add(tendon_actuator_count);
    let act_i64 = usize_to_i64(total_actuators);
    let mut warnings = Vec::new();

    if independent_loops > 0 {
        warnings.push(MobilityWarning::ClosedLoopDetected { independent_loops });
    }

    let class = if mobility <= 0 {
        warnings.push(MobilityWarning::Overconstrained { mobility });
        MechanismClass::Overconstrained
    } else if act_i64 < mobility {
        warnings.push(MobilityWarning::Underactuated {
            mobility,
            actuators: total_actuators,
        });
        MechanismClass::Underactuated
    } else if act_i64 > mobility {
        warnings.push(MobilityWarning::RedundantActuation {
            mobility,
            actuators: total_actuators,
        });
        MechanismClass::Overactuated
    } else {
        MechanismClass::FullyActuated
    };

    Ok(MobilityReport {
        body_count,
        tree_joint_count,
        loop_constraint_count,
        total_joint_count,
        independent_loops,
        total_joint_dof,
        constraint_dof_removed,
        mobility,
        actuated_joint_dof,
        tendon_actuator_count,
        total_actuators,
        class,
        warnings,
        joints,
    })
}
