use crate::store::StoreError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum QueryError {
    #[error("store error: {0}")]
    Store(#[from] StoreError),
    #[error("codec error: {0}")]
    Codec(String),
    #[error("query cycle detected at stage {stage} key {key}")]
    Cycle { stage: String, key: String },
    #[error("missing required input {key}")]
    MissingInput { key: String },
}
