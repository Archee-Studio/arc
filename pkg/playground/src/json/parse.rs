use std::collections::BTreeMap;

use crate::error::PlaygroundError;
use crate::json::JsonVal;

const MAX_DEPTH: usize = 64;

pub(crate) fn parse_json(input: &str) -> Result<JsonVal, PlaygroundError> {
    let mut parser = Parser {
        bytes: input.as_bytes(),
        pos: 0,
    };
    parser.skip_ws();
    let val = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos < parser.bytes.len() {
        return Err(PlaygroundError::InvalidSpec(format!(
            "trailing JSON data at byte {}",
            parser.pos
        )));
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

    fn next_byte(&mut self) -> Result<u8, PlaygroundError> {
        let Some(b) = self.bytes.get(self.pos).copied() else {
            return Err(PlaygroundError::InvalidSpec(format!(
                "unexpected EOF at byte {}",
                self.pos
            )));
        };
        self.pos = self.pos.saturating_add(1);
        Ok(b)
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            match b {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos = self.pos.saturating_add(1),
                _ => break,
            }
        }
    }

    fn expect_literal(&mut self, literal: &[u8]) -> Result<(), PlaygroundError> {
        for &expected in literal {
            let offset = self.pos;
            let got = self.next_byte()?;
            if got != expected {
                return Err(PlaygroundError::InvalidSpec(format!(
                    "unexpected byte {got} at {offset}"
                )));
            }
        }
        Ok(())
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonVal, PlaygroundError> {
        if depth > MAX_DEPTH {
            return Err(PlaygroundError::InvalidSpec(
                "JSON nesting depth exceeded".to_owned(),
            ));
        }
        let Some(b) = self.peek() else {
            return Err(PlaygroundError::InvalidSpec(format!(
                "unexpected EOF at byte {}",
                self.pos
            )));
        };
        match b {
            b'n' => {
                self.expect_literal(b"null")?;
                Ok(JsonVal::Null)
            }
            b't' => {
                self.expect_literal(b"true")?;
                Ok(JsonVal::Bool(true))
            }
            b'f' => {
                self.expect_literal(b"false")?;
                Ok(JsonVal::Bool(false))
            }
            b'"' => self.parse_string().map(JsonVal::Str),
            b'[' => self.parse_array(depth.saturating_add(1)),
            b'{' => self.parse_object(depth.saturating_add(1)),
            b'-' | b'0'..=b'9' => self.parse_number(),
            other => Err(PlaygroundError::InvalidSpec(format!(
                "unexpected byte {other} at {}",
                self.pos
            ))),
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonVal, PlaygroundError> {
        let _open = self.next_byte()?;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos = self.pos.saturating_add(1);
            return Ok(JsonVal::Arr(items));
        }
        loop {
            self.skip_ws();
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.next_byte()? {
                b',' => {}
                b']' => return Ok(JsonVal::Arr(items)),
                byte => {
                    return Err(PlaygroundError::InvalidSpec(format!(
                        "unexpected byte {byte} in array"
                    )));
                }
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonVal, PlaygroundError> {
        let _open = self.next_byte()?;
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos = self.pos.saturating_add(1);
            return Ok(JsonVal::Obj(map));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(PlaygroundError::InvalidSpec(format!(
                    "expected object key at byte {}",
                    self.pos
                )));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            let colon = self.next_byte()?;
            if colon != b':' {
                return Err(PlaygroundError::InvalidSpec(format!(
                    "expected ':' after key {key}"
                )));
            }
            self.skip_ws();
            let val = self.parse_value(depth)?;
            let _ = map.insert(key, val);
            self.skip_ws();
            match self.next_byte()? {
                b',' => {}
                b'}' => return Ok(JsonVal::Obj(map)),
                byte => {
                    return Err(PlaygroundError::InvalidSpec(format!(
                        "unexpected byte {byte} in object"
                    )));
                }
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, PlaygroundError> {
        let _quote = self.next_byte()?;
        let mut out = String::new();
        let mut raw_start = self.pos;
        loop {
            let Some(b) = self.bytes.get(self.pos).copied() else {
                return Err(PlaygroundError::InvalidSpec("unterminated string".to_owned()));
            };
            if b == b'"' {
                self.flush_utf8(&mut out, raw_start, self.pos)?;
                self.pos = self.pos.saturating_add(1);
                return Ok(out);
            }
            if b == b'\\' {
                self.flush_utf8(&mut out, raw_start, self.pos)?;
                self.pos = self.pos.saturating_add(1);
                out.push(self.parse_escape()?);
                raw_start = self.pos;
                continue;
            }
            if b < 0x20 {
                return Err(PlaygroundError::InvalidSpec(format!(
                    "control byte {b} in string"
                )));
            }
            self.pos = self.pos.saturating_add(1);
        }
    }

    fn flush_utf8(&self, out: &mut String, start: usize, end: usize) -> Result<(), PlaygroundError> {
        if start >= end {
            return Ok(());
        }
        let slice = self
            .bytes
            .get(start..end)
            .ok_or_else(|| PlaygroundError::InvalidSpec("invalid UTF-8 slice".to_owned()))?;
        let text = std::str::from_utf8(slice)
            .map_err(|err| PlaygroundError::InvalidSpec(err.to_string()))?;
        out.push_str(text);
        Ok(())
    }

    fn parse_escape(&mut self) -> Result<char, PlaygroundError> {
        match self.next_byte()? {
            b'"' => Ok('"'),
            b'\\' => Ok('\\'),
            b'/' => Ok('/'),
            b'b' => Ok('\u{0008}'),
            b'f' => Ok('\u{000C}'),
            b'n' => Ok('\n'),
            b'r' => Ok('\r'),
            b't' => Ok('\t'),
            b'u' => self.parse_unicode_escape(),
            other => Err(PlaygroundError::InvalidSpec(format!(
                "invalid escape byte {other}"
            ))),
        }
    }

    fn parse_unicode_escape(&mut self) -> Result<char, PlaygroundError> {
        let first = self.parse_hex4()?;
        if (0xD800..=0xDBFF).contains(&first) {
            let slash = self.next_byte()?;
            let u_ch = self.next_byte()?;
            if slash != b'\\' || u_ch != b'u' {
                return Err(PlaygroundError::InvalidSpec(
                    "invalid surrogate pair".to_owned(),
                ));
            }
            let second = self.parse_hex4()?;
            if !(0xDC00..=0xDFFF).contains(&second) {
                return Err(PlaygroundError::InvalidSpec(
                    "invalid low surrogate".to_owned(),
                ));
            }
            let hi = u32::from(first.saturating_sub(0xD800));
            let lo = u32::from(second.saturating_sub(0xDC00));
            let code = 0x10000_u32
                .saturating_add(hi.wrapping_shl(10))
                .saturating_add(lo);
            return char::from_u32(code).ok_or_else(|| {
                PlaygroundError::InvalidSpec("invalid unicode scalar".to_owned())
            });
        }
        if (0xDC00..=0xDFFF).contains(&first) {
            return Err(PlaygroundError::InvalidSpec(
                "unexpected low surrogate".to_owned(),
            ));
        }
        char::from_u32(u32::from(first))
            .ok_or_else(|| PlaygroundError::InvalidSpec("invalid unicode scalar".to_owned()))
    }

    fn parse_hex4(&mut self) -> Result<u16, PlaygroundError> {
        let mut value: u16 = 0;
        for _ in 0..4 {
            let b = self.next_byte()?;
            let digit = match b {
                b'0'..=b'9' => u16::from(b.saturating_sub(b'0')),
                b'a'..=b'f' => u16::from(b.saturating_sub(b'a')).saturating_add(10),
                b'A'..=b'F' => u16::from(b.saturating_sub(b'A')).saturating_add(10),
                _ => {
                    return Err(PlaygroundError::InvalidSpec(
                        "invalid hex digit in unicode escape".to_owned(),
                    ));
                }
            };
            value = value.wrapping_shl(4) | digit;
        }
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<JsonVal, PlaygroundError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos = self.pos.saturating_add(1);
        }
        match self.peek() {
            Some(b'0') => {
                self.pos = self.pos.saturating_add(1);
                if self.peek().is_some_and(|b| b.is_ascii_digit()) {
                    return Err(PlaygroundError::InvalidSpec(
                        "leading zero in JSON number".to_owned(),
                    ));
                }
            }
            Some(b'1'..=b'9') => {
                while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                    self.pos = self.pos.saturating_add(1);
                }
            }
            _ => {
                return Err(PlaygroundError::InvalidSpec(
                    "invalid JSON number".to_owned(),
                ));
            }
        }
        let mut is_float = false;
        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos = self.pos.saturating_add(1);
            let mut saw_digit = false;
            while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                saw_digit = true;
                self.pos = self.pos.saturating_add(1);
            }
            if !saw_digit {
                return Err(PlaygroundError::InvalidSpec(
                    "trailing decimal in JSON number".to_owned(),
                ));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_float = true;
            self.pos = self.pos.saturating_add(1);
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos = self.pos.saturating_add(1);
            }
            let mut saw_digit = false;
            while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                saw_digit = true;
                self.pos = self.pos.saturating_add(1);
            }
            if !saw_digit {
                return Err(PlaygroundError::InvalidSpec(
                    "missing exponent in JSON number".to_owned(),
                ));
            }
        }
        let text = self.slice_str(start, self.pos);
        if is_float {
            let num = text
                .parse::<f64>()
                .map_err(|err| PlaygroundError::InvalidSpec(err.to_string()))?;
            if !num.is_finite() {
                return Err(PlaygroundError::NotFinite(text));
            }
            Ok(JsonVal::Float(if num == 0.0 { 0.0 } else { num }))
        } else if let Ok(int) = text.parse::<i64>() {
            Ok(JsonVal::Int(int))
        } else {
            let num = text
                .parse::<f64>()
                .map_err(|err| PlaygroundError::InvalidSpec(err.to_string()))?;
            if !num.is_finite() {
                return Err(PlaygroundError::NotFinite(text));
            }
            Ok(JsonVal::Float(num))
        }
    }

    fn slice_str(&self, start: usize, end: usize) -> String {
        let clamped_end = end.min(self.bytes.len());
        self.bytes
            .get(start..clamped_end)
            .and_then(|s| std::str::from_utf8(s).ok())
            .unwrap_or("")
            .to_owned()
    }
}
