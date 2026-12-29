use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum IoCodecError {
    #[error("buffer address {addr:#x} is not aligned to {align} bytes")]
    Unaligned { addr: usize, align: usize },

    #[error("slice out of bounds: offset {offset} + len {len} > total {total}")]
    OutOfBounds {
        offset: usize,
        len: usize,
        total: usize,
    },

    #[error("unexpected end of buffer: need {need} bytes, got {got}")]
    Truncated { need: usize, got: usize },

    #[error("arithmetic overflow in {context}")]
    Overflow { context: &'static str },

    #[error("alignment must be a non-zero power of two, got {align}")]
    InvalidAlignment { align: usize },

    #[error("invalid utf-8 payload: {detail}")]
    InvalidUtf8 { detail: String },

    #[error("invalid boolean byte: {value}")]
    InvalidBool { value: u8 },

    #[error("invalid tag {tag} in {context}")]
    InvalidTag { context: &'static str, tag: u8 },

    #[error("conversion failed in {context}: {detail}")]
    Conversion {
        context: &'static str,
        detail: String,
    },
}
