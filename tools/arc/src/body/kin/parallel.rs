use thiserror::Error;

mod delta;
mod motion;
mod stewart;

#[cfg(test)]
#[path = "parallel.test.rs"]
mod tests;

pub use delta::{
    Delta3Result, Delta4Config, Delta4Joints, Delta4Pose, DeltaCache, DeltaConfig, DeltaJacobian,
    DeltaSweepSpec, SingularityKind, WorkspaceEnvelope, WorkspacePoint, WorkspaceSummary,
    analyze_delta_jacobian, fk_delta3, fk_delta3_cached, fk_delta4, ik_delta3, ik_delta3_cached,
    ik_delta4, svd_3x3_singular_values, sweep_delta_kernel, sweep_delta_workspace,
};
pub use motion::{
    ActuatorSpec, DeltaDynamicsSample, DeltaJointState, DeltaMassProps, DynamicsModel,
    MultiWaypointTraj, PointToPointTraj, SizingResult, TimeProfile, TrajSample,
    delta_inverse_dynamics, delta_joint_kinematics, evaluate_delta_trajectory, size_delta_actuator,
};
pub use stewart::{
    AssemblyMode, FiveBarConfig, FiveBarState, FourBarConfig, FourBarState, GrashofClass,
    StewartConfig, StewartJacobian, fk_five_bar, fk_stewart, ik_five_bar, ik_stewart,
    solve_four_bar, stewart_inverse_jacobian,
};

#[derive(Clone, Debug, PartialEq, Error)]
pub enum ParallelError {
    #[error("invalid parallel mechanism geometry: {0}")]
    InvalidGeometry(&'static str),
    #[error("non-finite kinematic input")]
    NonFiniteInput,
    #[error("pose or point is outside reachable workspace")]
    Unreachable,
    #[error("leg {leg} angle {angle:.6} rad exceeds joint limits")]
    JointLimitExceeded { leg: usize, angle: f64 },
    #[error("jacobian is singular (determinant {det:.3e})")]
    SingularJacobian { det: f64 },
    #[error("loop closure solver did not converge in {iters} iterations (residual {residual:.3e})")]
    NoConvergence { iters: usize, residual: f64 },
    #[error("invalid trajectory specification: {0}")]
    InvalidTrajectory(&'static str),
    #[error("loop closure constraint violated (residual {residual:.3e})")]
    ClosureViolated { residual: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum ParallelMechanism {
    Delta3(DeltaConfig),
    Delta4(Delta4Config),
    Stewart6(Box<StewartConfig>),
    FourBar(FourBarConfig),
    FiveBar(FiveBarConfig),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClosureCheck {
    pub dof: usize,
    pub max_residual: f64,
    pub condition_number: f64,
    pub min_transmission_deg: f64,
    pub is_closed: bool,
}

impl ParallelMechanism {
    #[must_use]
    pub const fn dof(&self) -> usize {
        match self {
            Self::Delta3(_) => 3,
            Self::Delta4(_) => 4,
            Self::Stewart6(_) => 6,
            Self::FourBar(_) => 1,
            Self::FiveBar(_) => 2,
        }
    }

    pub fn validate(&self) -> Result<(), ParallelError> {
        match self {
            Self::Delta3(cfg) => {
                let _ = cfg.validate()?;
                Ok(())
            }
            Self::Delta4(cfg) => cfg.validate(),
            Self::Stewart6(cfg) => cfg.validate(),
            Self::FourBar(cfg) => cfg.validate(),
            Self::FiveBar(cfg) => cfg.validate(),
        }
    }
}
