use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProveError {
    #[error("invalid box interval for variable {var}: [{lo}, {hi}]")]
    InvalidBox { var: usize, lo: f64, hi: f64 },
    #[error("variable index {index} out of bounds for {count} variables")]
    VarOutOfBounds { index: usize, count: usize },
    #[error("invalid interval: [{lo}, {hi}]")]
    InvalidInterval { lo: f64, hi: f64 },
    #[error("non-finite numeric bound")]
    NonFiniteBound,
    #[error("division by interval containing zero")]
    DivisionByZero,
    #[error("square root of negative interval")]
    NegativeSqrt,
    #[error("certificate digest mismatch: expected {expected}, actual {actual}")]
    CertificateMismatch { expected: String, actual: String },
    #[error("certificate schema version mismatch: expected {expected}, actual {actual}")]
    SchemaMismatch { expected: String, actual: String },
    #[error("certificate world digest mismatch")]
    WorldDigestMismatch,
    #[error("certificate expression or bounds digest mismatch")]
    ObligationMismatch,
    #[error("invalid identifier for Lean 4 export: {0}")]
    InvalidIdentifier(String),
    #[error("variable name count {names} does not match box dimension {dims}")]
    VarNameCountMismatch { names: usize, dims: usize },
    #[error("corner count {count} variables exceeds maximum {max}")]
    TooManyCorners { count: usize, max: usize },
    #[error("invalid tolerance band for '{name}'")]
    InvalidBand { name: String },
    #[error("unknown ISO 286 fit class '{spec}'")]
    UnknownFitClass { spec: String },
    #[error("nominal size {nominal} mm is outside ISO 286 range (0, 500]")]
    FitSizeOutOfRange { nominal: f64 },
}
