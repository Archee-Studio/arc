use thiserror::Error;

use crate::fea::CaeError;

#[derive(Debug, Error)]
pub enum SimError {
    #[error("fea error: {0}")]
    Fea(#[from] CaeError),
    #[error("simulation backend '{backend}' is unavailable: {hint}")]
    BackendUnavailable {
        backend: &'static str,
        hint: String,
    },
    #[error("xml parse error at line {line}: {detail}")]
    XmlParse { line: usize, detail: String },
    #[error("invalid mjcf model: {detail}")]
    MjcfInvalid { detail: String },
    #[error("invalid spice contract: {detail}")]
    SpiceInvalid { detail: String },
    #[error("invalid simulation spec field '{field}': {detail}")]
    InvalidSpec { field: &'static str, detail: String },
    #[error("non-finite value in '{field}': {value}")]
    NonFinite { field: &'static str, value: f64 },
    #[error("backend '{backend}' io error: {detail}")]
    SubprocessIo {
        backend: &'static str,
        detail: String,
    },
    #[error("backend '{backend}' failed (exit {exit_code:?}): {stderr}")]
    SubprocessFailed {
        backend: &'static str,
        exit_code: Option<i32>,
        stderr: String,
    },
    #[error("backend '{backend}' produced invalid output: {detail}")]
    InvalidOutput {
        backend: &'static str,
        detail: String,
    },
}
