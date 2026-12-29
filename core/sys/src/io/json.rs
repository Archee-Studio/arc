use std::collections::BTreeMap;

use thiserror::Error;

pub use crate::io::json_parse::parse_json;

const HEX_LOWER: [u8; 16] = *b"0123456789abcdef";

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
    #[error("duplicate object key '{key}' at byte {offset}")]
    DuplicateKey { key: String, offset: usize },
    #[error("non-finite float cannot be encoded in JSON")]
    NonFiniteNumber,
}

#[derive(Clone, Debug, PartialEq)]
pub enum JsonVal {
    Null,
    Bool(bool),
    Int(i64),
    Num(f64),
    Str(String),
    Array(Vec<JsonVal>),
    Object(BTreeMap<String, JsonVal>),
}

impl JsonVal {
    #[must_use]
    pub fn empty_obj() -> Self {
        Self::Object(BTreeMap::new())
    }

    #[must_use]
    pub fn obj_from<const N: usize>(entries: [(&str, JsonVal); N]) -> Self {
        let mut map = BTreeMap::new();
        for (key, value) in entries {
            let _prev = map.insert(key.to_owned(), value);
        }
        Self::Object(map)
    }

    #[must_use]
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s.as_str()),
            Self::Null
            | Self::Bool(_)
            | Self::Int(_)
            | Self::Num(_)
            | Self::Array(_)
            | Self::Object(_) => None,
        }
    }

    #[must_use]
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(n) => Some(*n),
            Self::Null
            | Self::Bool(_)
            | Self::Num(_)
            | Self::Str(_)
            | Self::Array(_)
            | Self::Object(_) => None,
        }
    }

    #[must_use]
    pub fn as_u32(&self) -> Option<u32> {
        self.as_i64().and_then(|n| u32::try_from(n).ok())
    }

    #[must_use]
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Num(f) => f.is_finite().then_some(*f),
            Self::Int(n) => n.to_string().parse::<f64>().ok().filter(|v| v.is_finite()),
            Self::Null
            | Self::Bool(_)
            | Self::Str(_)
            | Self::Array(_)
            | Self::Object(_) => None,
        }
    }

    #[must_use]
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            Self::Null
            | Self::Int(_)
            | Self::Num(_)
            | Self::Str(_)
            | Self::Array(_)
            | Self::Object(_) => None,
        }
    }

    #[must_use]
    pub fn as_array(&self) -> Option<&[JsonVal]> {
        match self {
            Self::Array(items) => Some(items.as_slice()),
            Self::Null
            | Self::Bool(_)
            | Self::Int(_)
            | Self::Num(_)
            | Self::Str(_)
            | Self::Object(_) => None,
        }
    }

    #[must_use]
    pub fn as_object(&self) -> Option<&BTreeMap<String, JsonVal>> {
        match self {
            Self::Object(map) => Some(map),
            Self::Null
            | Self::Bool(_)
            | Self::Int(_)
            | Self::Num(_)
            | Self::Str(_)
            | Self::Array(_) => None,
        }
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<&JsonVal> {
        self.as_object().and_then(|map| map.get(key))
    }

    #[must_use]
    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Self::as_str)
    }

    #[must_use]
    pub fn get_i64(&self, key: &str) -> Option<i64> {
        self.get(key).and_then(Self::as_i64)
    }

    #[must_use]
    pub fn get_u32(&self, key: &str) -> Option<u32> {
        self.get(key).and_then(Self::as_u32)
    }

    #[must_use]
    pub fn get_f64(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(Self::as_f64)
    }

    #[must_use]
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(Self::as_bool)
    }

    #[must_use]
    pub fn get_array(&self, key: &str) -> Option<&[JsonVal]> {
        self.get(key).and_then(Self::as_array)
    }

    #[must_use]
    pub fn get_object(&self, key: &str) -> Option<&BTreeMap<String, JsonVal>> {
        self.get(key).and_then(Self::as_object)
    }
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

#[must_use]
pub fn encode_json(value: &JsonVal) -> String {
    let mut out = String::new();
    write_value_lossy(&mut out, value);
    out
}

pub fn encode_canonical(value: &JsonVal) -> Result<String, JsonError> {
    let mut out = String::new();
    write_value_strict(&mut out, value)?;
    Ok(out)
}

