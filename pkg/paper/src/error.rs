use thiserror::Error;

#[derive(Debug, Error)]
pub enum PaperError {
    #[error("{file}:{line}: {message}")]
    Unsupported {
        file: String,
        line: usize,
        message: String,
    },
    #[error("cannot read `{0}`")]
    Missing(String),
    #[error("{0}")]
    Syntax(String),
    #[error("{0}")]
    Design(String),
    #[error("the sheet could not be written: {0}")]
    Write(String),
    #[error("`{0}` has no solid to draw")]
    Empty(String),
}
