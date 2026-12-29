use crate::mid::air::AirError;
use arc_kernel::math::MathError;
use arc_kernel::units::{Dims, UnitError};
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Error)]
pub enum SolveError {
    #[error("empty equation system")]
    EmptySystem,
    #[error("duplicate variable '{name}'")]
    DuplicateVariable { name: String },
    #[error("unknown variable '{name}'")]
    UnknownVariable { name: String },
    #[error("empty variable or equation name")]
    EmptyName,
    #[error("invalid bounds for '{name}': [{lo}, {hi}]")]
    InvalidBounds { name: String, lo: f64, hi: f64 },
    #[error("invalid initial guess {guess} for '{name}' outside [{lo}, {hi}]")]
    InvalidInitialGuess {
        name: String,
        guess: f64,
        lo: f64,
        hi: f64,
    },
    #[error("duplicate equation '{name}'")]
    DuplicateEquation { name: String },
    #[error("invalid constant in equation '{name}'")]
    NonFiniteConstant { name: String },
    #[error("invalid solver tolerance {tol}")]
    InvalidTolerance { tol: f64 },
    #[error("max_iter must be greater than zero")]
    InvalidMaxIter,
    #[error("dimension mismatch in {context}: expected {expected}, got {actual}")]
    DimensionMismatch {
        context: String,
        expected: Dims,
        actual: Dims,
    },
    #[error("invalid exponent {exp} in {context}")]
    InvalidExponent { context: String, exp: i32 },
    #[error("under-constrained system; free variables: {}", free_vars.join(", "))]
    UnderConstrained { free_vars: Vec<String> },
    #[error("over-constrained system; redundant equations: {}", redundant_eqs.join(", "))]
    OverConstrained { redundant_eqs: Vec<String> },
    #[error(
        "under- and over-constrained system; free variables: {}; redundant equations: {}",
        free_vars.join(", "),
        redundant_eqs.join(", ")
    )]
    UnderAndOverConstrained {
        free_vars: Vec<String>,
        redundant_eqs: Vec<String>,
    },
    #[error("singular Jacobian in block eqs [{}] vars [{}]", block_eqs.join(", "), block_vars.join(", "))]
    SingularJacobian {
        block_eqs: Vec<String>,
        block_vars: Vec<String>,
    },
    #[error("solver did not converge for block [{}] after {iterations} iterations (residual {residual})", block_eqs.join(", "))]
    DidNotConverge {
        block_eqs: Vec<String>,
        iterations: usize,
        residual: f64,
    },
    #[error("block eqs [{}] returned non-finite residual or derivative", block_eqs.join(", "))]
    NonFiniteEvaluation { block_eqs: Vec<String> },
    #[error("duplicate GCS point '{name}'")]
    DuplicatePoint { name: String },
    #[error("unknown GCS point index {index}")]
    InvalidPointIndex { index: usize },
    #[error("non-finite GCS coordinate or constraint parameter")]
    NonFiniteGcsInput,
    #[error("negative distance constraint {dist}")]
    NegativeDistance { dist: f64 },
    #[error("empty GCS constraint system")]
    EmptyGcs,
    #[error("GCS solver did not converge after {iterations} iterations (residual {residual})")]
    GcsDidNotConverge { iterations: usize, residual: f64 },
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
