pub(crate) mod parse;

use std::collections::BTreeMap;
use std::fmt::Write as _;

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
}

pub(crate) fn encode_json(value: &JsonVal) -> Result<String, PlaygroundError> {
    let mut out = String::new();
    write_value(&mut out, value)?;
    Ok(out)
}

fn write_value(out: &mut String, value: &JsonVal) -> Result<(), PlaygroundError> {
    match value {
        JsonVal::Null => out.push_str("null"),
        JsonVal::Bool(true) => out.push_str("true"),
        JsonVal::Bool(false) => out.push_str("false"),
        JsonVal::Int(n) => {
            write!(out, "{n}").map_err(|err| PlaygroundError::InvalidSpec(err.to_string()))?;
        }
        JsonVal::Float(f) => {
            if !f.is_finite() {
                return Err(PlaygroundError::NotFinite("JSON float".to_owned()));
            }
            let canonical = if *f == 0.0 { 0.0 } else { *f };
            write!(out, "{canonical}")
                .map_err(|err| PlaygroundError::InvalidSpec(err.to_string()))?;
        }
        JsonVal::Str(s) => write_escaped(out, s)?,
        JsonVal::Arr(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_value(out, item)?;
            }
            out.push(']');
        }
        JsonVal::Obj(map) => {
            out.push('{');
            for (idx, (key, val)) in map.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_escaped(out, key)?;
                out.push(':');
                write_value(out, val)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

fn write_escaped(out: &mut String, text: &str) -> Result<(), PlaygroundError> {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < '\u{0020}' => {
                let code = u32::from(c);
                write!(out, "\\u{code:04x}")
                    .map_err(|err| PlaygroundError::InvalidSpec(err.to_string()))?;
            }
            c => out.push(c),
        }
    }
    out.push('"');
    Ok(())
}
