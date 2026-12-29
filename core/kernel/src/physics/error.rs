use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Error)]
pub enum PhysicsError {
    #[error("dimension mismatch: expected {expected}, got {got}")]
    DimensionMismatch { expected: usize, got: usize },
    #[error("invalid index {index} for size {size}")]
    IndexOutOfBounds { index: usize, size: usize },
    #[error("non-finite value in {context}")]
    NonFiniteValue { context: &'static str },
    #[error("invalid parameter {name}: {value}")]
    InvalidParameter { name: &'static str, value: f64 },
    #[error("matrix is not square: {rows}x{cols}")]
    NotSquare { rows: usize, cols: usize },
    #[error("matrix is not symmetric within tolerance {tol}")]
    NotSymmetric { tol: f64 },
    #[error("matrix is singular or unconstrained at pivot {pivot}")]
    SingularMatrix { pivot: usize },
    #[error("matrix is not positive definite at index {index}")]
    NotPositiveDefinite { index: usize },
    #[error("solver did not converge after {iterations} iterations (residual {residual})")]
    DidNotConverge { iterations: usize, residual: f64 },
    #[error("zero-length element {element}")]
    ZeroLengthElement { element: usize },
    #[error("invalid constraint axis {axis}")]
    InvalidAxis { axis: usize },
    #[error("empty model: {context}")]
    EmptyModel { context: &'static str },
    #[error("non-conjugate port pair")]
    NonConjugatePortPair,
    #[error("insufficient free degrees of freedom: requested {requested}, available {available}")]
    InsufficientDofs { requested: usize, available: usize },
    #[error("nonlinear solve failed: {detail}")]
    NonlinearSolveFailed { detail: String },
    #[error("mesh error: {detail}")]
    MeshFailure { detail: String },
}
