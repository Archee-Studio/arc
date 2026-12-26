use thiserror::Error;

pub mod feedback;
pub mod kalman;
mod mat;
pub mod model;
pub mod shape;

pub use feedback::{
    BangBang, BangBangCheck, CascadedCheck, CascadedLoop, PidController, PidOutput,
    SecondOrderMetrics, TorqueMarginCheck,
};
pub use kalman::{Kalman, Kalman1d, Kalman1dUpdate, KalmanUpdate};
pub use model::{
    ForceControlCheck, ImpedanceCheck, ImpedanceConfig, LqrProblem, LqrSolution, MpcProblem,
    MpcSolution, check_force_control, solve_lqr, solve_mpc,
};
pub use shape::{
    InputShaper, MotionProfile, ProfileSample, PurePursuit, PursuitCommand, ShaperImpulse,
    ShaperKind,
};

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ControlError {
    #[error("invalid control parameter: {0}")]
    InvalidParameter(&'static str),
    #[error("dimension mismatch: expected {expected}, got {actual}")]
    DimensionMismatch { expected: usize, actual: usize },
    #[error("matrix must be symmetric")]
    NotSymmetric,
    #[error("matrix must be positive definite")]
    NotPositiveDefinite,
    #[error("matrix is singular")]
    SingularMatrix,
    #[error("iterative control solver did not converge")]
    DidNotConverge,
}
