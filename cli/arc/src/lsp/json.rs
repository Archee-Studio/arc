use std::collections::BTreeMap;

use arc_sys::io::json::{
    JsonError as IoJsonError, JsonVal as IoJsonVal, encode_json as io_encode_json,
    parse_json as io_parse_json,
};

use crate::lsp::error::JsonError;

#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_u32(&self) -> Option<u32> {
        match self {
            Self::Int(v) => u32::try_from(*v).ok(),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            Self::Array(items) => Some(items.as_slice()),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            Self::Object(map) => map.get(key),
            _ => None,
        }
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }

    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get(key)?.as_i64()
    }

    pub fn get_u32(&self, key: &str) -> Option<u32> {
        self.get(key)?.as_u32()
    }

    pub fn to_json_string(&self) -> String {
        io_encode_json(&self.to_io())
    }

    fn to_io(&self) -> IoJsonVal {
        match self {
            Self::Null => IoJsonVal::Null,
            Self::Bool(b) => IoJsonVal::Bool(*b),
            Self::Int(n) => IoJsonVal::Int(*n),
            Self::Float(f) => IoJsonVal::Num(*f),
            Self::Str(s) => IoJsonVal::Str(s.clone()),
            Self::Array(items) => IoJsonVal::Array(items.iter().map(Self::to_io).collect()),
            Self::Object(map) => IoJsonVal::Object(
                map.iter()
                    .map(|(k, v)| (k.clone(), v.to_io()))
                    .collect(),
            ),
        }
    }

    fn from_io(val: IoJsonVal) -> Self {
        match val {
            IoJsonVal::Null => Self::Null,
            IoJsonVal::Bool(b) => Self::Bool(b),
            IoJsonVal::Int(n) => Self::Int(n),
            IoJsonVal::Num(f) => Self::Float(f),
            IoJsonVal::Str(s) => Self::Str(s),
            IoJsonVal::Array(items) => Self::Array(items.into_iter().map(Self::from_io).collect()),
            IoJsonVal::Object(map) => Self::Object(
                map.into_iter()
                    .map(|(k, v)| (k, Self::from_io(v)))
                    .collect(),
            ),
        }
    }
}

pub(crate) fn obj(entries: Vec<(&str, JsonValue)>) -> JsonValue {
    let mut map = BTreeMap::new();
    for (k, v) in entries {
        map.insert(k.to_owned(), v);
    }
    JsonValue::Object(map)
}

fn map_json_error(err: IoJsonError) -> JsonError {
    match err {
        IoJsonError::UnexpectedEof { offset } => JsonError::UnexpectedEof { offset },
        IoJsonError::UnexpectedByte { byte, offset } => JsonError::UnexpectedByte { offset, byte },
        IoJsonError::TrailingData { offset } => JsonError::TrailingData { offset },
        IoJsonError::DepthExceeded { offset, .. } => JsonError::DepthLimit { offset },
        IoJsonError::InvalidEscape { offset } => JsonError::InvalidEscape { offset },
        IoJsonError::InvalidUnicode { offset } => JsonError::InvalidUnicode { offset },
        IoJsonError::ControlChar { byte, offset } => JsonError::UnexpectedByte { offset, byte },
        IoJsonError::InvalidUtf8 { offset } => JsonError::InvalidUtf8 {
            detail: format!("invalid UTF-8 at byte {offset}"),
        },
        IoJsonError::InvalidNumber { text, offset } => JsonError::InvalidNumber {
            offset,
            detail: text,
        },
        IoJsonError::DuplicateKey { offset, .. } => JsonError::UnexpectedByte {
            offset,
            byte: b'"',
        },
        IoJsonError::NonFiniteNumber => JsonError::InvalidNumber {
            offset: 0,
            detail: "non-finite number".to_owned(),
        },
    }
}

pub fn parse_json(input: &str) -> Result<JsonValue, JsonError> {
    io_parse_json(input)
        .map(JsonValue::from_io)
        .map_err(map_json_error)
}
