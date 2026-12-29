use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LintError {
    #[error("unknown lint rule code: {0}")]
    UnknownRuleCode(String),
    #[error("ratchet regression across {count} rule(s)")]
    RatchetRegressed { count: usize },
}
