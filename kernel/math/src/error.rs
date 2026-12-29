#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum MathError {
    #[error("empty interval intersection")]
    EmptyInterval,
    #[error("invalid interval [{lo}, {hi}]")]
    InvalidInterval { lo: f64, hi: f64 },
    #[error("division by zero")]
    DivisionByZero,
    #[error("domain error in {op}")]
    DomainError { op: &'static str },
    #[error("invalid dimension: expected {expected}, got {actual}")]
    InvalidDimension { expected: usize, actual: usize },
    #[error("invalid replay token '{token}'")]
    InvalidReplayToken { token: String },
    #[error("solver did not converge after {iterations} iterations (residual {residual})")]
    SolverDidNotConverge { iterations: usize, residual: f64 },
    #[error("invalid bracket: f(lo)={fa}, f(hi)={fb} do not straddle zero")]
    InvalidBracket { fa: f64, fb: f64 },
    #[error("non-finite floating point value")]
    NonFinite,
    #[error("graph index {index} out of bounds for limit {limit}")]
    GraphIndexOutOfBounds { index: usize, limit: usize },
    #[error("noise symbol counter exhausted")]
    NoiseIdOverflow,
}
