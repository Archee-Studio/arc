use crate::air::AirError;
use arc_kernel::math::MathError;
use arc_kernel::units::UnitError;
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Error)]
pub enum SolveError {
    #[error("math error: {0}")]
    Math(#[from] MathError),
    #[error("unit error: {0}")]
    Unit(#[from] UnitError),
    #[error("air error: {0}")]
    Air(#[from] AirError),
    #[error("codec error: {0}")]
    Codec(String),
    #[error("invalid stack-up input: {detail}")]
    InvalidStackup { detail: String },
}
