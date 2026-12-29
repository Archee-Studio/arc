use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LspError {
    #[error("document is not open: {uri}")]
    DocumentNotOpen { uri: String },
    #[error("stale document version for {uri}: current {current}, incoming {incoming}")]
    StaleVersion {
        uri: String,
        current: i64,
        incoming: i64,
    },
    #[error("cannot format {uri}: {error_count} syntax error(s)")]
    FormatHasSyntaxErrors { uri: String, error_count: usize },
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FrameError {
    #[error("incomplete header terminator")]
    IncompleteHeader,
    #[error("missing Content-Length header")]
    MissingContentLength,
    #[error("duplicate Content-Length header")]
    DuplicateContentLength,
    #[error("invalid Content-Length value: {value}")]
    InvalidContentLength { value: String },
    #[error("invalid header line")]
    InvalidHeaderLine,
    #[error("incomplete frame body: expected {expected} bytes, got {available}")]
    IncompleteBody { expected: usize, available: usize },
    #[error("frame payload is not valid UTF-8: {detail}")]
    InvalidUtf8 { detail: String },
    #[error("io failure: {detail}")]
    Io { detail: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum JsonError {
    #[error("unexpected end of JSON input at byte {offset}")]
    UnexpectedEof { offset: usize },
    #[error("unexpected byte {byte:#04x} at offset {offset}")]
    UnexpectedByte { offset: usize, byte: u8 },
    #[error("invalid string escape at byte {offset}")]
    InvalidEscape { offset: usize },
    #[error("invalid unicode escape at byte {offset}")]
    InvalidUnicode { offset: usize },
    #[error("invalid number at byte {offset}: {detail}")]
    InvalidNumber { offset: usize, detail: String },
    #[error("trailing content at byte {offset}")]
    TrailingData { offset: usize },
    #[error("JSON nesting limit exceeded at byte {offset}")]
    DepthLimit { offset: usize },
    #[error("JSON string is not valid UTF-8: {detail}")]
    InvalidUtf8 { detail: String },
}
