use thiserror::Error;

use crate::parts::PartError;
use crate::solver::SolverError;

#[derive(Debug, Error)]
pub enum CaeError {
    #[error("{0}")]
    Validation(String),
    #[error("unknown load case {0}")]
    UnknownCase(String),
    #[error("the frame cannot be solved: {0}")]
    Solver(#[from] SolverError),
    #[error("{0}")]
    Part(#[from] PartError),
}