pub fn encode_pretty(value: &JsonVal) -> Result<String, JsonError> {
    let mut out = String::new();
    write_pretty(&mut out, value, 0)?;
    out.push('\n');
    Ok(out)
}

#[must_use]
pub fn escape_json_str(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    push_escaped_interior(&mut out, text);
    out
}

#[must_use]
pub fn quote_json_str(text: &str) -> String {
    let mut out = String::with_capacity(text.len().saturating_add(2));
    push_quoted(&mut out, text);
    out
}

fn push_indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

fn write_pretty(out: &mut String, value: &JsonVal, depth: usize) -> Result<(), JsonError> {
    match value {
        JsonVal::Null | JsonVal::Bool(_) | JsonVal::Int(_) | JsonVal::Num(_) | JsonVal::Str(_) => {
            write_value_strict(out, value)?;
        }
        JsonVal::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return Ok(());
            }
            out.push_str("[\n");
            let child_depth = depth.saturating_add(1);
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push_str(",\n");
                }
                push_indent(out, child_depth);
                write_pretty(out, item, child_depth)?;
            }
            out.push('\n');
            push_indent(out, depth);
            out.push(']');
        }
        JsonVal::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return Ok(());
            }
            out.push_str("{\n");
            let child_depth = depth.saturating_add(1);
            for (idx, (key, val)) in map.iter().enumerate() {
                if idx > 0 {
                    out.push_str(",\n");
                }
                push_indent(out, child_depth);
                push_quoted(out, key);
                out.push_str(": ");
                write_pretty(out, val, child_depth)?;
            }
            out.push('\n');
            push_indent(out, depth);
            out.push('}');
        }
    }
    Ok(())
}

fn write_value_strict(out: &mut String, value: &JsonVal) -> Result<(), JsonError> {
    match value {
        JsonVal::Null => out.push_str("null"),
        JsonVal::Bool(true) => out.push_str("true"),
        JsonVal::Bool(false) => out.push_str("false"),
        JsonVal::Int(n) => out.push_str(&n.to_string()),
        JsonVal::Num(f) => {
            if !f.is_finite() {
                return Err(JsonError::NonFiniteNumber);
            }
            let canonical = if *f == 0.0 { 0.0 } else { *f };
            out.push_str(&canonical.to_string());
        }
        JsonVal::Str(s) => push_quoted(out, s),
        JsonVal::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_value_strict(out, item)?;
            }
            out.push(']');
        }
        JsonVal::Object(map) => {
            out.push('{');
            for (idx, (key, val)) in map.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                push_quoted(out, key);
                out.push(':');
                write_value_strict(out, val)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

fn write_value_lossy(out: &mut String, value: &JsonVal) {
    match value {
        JsonVal::Null => out.push_str("null"),
        JsonVal::Bool(true) => out.push_str("true"),
        JsonVal::Bool(false) => out.push_str("false"),
        JsonVal::Int(n) => out.push_str(&n.to_string()),
        JsonVal::Num(f) => {
            if f.is_finite() {
                let canonical = if *f == 0.0 { 0.0 } else { *f };
                out.push_str(&canonical.to_string());
            } else {
                out.push_str("null");
            }
        }
        JsonVal::Str(s) => push_quoted(out, s),
        JsonVal::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_value_lossy(out, item);
            }
            out.push(']');
        }
        JsonVal::Object(map) => {
            out.push('{');
            for (idx, (key, val)) in map.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                push_quoted(out, key);
                out.push(':');
                write_value_lossy(out, val);
            }
            out.push('}');
        }
    }
}

fn push_quoted(out: &mut String, text: &str) {
    out.push('"');
    push_escaped_interior(out, text);
    out.push('"');
}

fn push_escaped_interior(out: &mut String, text: &str) {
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
                out.push_str("\\u");
                for shift in [12_u32, 8, 4, 0] {
                    let nibble = usize::try_from((code >> shift) & 0x0f).unwrap_or(0);
                    if let Some(&digit) = HEX_LOWER.get(nibble) {
                        out.push(char::from(digit));
                    }
                }
            }
            c => out.push(c),
        }
    }
}
