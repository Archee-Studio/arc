use crate::query::QueryError;
use crate::store::StoreError;
use arc_sys_fs::FsError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SessionError {
    #[error("host config field '{field}' must not be empty")]
    EmptyField { field: &'static str },

    #[error("host config field '{field}' must not contain null bytes")]
    ContainsNull { field: &'static str },

    #[error("host config cache_budget_bytes must be greater than zero")]
    ZeroBudget,

    #[error("host config workers must be greater than zero")]
    ZeroWorkers,

    #[error("fs error: {0}")]
    Fs(#[from] FsError),

    #[error("store error: {0}")]
    Store(#[from] StoreError),

    #[error("query error: {0}")]
    Query(#[from] QueryError),
}
