mod breaking;
mod hash;
mod impact;
mod lock;
mod merge;
mod project;

pub use breaking::{
    BreakingChange, BreakingReport, EnvelopeMm, PortKind, PortSignature, SemverImpact,
    classify_breaking, extract_port_signatures,
};
pub use hash::{semantic_hash_part, semantic_hash_part_body, semantic_hashes};
pub use impact::{ImpactReport, PartImpact, semantic_impact};
pub use lock::{SealFile, SealReport, SealViolation, seal_all, seal_parts, verify_seals};
pub use merge::{MergeConflict, MergeOutcome, semantic_merge};
pub use project::{ProjectImpactReport, semantic_impact_project};

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SealError {
    #[error("parse error: {0}")]
    Parse(String),
    #[error("invalid seal format: {0}")]
    InvalidFormat(String),
    #[error("part `{0}` not found")]
    UnknownPart(String),
    #[error("serialization error: {0}")]
    Serialization(String),
}

#[cfg(test)]
#[path = "seal.test.rs"]
mod tests;
