use arc_machine::MachineError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PaperError {
    #[error(transparent)]
    Machine(#[from] MachineError),
    #[error("{0}")]
    Design(String),
    #[error("the sheet could not be written: {0}")]
    Write(String),
}
