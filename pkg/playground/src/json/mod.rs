use std::collections::BTreeMap;

use arc_sys::io::json::{
    JsonError as IoJsonError, JsonVal as IoJsonVal, encode_canonical as io_encode_canonical,
    parse_json as io_parse_json,
};

use crate::error::PlaygroundError;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum JsonVal {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(BTreeMap<String, JsonVal>),
}

impl JsonVal {
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            Self::Null
            | Self::Bool(_)
            | Self::Int(_)
            | Self::Float(_)
            | Self::Arr(_)
            | Self::Obj(_) => None,
        }
    }

    pub(crate) fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            Self::Null
            | Self::Int(_)
            | Self::Float(_)
            | Self::Str(_)
            | Self::Arr(_)
            | Self::Obj(_) => None,
        }
    }

    pub(crate) fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Float(f) => f.is_finite().then_some(*f),
            Self::Int(n) => i32::try_from(*n)
                .ok()
                .map(f64::from)
                .or_else(|| n.to_string().parse::<f64>().ok().filter(|v| v.is_finite())),
            Self::Null | Self::Bool(_) | Self::Str(_) | Self::Arr(_) | Self::Obj(_) => None,
        }
    }

    pub(crate) fn as_arr(&self) -> Option<&[JsonVal]> {
        match self {
            Self::Arr(items) => Some(items.as_slice()),
            Self::Null
            | Self::Bool(_)
            | Self::Int(_)
            | Self::Float(_)
            | Self::Str(_)
            | Self::Obj(_) => None,
        }
    }

    pub(crate) fn as_obj(&self) -> Option<&BTreeMap<String, JsonVal>> {
        match self {
            Self::Obj(map) => Some(map),
            Self::Null
            | Self::Bool(_)
            | Self::Int(_)
            | Self::Float(_)
            | Self::Str(_)
            | Self::Arr(_) => None,
        }
    }

    pub(crate) fn get(&self, key: &str) -> Option<&JsonVal> {
        self.as_obj().and_then(|map| map.get(key))
    }

    pub(crate) fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Self::as_str)
    }

    pub(crate) fn get_bool(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(Self::as_bool)
    }

    pub(crate) fn get_f64(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(Self::as_f64)
    }

    pub(crate) fn get_arr(&self, key: &str) -> Option<&[JsonVal]> {
        self.get(key).and_then(Self::as_arr)
    }

    pub(crate) fn get_obj(&self, key: &str) -> Option<&BTreeMap<String, JsonVal>> {
        self.get(key).and_then(Self::as_obj)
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

fn map_json_error(err: IoJsonError) -> PlaygroundError {
    match err {
        IoJsonError::NonFiniteNumber => PlaygroundError::NotFinite("JSON float".to_owned()),
        other => PlaygroundError::InvalidSpec(other.to_string()),
    }
}

pub(crate) fn encode_json(value: &JsonVal) -> Result<String, PlaygroundError> {
    io_encode_canonical(&value.to_io()).map_err(map_json_error)
}

pub(crate) mod parse {
    use super::{JsonVal, io_parse_json, map_json_error};
    use crate::error::PlaygroundError;

    pub(crate) fn parse_json(input: &str) -> Result<JsonVal, PlaygroundError> {
        io_parse_json(input)
            .map(JsonVal::from_io)
            .map_err(map_json_error)
    }
}
