use thiserror::Error;

use crate::gpu::GpuCapability;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum HwError {
    #[error("soa buffer length mismatch: expected {expected}, found {found}")]
    LengthMismatch { expected: usize, found: usize },
    #[error("empty input for reduction kernel")]
    EmptyInput,
    #[error("gpu capability {required:?} unavailable; device exposes {available:?}")]
    GpuUnavailable {
        required: GpuCapability,
        available: GpuCapability,
    },
    #[error("parallel worker thread failed to join")]
    ThreadJoinFailed,
}
