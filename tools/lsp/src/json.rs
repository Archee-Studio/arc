use std::collections::BTreeMap;

use crate::error::JsonError;

const MAX_DEPTH: usize = 64;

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
        let mut out = String::new();
        write_json(&mut out, self);
        out
    }
}

pub(crate) fn obj(entries: Vec<(&str, JsonValue)>) -> JsonValue {
    let mut map = BTreeMap::new();
    for (k, v) in entries {
        map.insert(k.to_owned(), v);
    }
    JsonValue::Object(map)
}

pub fn parse_json(input: &str) -> Result<JsonValue, JsonError> {
    let mut parser = Parser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    parser.skip_ws();
    let val = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos < parser.bytes.len() {
        return Err(JsonError::TrailingData { offset: parser.pos });
    }
    Ok(val)
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos = self.pos.saturating_add(1);
        Some(b)
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos = self.pos.saturating_add(1);
            } else {
                break;
            }
        }
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), JsonError> {
        match self.bump() {
            Some(b) if b == expected => Ok(()),
            Some(b) => Err(JsonError::UnexpectedByte {
                offset: self.pos.saturating_sub(1),
                byte: b,
            }),
            None => Err(JsonError::UnexpectedEof { offset: self.pos }),
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, JsonError> {
        if depth > MAX_DEPTH {
            return Err(JsonError::DepthLimit { offset: self.pos });
        }
        self.skip_ws();
        let b = self
            .peek()
            .ok_or(JsonError::UnexpectedEof { offset: self.pos })?;
        match b {
            b'n' => {
                self.expect_lit(b"null")?;
                Ok(JsonValue::Null)
            }
            b't' => {
                self.expect_lit(b"true")?;
                Ok(JsonValue::Bool(true))
            }
            b'f' => {
                self.expect_lit(b"false")?;
                Ok(JsonValue::Bool(false))
            }
            b'"' => Ok(JsonValue::Str(self.parse_string()?)),
            b'[' => self.parse_array(depth.saturating_add(1)),
            b'{' => self.parse_object(depth.saturating_add(1)),
            b'-' | b'0'..=b'9' => self.parse_number(),
            other => Err(JsonError::UnexpectedByte {
                offset: self.pos,
                byte: other,
            }),
        }
    }

    fn expect_lit(&mut self, lit: &[u8]) -> Result<(), JsonError> {
        for &want in lit {
            self.expect_byte(want)?;
        }
        Ok(())
    }

    fn parse_string(&mut self) -> Result<String, JsonError> {
        self.expect_byte(b'"')?;
        let mut out = String::new();
        loop {
            let b = self
                .bump()
                .ok_or(JsonError::UnexpectedEof { offset: self.pos })?;
            match b {
                b'"' => return Ok(out),
                b'\\' => self.parse_escape(&mut out)?,
                0x00..=0x1f => {
                    return Err(JsonError::UnexpectedByte {
                        offset: self.pos.saturating_sub(1),
                        byte: b,
                    });
                }
                0x20..=0x7f => out.push(char::from(b)),
                _ => {
                    let start = self.pos.saturating_sub(1);
                    let rest = self.bytes.get(start..).unwrap_or(&[]);
                    let ch = read_utf8_char(rest, start)?;
                    self.pos = start.saturating_add(ch.len_utf8());
                    out.push(ch);
                }
            }
        }
    }

    fn parse_escape(&mut self, out: &mut String) -> Result<(), JsonError> {
        let esc_off = self.pos;
        let esc = self.bump().ok_or(JsonError::UnexpectedEof { offset: esc_off })?;
        match esc {
            b'"' => out.push('"'),
            b'\\' => out.push('\\'),
            b'/' => out.push('/'),
            b'b' => out.push('\u{0008}'),
            b'f' => out.push('\u{000c}'),
            b'n' => out.push('\n'),
            b'r' => out.push('\r'),
            b't' => out.push('\t'),
            b'u' => {
                let code = self.parse_hex4(esc_off)?;
                if (0xd800..=0xdbff).contains(&code) {
                    self.expect_byte(b'\\')?;
                    self.expect_byte(b'u')?;
                    let low = self.parse_hex4(self.pos)?;
                    if !(0xdc00..=0xdfff).contains(&low) {
                        return Err(JsonError::InvalidUnicode { offset: esc_off });
                    }
                    let hi_off = code.saturating_sub(0xd800);
                    let lo_off = low.saturating_sub(0xdc00);
                    let scalar = 0x1_0000u32
                        .saturating_add(hi_off.saturating_mul(0x400))
                        .saturating_add(lo_off);
                    let ch = char::from_u32(scalar)
                        .ok_or(JsonError::InvalidUnicode { offset: esc_off })?;
                    out.push(ch);
                } else {
                    let ch = char::from_u32(code)
                        .ok_or(JsonError::InvalidUnicode { offset: esc_off })?;
                    out.push(ch);
                }
            }
            _ => return Err(JsonError::InvalidEscape { offset: esc_off }),
        }
        Ok(())
    }

    fn parse_hex4(&mut self, err_off: usize) -> Result<u32, JsonError> {
        let mut val: u32 = 0;
        for _ in 0..4 {
            let b = self
                .bump()
                .ok_or(JsonError::UnexpectedEof { offset: self.pos })?;
            let nibble = match b {
                b'0'..=b'9' => u32::from(b.saturating_sub(b'0')),
                b'a'..=b'f' => u32::from(b.saturating_sub(b'a')).saturating_add(10),
                b'A'..=b'F' => u32::from(b.saturating_sub(b'A')).saturating_add(10),
                _ => return Err(JsonError::InvalidUnicode { offset: err_off }),
            };
            val = val.saturating_mul(16).saturating_add(nibble);
        }
        Ok(val)
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, JsonError> {
        self.expect_byte(b'[')?;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos = self.pos.saturating_add(1);
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b']') => return Ok(JsonValue::Array(items)),
                Some(b) => {
                    return Err(JsonError::UnexpectedByte {
                        offset: self.pos.saturating_sub(1),
                        byte: b,
                    });
                }
                None => return Err(JsonError::UnexpectedEof { offset: self.pos }),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, JsonError> {
        self.expect_byte(b'{')?;
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos = self.pos.saturating_add(1);
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            self.expect_byte(b':')?;
            let val = self.parse_value(depth)?;
            map.insert(key, val);
            self.skip_ws();
            match self.bump() {
                Some(b',') => continue,
                Some(b'}') => return Ok(JsonValue::Object(map)),
                Some(b) => {
                    return Err(JsonError::UnexpectedByte {
                        offset: self.pos.saturating_sub(1),
                        byte: b,
                    });
                }
                None => return Err(JsonError::UnexpectedEof { offset: self.pos }),
            }
        }
    }

    fn parse_number(&mut self) -> Result<JsonValue, JsonError> {
        let start = self.pos;
        let mut is_float = false;
        if self.peek() == Some(b'-') {
            self.pos = self.pos.saturating_add(1);
        }
        match self.peek() {
            Some(b'0') => {
                self.pos = self.pos.saturating_add(1);
                if self.peek().is_some_and(|b| b.is_ascii_digit()) {
                    return Err(JsonError::InvalidNumber {
                        offset: start,
                        detail: "leading zero not allowed".to_owned(),
                    });
                }
            }
            Some(b'1'..=b'9') => {
                while let Some(b) = self.peek() {
                    if b.is_ascii_digit() {
                        self.pos = self.pos.saturating_add(1);
                    } else {
                        break;
                    }
                }
            }
            _ => {
                return Err(JsonError::InvalidNumber {
                    offset: start,
                    detail: "missing integer digits".to_owned(),
                });
            }
        }
        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos = self.pos.saturating_add(1);
            let frac_start = self.pos;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    self.pos = self.pos.saturating_add(1);
                } else {
                    break;
                }
            }
            if self.pos == frac_start {
                return Err(JsonError::InvalidNumber {
                    offset: start,
                    detail: "missing fractional digits".to_owned(),
                });
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_float = true;
            self.pos = self.pos.saturating_add(1);
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos = self.pos.saturating_add(1);
            }
            let exp_start = self.pos;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() {
                    self.pos = self.pos.saturating_add(1);
                } else {
                    break;
                }
            }
            if self.pos == exp_start {
                return Err(JsonError::InvalidNumber {
                    offset: start,
                    detail: "missing exponent digits".to_owned(),
                });
            }
        }
        let raw_bytes = self.bytes.get(start..self.pos).unwrap_or(&[]);
        let raw = std::str::from_utf8(raw_bytes)
            .map_err(|err| JsonError::InvalidUtf8 {
                detail: err.to_string(),
            })?;
        if !is_float && let Ok(v) = raw.parse::<i64>() {
            return Ok(JsonValue::Int(v));
        }
        let f = raw.parse::<f64>().map_err(|err| JsonError::InvalidNumber {
            offset: start,
            detail: err.to_string(),
        })?;
        if !f.is_finite() {
            return Err(JsonError::InvalidNumber {
                offset: start,
                detail: "number out of finite range".to_owned(),
            });
        }
        Ok(JsonValue::Float(f))
    }
}

