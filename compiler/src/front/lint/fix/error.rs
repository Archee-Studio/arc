use crate::front::syntax::Span;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RewriteError {
    #[error("edit range start {start} exceeds end {end}")]
    InvalidRange { start: u32, end: u32 },
    #[error("edit span {start}..{end} out of bounds for source length {source_len}")]
    OutOfBounds {
        start: u32,
        end: u32,
        source_len: usize,
    },
    #[error("edit offset {offset} is not on a UTF-8 character boundary")]
    InvalidCharBoundary { offset: u32 },
    #[error("overlapping edits {first:?} and {second:?}")]
    OverlappingEdits { first: Span, second: Span },
    #[error("invalid identifier '{name}': {reason}")]
    InvalidIdentifier { name: String, reason: String },
    #[error("invalid norm body '{body}' or code '{code}'")]
    InvalidNormTarget { body: String, code: String },
    #[error("invalid norm edition '{edition}': {reason}")]
    InvalidEdition { edition: String, reason: String },
    #[error("invalid origin '{origin}': {reason}")]
    InvalidOrigin { origin: String, reason: String },
    #[error("rewrite produced {error_count} parse error(s): {message}")]
    ReparseFailed { error_count: usize, message: String },
}
