use thiserror::Error;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Error)]
pub enum MemError {
    #[error("arena capacity exhausted at {capacity} entries")]
    ArenaFull { capacity: u32 },
    #[error("slot map capacity exhausted at {capacity} entries")]
    SlotMapFull { capacity: u32 },
    #[error("interner capacity exhausted at {limit} symbols")]
    InternerFull { limit: u32 },
    #[error("interner byte buffer exhausted at {limit} bytes")]
    InternerBytesFull { limit: u32 },
    #[error("invalid symbol id {raw}")]
    InvalidSym { raw: u32 },
    #[error("soa buffer length mismatch: expected {expected}, found {found}")]
    SoaLengthMismatch { expected: usize, found: usize },
    #[error("index {index} out of bounds for length {len}")]
    IndexOutOfBounds { index: usize, len: usize },
    #[error("index conversion overflow")]
    IndexOverflow,
}
