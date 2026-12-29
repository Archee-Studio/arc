use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("invalid hex store key")]
    InvalidHex,
    #[error("missing home directory for default cache root")]
    MissingHomeDir,
    #[error("corrupt store object for key {key}: expected {expected}, actual {actual}")]
    CorruptObject {
        key: String,
        expected: String,
        actual: String,
    },
    #[error("store object truncated for key {key}: {len} bytes")]
    TruncatedObject { key: String, len: usize },
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("system clock error: {source}")]
    Clock {
        source: std::time::SystemTimeError,
    },
}
