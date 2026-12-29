use std::collections::{BTreeMap, VecDeque};

use crate::robotics::error::RoboticsError;
use crate::robotics::inertia::validate_inertia;
use crate::robotics::model::{Joint, JointKind, RobotModel};
use crate::robotics::validate_extras::{validate_actuator, validate_sites_and_extras, validate_visual_geom};

const AXIS_NORM_EPS: f64 = 1e-6;
const PARALLEL_CROSS_EPS: f64 = 1e-4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedRobot {
    pub(crate) root_index: usize,
    pub(crate) root_name: String,
    pub(crate) link_indices: BTreeMap<String, usize>,
    pub(crate) joint_indices: BTreeMap<String, usize>,
    pub(crate) site_indices: BTreeMap<String, usize>,
    pub(crate) link_sites: Vec<Vec<usize>>,
    pub(crate) parent_joint: Vec<Option<usize>>,
    pub(crate) child_ptr: Vec<usize>,
    pub(crate) child_col: Vec<usize>,
    pub(crate) topo_order: Vec<usize>,
    pub(crate) link_count: usize,
    pub(crate) joint_count: usize,
}

impl ValidatedRobot {
    #[must_use]
    pub fn root_link(&self) -> &str {
        &self.root_name
    }

    #[must_use]
    pub const fn link_count(&self) -> usize {
        self.link_count
    }

    #[must_use]
    pub const fn joint_count(&self) -> usize {
        self.joint_count
    }

    #[must_use]
    pub fn child_joints(&self, link_idx: usize) -> &[usize] {
        let Some(start) = self.child_ptr.get(link_idx).copied() else {
            return &[];
        };
        let Some(end) = self.child_ptr.get(link_idx + 1).copied() else {
            return &[];
        };
        self.child_col.get(start..end).unwrap_or(&[])
    }

    #[must_use]
    pub fn sites_on_link(&self, link_idx: usize) -> &[usize] {
        self.link_sites.get(link_idx).map_or(&[], Vec::as_slice)
    }
}

fn validate_joint(joint: &Joint) -> Result<(), RoboticsError> {
    if joint.name.trim().is_empty() {
        return Err(RoboticsError::EmptyName {
            field: "joint.name",
        });
    }
    if joint.parent.trim().is_empty() {
        return Err(RoboticsError::EmptyName {
            field: "joint.parent",
        });
    }
    if joint.child.trim().is_empty() {
        return Err(RoboticsError::EmptyName {
            field: "joint.child",
        });
    }
    if joint.kind.is_actuated() {
        if !joint.axis.is_finite() || (joint.axis.norm() - 1.0).abs() > AXIS_NORM_EPS {
            return Err(RoboticsError::InvalidJointAxis {
                joint: joint.name.clone(),
                detail: "axis must be a finite unit vector",
            });
        }
        if joint.kind == JointKind::Universal {
            let sec = joint
                .secondary_axis
                .ok_or_else(|| RoboticsError::InvalidJointAxis {
                    joint: joint.name.clone(),
                    detail: "universal joint requires secondary_axis",
                })?;
            if !sec.is_finite() || (sec.norm() - 1.0).abs() > AXIS_NORM_EPS {
                return Err(RoboticsError::InvalidJointAxis {
                    joint: joint.name.clone(),
                    detail: "secondary_axis must be a finite unit vector",
                });
            }
            if joint.axis.cross(sec).norm() <= PARALLEL_CROSS_EPS {
                return Err(RoboticsError::InvalidJointAxis {
                    joint: joint.name.clone(),
                    detail: "universal joint axes must not be parallel",
                });
            }
        }
        if let Some(lim) = joint.limits {
            if !lim.effort_nm.is_finite() || lim.effort_nm <= 0.0 {
                return Err(RoboticsError::InvalidJointLimits {
                    joint: joint.name.clone(),
                    detail: "effort_nm must be finite and positive",
                });
            }
            if !lim.velocity_rad_s.is_finite() || lim.velocity_rad_s <= 0.0 {
                return Err(RoboticsError::InvalidJointLimits {
                    joint: joint.name.clone(),
                    detail: "velocity_rad_s must be finite and positive",
                });
            }
            if joint.kind.is_bounded_1dof()
                && (!lim.lower.is_finite() || !lim.upper.is_finite() || lim.lower >= lim.upper)
            {
                return Err(RoboticsError::InvalidJointLimits {
                    joint: joint.name.clone(),
                    detail: "lower must be finite and strictly less than upper",
                });
            }
        } else if joint.kind.is_bounded_1dof() {
            return Err(RoboticsError::MissingJointLimits {
                joint: joint.name.clone(),
            });
        }
        if let Some(act) = &joint.actuator {
            validate_actuator(&joint.name, act)?;
        }
    }
    Ok(())
}

