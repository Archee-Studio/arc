use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum FsError {
    #[error("invalid path '{path}': {reason}")]
    InvalidPath { path: String, reason: String },

    #[error("path escape rejected: '{path}'")]
    Escape { path: String },

    #[error("not found: '{path}'")]
    NotFound { path: String },

    #[error("expected file but found directory: '{path}'")]
    IsDirectory { path: String },

    #[error("expected directory but found file: '{path}'")]
    NotDirectory { path: String },

    #[error("fs {op} failed for '{path}': {detail}")]
    Io {
        op: &'static str,
        path: String,
        detail: String,
    },
}

impl FsError {
    pub fn io(op: &'static str, path: impl Into<String>, detail: impl std::fmt::Display) -> Self {
        Self::Io {
            op,
            path: path.into(),
            detail: detail.to_string(),
        }
    }
}
