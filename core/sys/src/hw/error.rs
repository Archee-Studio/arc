use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum HwError {
    #[error("parallel worker thread failed to join")]
    ThreadJoinFailed,
}
