use thiserror::Error;

#[derive(Debug, Error)]
pub enum CfdError {
    #[error("{0}")]
    Validation(String),

    #[error("unknown flow case {0}")]
    UnknownCase(String),

    #[error("nodes {nodes:?} have no path to a fixed-pressure node")]
    UnreachableNodes { nodes: Vec<String> },

    #[error("the network equations are singular")]
    SingularSystem,

    #[error("no convergence after {iterations} iterations (residual {residual:.3e})")]
    Unconverged { iterations: usize, residual: f64 },

    #[error("{0}")]
    HeatInvalid(String),

    #[error("{0}")]
    OutOfTable(String),

    #[error("{0}")]
    NotIdealizable(String),

    #[error("{0}")]
    UnlistedFitting(String),

    #[error("embedded data table {table} failed to load: {message}")]
    EmbeddedTable {
        table: &'static str,
        message: String,
    },

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}
