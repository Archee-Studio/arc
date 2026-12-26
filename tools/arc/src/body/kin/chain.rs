use thiserror::Error;

use super::so3::{Se3, normalize3, scale3};
use super::solve;
use super::sweep;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JointKind {
    Fixed,
    Revolute {
        axis: [f64; 3],
        lower: f64,
        upper: f64,
        effort: f64,
        velocity: f64,
    },
    Prismatic {
        axis: [f64; 3],
        lower: f64,
        upper: f64,
        effort: f64,
        velocity: f64,
    },
}

impl JointKind {
    #[must_use]
    pub const fn is_actuated(&self) -> bool {
        !matches!(self, Self::Fixed)
    }

    #[must_use]
    pub const fn limits(&self) -> Option<(f64, f64)> {
        match *self {
            Self::Fixed => None,
            Self::Revolute { lower, upper, .. } | Self::Prismatic { lower, upper, .. } => {
                Some((lower, upper))
            }
        }
    }

    #[must_use]
    pub const fn axis(&self) -> Option<[f64; 3]> {
        match *self {
            Self::Fixed => None,
            Self::Revolute { axis, .. } | Self::Prismatic { axis, .. } => Some(axis),
        }
    }

    #[must_use]
    pub fn clamp(&self, q: f64) -> f64 {
        match self.limits() {
            Some((lo, hi)) => q.clamp(lo, hi),
            None => 0.0,
        }
    }

    #[must_use]
    pub fn motion(&self, q: f64) -> Se3 {
        match *self {
            Self::Fixed => Se3::identity(),
            Self::Revolute { axis, .. } => Se3::from_axis_angle(axis, q, [0.0, 0.0, 0.0]),
            Self::Prismatic { axis, .. } => {
                let disp = normalize3(axis).map_or([0.0, 0.0, 0.0], |u| scale3(u, q));
                Se3::from_translation(disp)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub name: String,
    pub mass_kg: f64,
    pub com_m: [f64; 3],
    pub inertia: [f64; 6],
    pub parent: Option<usize>,
    pub joint: JointKind,
    pub origin: Se3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RomCollision {
    pub link_a: usize,
    pub link_b: usize,
    pub q: Vec<f64>,
    pub point: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Error)]
pub enum KinError {
    #[error("link {link} references missing parent {parent}")]
    InvalidParent { link: usize, parent: usize },
    #[error("kinematic tree contains a cycle at link {link}")]
    Cycle { link: usize },
    #[error("expected {expected} joint values, got {got}")]
    DofMismatch { expected: usize, got: usize },
    #[error("link index {link} out of range for chain of {count} links")]
    LinkOutOfRange { link: usize, count: usize },
    #[error("joint limits are invalid for link {link}")]
    InvalidJointLimits { link: usize },
    #[error("non-finite kinematic input")]
    NonFiniteInput,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chain {
    pub links: Vec<Link>,
}

impl Chain {
    pub fn validate(&self) -> Result<Vec<usize>, KinError> {
        let count = self.links.len();
        for (idx, link) in self.links.iter().enumerate() {
            if let Some(parent) = link.parent
                && parent >= count
            {
                return Err(KinError::InvalidParent { link: idx, parent });
            }
            if let Some((lo, hi)) = link.joint.limits()
                && (!lo.is_finite() || !hi.is_finite() || lo > hi)
            {
                return Err(KinError::InvalidJointLimits { link: idx });
            }
        }
        let mut state = vec![0_u8; count];
        let mut order = Vec::with_capacity(count);
        let mut trail = Vec::new();
        for start in 0..count {
            if state.get(start).copied().unwrap_or(2) != 0 {
                continue;
            }
            trail.clear();
            let mut cur = Some(start);
            while let Some(node) = cur {
                if state.get(node).copied().unwrap_or(2) == 2 {
                    break;
                }
                if let Some(slot) = state.get_mut(node) {
                    *slot = 1;
                }
                trail.push(node);
                cur = match self.links.get(node).and_then(|link| link.parent) {
                    Some(parent) => match state.get(parent).copied().unwrap_or(0) {
                        1 => return Err(KinError::Cycle { link: parent }),
                        0 => Some(parent),
                        _ => None,
                    },
                    None => None,
                };
            }
            while let Some(node) = trail.pop() {
                if let Some(slot) = state.get_mut(node) {
                    *slot = 2;
                }
                order.push(node);
            }
        }
        Ok(order)
    }

    #[must_use]
    pub fn dof(&self) -> usize {
        self.links
            .iter()
            .filter(|link| link.joint.is_actuated())
            .count()
    }

    #[must_use]
    pub fn joint_index_map(&self) -> Vec<Option<usize>> {
        let mut next = 0_usize;
        self.links
            .iter()
            .map(|link| {
                if link.joint.is_actuated() {
                    let col = next;
                    next += 1;
                    Some(col)
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn clamp_q(&self, q: &[f64]) -> Result<Vec<f64>, KinError> {
        let expected = self.dof();
        if q.len() != expected {
            return Err(KinError::DofMismatch {
                expected,
                got: q.len(),
            });
        }
        if !q.iter().all(|v| v.is_finite()) {
            return Err(KinError::NonFiniteInput);
        }
        let mut out = Vec::with_capacity(expected);
        let mut iter = q.iter().copied();
        for link in &self.links {
            if link.joint.is_actuated() {
                let raw = iter.next().unwrap_or(0.0);
                out.push(link.joint.clamp(raw));
            }
        }
        Ok(out)
    }

    pub fn forward_kinematics(&self, q: &[f64]) -> Result<Vec<Se3>, KinError> {
        solve::forward_kinematics(self, q)
    }

    pub fn jacobian(&self, target_link: usize, q: &[f64]) -> Result<Vec<[f64; 6]>, KinError> {
        solve::jacobian(self, target_link, q)
    }

    pub fn gravity_torques(&self, q: &[f64], gravity: [f64; 3]) -> Result<Vec<f64>, KinError> {
        solve::gravity_torques(self, q, gravity)
    }

    pub fn ik_damped_ls(
        &self,
        target_link: usize,
        target_pos: [f64; 3],
        q0: &[f64],
        damping: f64,
        iters: usize,
    ) -> Result<Vec<f64>, KinError> {
        solve::ik_damped_ls(self, target_link, target_pos, q0, damping, iters)
    }

    #[must_use]
    pub fn sweep_rom_collisions(
        &self,
        bounds: &[(usize, [f64; 3], [f64; 3])],
        samples_per_joint: usize,
    ) -> Vec<RomCollision> {
        sweep::sweep_rom_collisions(self, bounds, samples_per_joint)
    }
}
