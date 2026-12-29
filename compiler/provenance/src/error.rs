use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ProvenanceError {
    #[error("invalid normative reference '{input}': {reason}")]
    InvalidNormRef { input: String, reason: String },
    #[error("provenance node id {0} out of range (len {1})")]
    InvalidNodeId(u32, usize),
    #[error("provenance node capacity exhausted")]
    NodeCapacityExceeded,
    #[error("provenance edge capacity exhausted")]
    EdgeCapacityExceeded,
    #[error("self-dependency on provenance node {0}")]
    SelfDependency(u32),
    #[error("cycle detected involving provenance node {0}")]
    CycleDetected(u32),
    #[error("binary buffer too short: need {need} bytes, got {got}")]
    Truncated { need: usize, got: usize },
    #[error("invalid provenance magic bytes")]
    InvalidMagic,
    #[error("unexpected section kind 0x{0:04x}, expected 0x0015")]
    InvalidSectionKind(u16),
    #[error("unsupported provenance schema version {0}")]
    UnsupportedSchemaVersion(u16),
    #[error("unsupported provenance format version {0}.{1}.{2}")]
    UnsupportedFormatVersion(u16, u16, u16),
    #[error("non-zero reserved header field {0}")]
    NonZeroReserved(u16),
    #[error("invalid origin tag {0}")]
    InvalidOriginTag(u8),
    #[error("invalid option flag {0}")]
    InvalidOptionFlag(u8),
    #[error("invalid utf-8 string payload: {0}")]
    InvalidUtf8(String),
    #[error("corrupted csr offsets at index {0}")]
    InvalidCsrOffsets(usize),
    #[error("unsorted or duplicate dependency edge for node {node}: {edge}")]
    NonCanonicalEdge { node: u32, edge: u32 },
    #[error("unexpected trailing bytes: {0}")]
    TrailingBytes(usize),
    #[error("provenance digest mismatch")]
    DigestMismatch,
}
