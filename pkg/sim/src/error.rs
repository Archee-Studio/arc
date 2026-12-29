use thiserror::Error;

#[derive(Debug, Error)]
pub enum SimError {
    #[error("invalid simulation spec field '{field}': {detail}")]
    InvalidSpec { field: &'static str, detail: String },
    #[error("non-finite value in '{field}': {value}")]
    NonFinite { field: &'static str, value: f64 },
    #[error("backend '{backend}' produced invalid output: {detail}")]
    InvalidOutput {
        backend: &'static str,
        detail: String,
    },
}
