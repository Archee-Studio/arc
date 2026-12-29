use std::collections::BTreeMap;

use arc_sys::io::json::{
    JsonError as IoJsonError, JsonVal as IoJsonVal, encode_canonical as io_encode_canonical,
    encode_pretty as io_encode_pretty, parse_json as io_parse_json,
};

use crate::mcp::error::JsonError;

#[derive(Clone, Debug, PartialEq)]
pub enum JsonVal {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(BTreeMap<String, JsonVal>),
}

impl JsonVal {
    pub fn empty_obj() -> Self {
        Self::Obj(BTreeMap::new())
    }

    pub fn obj_from<const N: usize>(entries: [(&str, JsonVal); N]) -> Self {
        let mut map = BTreeMap::new();
        for (key, value) in entries {
            map.insert(key.to_owned(), value);
        }
        Self::Obj(map)
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            Self::Null | Self::Bool(_) | Self::Int(_) | Self::Float(_) | Self::Arr(_) | Self::Obj(_) => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(n) => Some(*n),
            Self::Null | Self::Bool(_) | Self::Float(_) | Self::Str(_) | Self::Arr(_) | Self::Obj(_) => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Float(f) => f.is_finite().then_some(*f),
            Self::Int(n) => n.to_string().parse::<f64>().ok().filter(|v| v.is_finite()),
            Self::Null | Self::Bool(_) | Self::Str(_) | Self::Arr(_) | Self::Obj(_) => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            Self::Null | Self::Int(_) | Self::Float(_) | Self::Str(_) | Self::Arr(_) | Self::Obj(_) => None,
        }
    }

    pub fn as_arr(&self) -> Option<&[JsonVal]> {
        match self {
            Self::Arr(items) => Some(items.as_slice()),
            Self::Null | Self::Bool(_) | Self::Int(_) | Self::Float(_) | Self::Str(_) | Self::Obj(_) => None,
        }
    }

    pub fn as_obj(&self) -> Option<&BTreeMap<String, JsonVal>> {
        match self {
            Self::Obj(map) => Some(map),
            Self::Null | Self::Bool(_) | Self::Int(_) | Self::Float(_) | Self::Str(_) | Self::Arr(_) => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&JsonVal> {
        self.as_obj().and_then(|map| map.get(key))
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Self::as_str)
    }

    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get(key).and_then(Self::as_i64)
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(Self::as_bool)
    }

    pub fn get_arr(&self, key: &str) -> Option<&[JsonVal]> {
        self.get(key).and_then(Self::as_arr)
    }

    pub fn get_obj(&self, key: &str) -> Option<&BTreeMap<String, JsonVal>> {
        self.get(key).and_then(Self::as_obj)
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    fn to_io(&self) -> IoJsonVal {
        match self {
            Self::Null => IoJsonVal::Null,
            Self::Bool(b) => IoJsonVal::Bool(*b),
            Self::Int(n) => IoJsonVal::Int(*n),
            Self::Float(f) => IoJsonVal::Num(*f),
            Self::Str(s) => IoJsonVal::Str(s.clone()),
            Self::Arr(items) => IoJsonVal::Array(items.iter().map(Self::to_io).collect()),
            Self::Obj(map) => IoJsonVal::Object(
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
            IoJsonVal::Array(items) => Self::Arr(items.into_iter().map(Self::from_io).collect()),
            IoJsonVal::Object(map) => Self::Obj(
                map.into_iter()
                    .map(|(k, v)| (k, Self::from_io(v)))
                    .collect(),
            ),
        }
    }
}

fn map_json_error(err: IoJsonError) -> JsonError {
    match err {
        IoJsonError::UnexpectedEof { offset } => JsonError::UnexpectedEof { offset },
        IoJsonError::UnexpectedByte { byte, offset } => JsonError::UnexpectedByte { byte, offset },
        IoJsonError::TrailingData { offset } => JsonError::TrailingData { offset },
        IoJsonError::DepthExceeded { limit, offset } => JsonError::DepthExceeded { limit, offset },
        IoJsonError::InvalidEscape { offset } => JsonError::InvalidEscape { offset },
        IoJsonError::InvalidUnicode { offset } => JsonError::InvalidUnicode { offset },
        IoJsonError::ControlChar { byte, offset } => JsonError::ControlChar { byte, offset },
        IoJsonError::InvalidUtf8 { offset } => JsonError::InvalidUtf8 { offset },
        IoJsonError::InvalidNumber { text, offset } => JsonError::InvalidNumber { text, offset },
        IoJsonError::DuplicateKey { key, offset } => JsonError::DuplicateKey { key, offset },
        IoJsonError::NonFiniteNumber => JsonError::NonFiniteNumber,
    }
}

pub fn parse_json(input: &str) -> Result<JsonVal, JsonError> {
    io_parse_json(input)
        .map(JsonVal::from_io)
        .map_err(map_json_error)
}

pub fn encode_canonical(value: &JsonVal) -> Result<String, JsonError> {
    io_encode_canonical(&value.to_io()).map_err(map_json_error)
}

pub fn encode_pretty(value: &JsonVal) -> Result<String, JsonError> {
    io_encode_pretty(&value.to_io()).map_err(map_json_error)
}

impl From<bool> for JsonVal {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}

impl From<i64> for JsonVal {
    fn from(v: i64) -> Self {
        Self::Int(v)
    }
}

impl From<String> for JsonVal {
    fn from(v: String) -> Self {
        Self::Str(v)
    }
}

impl From<&str> for JsonVal {
    fn from(v: &str) -> Self {
        Self::Str(v.to_owned())
    }
}