fn read_utf8_char(bytes: &[u8], offset: usize) -> Result<char, JsonError> {
    let take = bytes.len().min(4);
    let slice = bytes.get(..take).unwrap_or(&[]);
    match std::str::from_utf8(slice) {
        Ok(s) => s.chars().next().ok_or(JsonError::UnexpectedEof { offset }),
        Err(err) => {
            let valid = err.valid_up_to();
            if valid > 0 {
                let good = slice.get(..valid).unwrap_or(&[]);
                let s = std::str::from_utf8(good).map_err(|e| JsonError::InvalidUtf8 {
                    detail: e.to_string(),
                })?;
                s.chars().next().ok_or(JsonError::UnexpectedEof { offset })
            } else {
                Err(JsonError::InvalidUtf8 {
                    detail: err.to_string(),
                })
            }
        }
    }
}

fn write_json(out: &mut String, val: &JsonValue) {
    match val {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonValue::Int(n) => out.push_str(&n.to_string()),
        JsonValue::Float(f) => {
            if f.is_finite() {
                out.push_str(&f.to_string());
            } else {
                out.push_str("null");
            }
        }
        JsonValue::Str(s) => write_json_str(out, s),
        JsonValue::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json(out, item);
            }
            out.push(']');
        }
        JsonValue::Object(map) => {
            out.push('{');
            for (i, (k, v)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json_str(out, k);
                out.push(':');
                write_json(out, v);
            }
            out.push('}');
        }
    }
}

fn write_json_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                out.push_str(&format!("\\u{:04x}", u32::from(c)));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}