fn build_csr_children(
    n_links: usize,
    joint_parents: &[usize],
    joints: &[Joint],
) -> (Vec<usize>, Vec<usize>) {
    let mut counts = vec![0_usize; n_links];
    for p in joint_parents.iter().copied() {
        if let Some(slot) = counts.get_mut(p) {
            *slot = slot.saturating_add(1);
        }
    }
    let mut child_ptr = Vec::with_capacity(n_links + 1);
    let mut acc = 0_usize;
    child_ptr.push(0);
    for c in counts {
        acc = acc.saturating_add(c);
        child_ptr.push(acc);
    }
    let mut cursor = child_ptr
        .get(..n_links)
        .map_or_else(Vec::new, <[usize]>::to_vec);
    let mut child_col = vec![0_usize; joints.len()];
    for (j_idx, p_idx) in joint_parents.iter().copied().enumerate() {
        if let Some(pos) = cursor.get_mut(p_idx) {
            if let Some(out) = child_col.get_mut(*pos) {
                *out = j_idx;
            }
            *pos = pos.saturating_add(1);
        }
    }
    for l_idx in 0..n_links {
        let start = child_ptr.get(l_idx).copied().unwrap_or(0);
        let end = child_ptr.get(l_idx + 1).copied().unwrap_or(0);
        if let Some(slice) = child_col.get_mut(start..end) {
            slice.sort_by(|a, b| {
                let na = joints.get(*a).map_or("", |j| j.name.as_str());
                let nb = joints.get(*b).map_or("", |j| j.name.as_str());
                na.cmp(nb)
            });
        }
    }
    (child_ptr, child_col)
}

