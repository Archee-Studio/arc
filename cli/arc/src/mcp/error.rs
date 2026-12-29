use std::collections::BTreeMap;
use std::fmt;

use thiserror::Error;

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const INTERNAL_ERROR: i64 = -32603;

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum JsonError {
    #[error("unexpected end of JSON input at byte {offset}")]
    UnexpectedEof { offset: usize },
    #[error("unexpected byte 0x{byte:02x} at byte {offset}")]
    UnexpectedByte { byte: u8, offset: usize },
    #[error("trailing data at byte {offset}")]
    TrailingData { offset: usize },
    #[error("nesting depth exceeded limit {limit} at byte {offset}")]
    DepthExceeded { limit: usize, offset: usize },
    #[error("invalid escape sequence at byte {offset}")]
    InvalidEscape { offset: usize },
    #[error("invalid unicode scalar at byte {offset}")]
    InvalidUnicode { offset: usize },
    #[error("unescaped control byte 0x{byte:02x} at byte {offset}")]
    ControlChar { byte: u8, offset: usize },
    #[error("invalid utf-8 sequence at byte {offset}")]
    InvalidUtf8 { offset: usize },
    #[error("invalid number literal '{text}' at byte {offset}")]
    InvalidNumber { text: String, offset: usize },
    #[error("non-finite float cannot be encoded in JSON")]
    NonFiniteNumber,
    #[error("duplicate object key '{key}' at byte {offset}")]
    DuplicateKey { key: String, offset: usize },
    #[error("failed to format JSON output")]
    FormatFailed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<crate::mcp::json::JsonVal>,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    pub fn with_data(mut self, data: crate::mcp::json::JsonVal) -> Self {
        self.data = Some(data);
        self
    }

    pub fn parse_error(detail: impl Into<String>) -> Self {
        Self::new(PARSE_ERROR, detail)
    }

    pub fn invalid_request(detail: impl Into<String>) -> Self {
        Self::new(INVALID_REQUEST, detail)
    }

    pub fn method_not_found(method: &str) -> Self {
        Self::new(METHOD_NOT_FOUND, format!("method not found: {method}"))
    }

    pub fn invalid_params(detail: impl Into<String>) -> Self {
        Self::new(INVALID_PARAMS, detail)
    }

    pub fn internal_error(detail: impl Into<String>) -> Self {
        Self::new(INTERNAL_ERROR, detail)
    }

    pub fn to_json(&self) -> crate::mcp::json::JsonVal {
        let mut map = BTreeMap::new();
        map.insert("code".to_owned(), crate::mcp::json::JsonVal::Int(self.code));
        map.insert(
            "message".to_owned(),
            crate::mcp::json::JsonVal::Str(self.message.clone()),
        );
        if let Some(ref data) = self.data {
            map.insert("data".to_owned(), data.clone());
        }
        crate::mcp::json::JsonVal::Obj(map)
    }
}

impl fmt::Display for RpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "JSON-RPC error {}: {}", self.code, self.message)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum McpError {
    #[error("json error: {0}")]
    Json(#[from] JsonError),
    #[error("duplicate tool registration: {0}")]
    DuplicateTool(String),
    #[error("invalid frame: {0}")]
    InvalidFrame(String),
    #[error("io codec error: {0}")]
    IoCodec(String),
}