pub fn validate_robot(model: &RobotModel) -> Result<ValidatedRobot, RoboticsError> {
    if model.name.trim().is_empty() {
        return Err(RoboticsError::EmptyName {
            field: "robot.name",
        });
    }
    if model.name.contains('/')
        || model.name.contains('\\')
        || model.name.contains("..")
        || model.name.chars().any(char::is_control)
    {
        return Err(RoboticsError::InvalidPath {
            path: model.name.clone(),
        });
    }
    let n_links = model.links.len();
    if n_links == 0 {
        return Err(RoboticsError::NoLinks);
    }

    let mut link_indices = BTreeMap::new();
    for (idx, link) in model.links.iter().enumerate() {
        if link.name.trim().is_empty() {
            return Err(RoboticsError::EmptyName { field: "link.name" });
        }
        if link_indices.insert(link.name.clone(), idx).is_some() {
            return Err(RoboticsError::DuplicateName {
                kind: "link",
                name: link.name.clone(),
            });
        }
        if let Some(inertial) = &link.inertial {
            validate_inertia(&link.name, inertial)?;
        }
        if let Some(vis) = &link.visual {
            validate_visual_geom(&link.name, &vis.geom)?;
        }
        if let Some(col) = &link.collision {
            validate_visual_geom(&link.name, &col.geom)?;
        }
    }

    let mut joint_indices = BTreeMap::new();
    let mut parent_joint = vec![None; n_links];
    let mut joint_parents = Vec::with_capacity(model.joints.len());

    for (j_idx, joint) in model.joints.iter().enumerate() {
        validate_joint(joint)?;
        if joint_indices.insert(joint.name.clone(), j_idx).is_some() {
            return Err(RoboticsError::DuplicateName {
                kind: "joint",
                name: joint.name.clone(),
            });
        }
        let p_idx = link_indices
            .get(&joint.parent)
            .copied()
            .ok_or_else(|| RoboticsError::UnknownLink {
                joint: joint.name.clone(),
                link: joint.parent.clone(),
            })?;
        let c_idx = link_indices
            .get(&joint.child)
            .copied()
            .ok_or_else(|| RoboticsError::UnknownLink {
                joint: joint.name.clone(),
                link: joint.child.clone(),
            })?;
        if let Some(slot) = parent_joint.get_mut(c_idx) {
            if let Some(first_idx) = *slot {
                let first_joint = model
                    .joints
                    .get(first_idx)
                    .map_or_else(String::new, |j: &Joint| j.name.clone());
                return Err(RoboticsError::MultipleParents {
                    link: joint.child.clone(),
                    first_joint,
                    second_joint: joint.name.clone(),
                });
            }
            *slot = Some(j_idx);
        }
        joint_parents.push(p_idx);
    }

    let extras = validate_sites_and_extras(model, &link_indices)?;
    let site_indices = extras.site_indices;
    let link_sites = extras.link_sites;
    let (child_ptr, child_col) = build_csr_children(n_links, &joint_parents, &model.joints);

    let mut roots = Vec::new();
    for (idx, pj) in parent_joint.iter().enumerate() {
        if pj.is_none() {
            roots.push(idx);
        }
    }
    let root_index = match roots.as_slice() {
        [] => return Err(RoboticsError::NoRootLink),
        [single] => *single,
        many => {
            let mut names = many
                .iter()
                .filter_map(|i| model.links.get(*i).map(|l| l.name.clone()))
                .collect::<Vec<_>>();
            names.sort();
            return Err(RoboticsError::MultipleRoots { roots: names });
        }
    };

    let mut visited = vec![false; n_links];
    let mut queue = VecDeque::new();
    let mut topo_order = Vec::with_capacity(n_links);
    if let Some(flag) = visited.get_mut(root_index) {
        *flag = true;
    }
    queue.push_back(root_index);

    while let Some(u) = queue.pop_front() {
        topo_order.push(u);
        let start = child_ptr.get(u).copied().unwrap_or(0);
        let end = child_ptr.get(u + 1).copied().unwrap_or(0);
        let kids = child_col.get(start..end).unwrap_or(&[]);
        for j_idx in kids.iter().copied() {
            let joint = model.joints.get(j_idx).ok_or(RoboticsError::NoRootLink)?;
            let c_idx = link_indices
                .get(&joint.child)
                .copied()
                .ok_or_else(|| RoboticsError::UnknownLink {
                    joint: joint.name.clone(),
                    link: joint.child.clone(),
                })?;
            if visited.get(c_idx).copied().unwrap_or(false) {
                return Err(RoboticsError::KinematicCycle {
                    link: joint.child.clone(),
                });
            }
            if let Some(flag) = visited.get_mut(c_idx) {
                *flag = true;
            }
            queue.push_back(c_idx);
        }
    }

    if topo_order.len() != n_links {
        for (idx, link) in model.links.iter().enumerate() {
            if !visited.get(idx).copied().unwrap_or(false) {
                if parent_joint.get(idx).copied().flatten().is_some() {
                    return Err(RoboticsError::KinematicCycle {
                        link: link.name.clone(),
                    });
                }
                return Err(RoboticsError::OrphanLink {
                    link: link.name.clone(),
                });
            }
        }
    }

    let root_name = model
        .links
        .get(root_index)
        .map_or_else(String::new, |l| l.name.clone());

    Ok(ValidatedRobot {
        root_index,
        root_name,
        link_indices,
        joint_indices,
        site_indices,
        link_sites,
        parent_joint,
        child_ptr,
        child_col,
        topo_order,
        link_count: n_links,
        joint_count: model.joints.len(),
    })
}
