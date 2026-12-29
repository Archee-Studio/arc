use std::collections::BTreeMap;

use crate::io::json::{JsonError, JsonVal};

const MAX_DEPTH: usize = 64;

pub fn parse_json(input: &str) -> Result<JsonVal, JsonError> {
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

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn next_byte(&mut self) -> Result<u8, JsonError> {
        let Some(b) = self.bytes.get(self.pos).copied() else {
            return Err(JsonError::UnexpectedEof { offset: self.pos });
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

    fn expect_literal(&mut self, literal: &[u8]) -> Result<(), JsonError> {
        for &expected in literal {
            let offset = self.pos;
            let got = self.next_byte()?;
            if got != expected {
                return Err(JsonError::UnexpectedByte { byte: got, offset });
            }
        }
        Ok(())
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonVal, JsonError> {
        if depth > MAX_DEPTH {
            return Err(JsonError::DepthExceeded {
                limit: MAX_DEPTH,
                offset: self.pos,
            });
        }
        let Some(b) = self.peek() else {
            return Err(JsonError::UnexpectedEof { offset: self.pos });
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
            other => Err(JsonError::UnexpectedByte {
                byte: other,
                offset: self.pos,
            }),
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonVal, JsonError> {
        let _open = self.next_byte()?;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos = self.pos.saturating_add(1);
            return Ok(JsonVal::Array(items));
        }
        loop {
            self.skip_ws();
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.next_byte()? {
                b',' => {}
                b']' => return Ok(JsonVal::Array(items)),
                byte => {
                    return Err(JsonError::UnexpectedByte {
                        byte,
                        offset: self.pos.saturating_sub(1),
                    });
                }
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonVal, JsonError> {
        let _open = self.next_byte()?;
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos = self.pos.saturating_add(1);
            return Ok(JsonVal::Object(map));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return match self.peek() {
                    Some(byte) => Err(JsonError::UnexpectedByte {
                        byte,
                        offset: self.pos,
                    }),
                    None => Err(JsonError::UnexpectedEof { offset: self.pos }),
                };
            }
            let key_offset = self.pos;
            let key = self.parse_string()?;
            if map.contains_key(&key) {
                return Err(JsonError::DuplicateKey {
                    key,
                    offset: key_offset,
                });
            }
            self.skip_ws();
            let colon_off = self.pos;
            let colon = self.next_byte()?;
            if colon != b':' {
                return Err(JsonError::UnexpectedByte {
                    byte: colon,
                    offset: colon_off,
                });
            }
            self.skip_ws();
            let val = self.parse_value(depth)?;
            let _prev = map.insert(key, val);
            self.skip_ws();
            match self.next_byte()? {
                b',' => {}
                b'}' => return Ok(JsonVal::Object(map)),
                byte => {
                    return Err(JsonError::UnexpectedByte {
                        byte,
                        offset: self.pos.saturating_sub(1),
                    });
                }
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, JsonError> {
        let _quote = self.next_byte()?;
        let mut out = String::new();
        let mut raw_start = self.pos;
        loop {
            let Some(b) = self.bytes.get(self.pos).copied() else {
                return Err(JsonError::UnexpectedEof { offset: self.pos });
            };
            if b == b'"' {
                self.flush_utf8(&mut out, raw_start, self.pos)?;
                self.pos = self.pos.saturating_add(1);
                return Ok(out);
            }
            if b == b'\\' {
                self.flush_utf8(&mut out, raw_start, self.pos)?;
                self.pos = self.pos.saturating_add(1);
                let ch = self.parse_escape()?;
                out.push(ch);
                raw_start = self.pos;
                continue;
            }
            if b < 0x20 {
                return Err(JsonError::ControlChar {
                    byte: b,
                    offset: self.pos,
                });
            }
            self.pos = self.pos.saturating_add(1);
        }
    }

    fn flush_utf8(&self, out: &mut String, start: usize, end: usize) -> Result<(), JsonError> {
        if start >= end {
            return Ok(());
        }
        let slice = self
            .bytes
            .get(start..end)
            .ok_or(JsonError::InvalidUtf8 { offset: start })?;
        let text = std::str::from_utf8(slice).map_err(|_err| JsonError::InvalidUtf8 {
            offset: start,
        })?;
        out.push_str(text);
        Ok(())
    }

    fn parse_escape(&mut self) -> Result<char, JsonError> {
        let offset = self.pos;
        match self.next_byte()? {
            b'"' => Ok('"'),
            b'\\' => Ok('\\'),
            b'/' => Ok('/'),
            b'b' => Ok('\u{0008}'),
            b'f' => Ok('\u{000C}'),
            b'n' => Ok('\n'),
            b'r' => Ok('\r'),
            b't' => Ok('\t'),
            b'u' => self.parse_unicode_escape(offset),
            _ => Err(JsonError::InvalidEscape { offset }),
        }
    }

    fn parse_unicode_escape(&mut self, offset: usize) -> Result<char, JsonError> {
        let first = self.parse_hex4(offset)?;
        if (0xD800..=0xDBFF).contains(&first) {
            let esc_off = self.pos;
            let slash = self.next_byte()?;
            let u_ch = self.next_byte()?;
            if slash != b'\\' || u_ch != b'u' {
                return Err(JsonError::InvalidUnicode { offset: esc_off });
            }
            let second = self.parse_hex4(esc_off)?;
            if !(0xDC00..=0xDFFF).contains(&second) {
                return Err(JsonError::InvalidUnicode { offset: esc_off });
            }
            let hi = u32::from(first.saturating_sub(0xD800));
            let lo = u32::from(second.saturating_sub(0xDC00));
            let code = 0x10000_u32
                .saturating_add(hi.wrapping_shl(10))
                .saturating_add(lo);
            return char::from_u32(code).ok_or(JsonError::InvalidUnicode { offset });
        }
        if (0xDC00..=0xDFFF).contains(&first) {
            return Err(JsonError::InvalidUnicode { offset });
        }
        char::from_u32(u32::from(first)).ok_or(JsonError::InvalidUnicode { offset })
    }

    fn parse_hex4(&mut self, offset: usize) -> Result<u16, JsonError> {
        let mut value: u16 = 0;
        for _ in 0..4 {
            let b = self.next_byte()?;
            let digit = match b {
                b'0'..=b'9' => u16::from(b.saturating_sub(b'0')),
                b'a'..=b'f' => u16::from(b.saturating_sub(b'a')).saturating_add(10),
                b'A'..=b'F' => u16::from(b.saturating_sub(b'A')).saturating_add(10),
                _ => return Err(JsonError::InvalidUnicode { offset }),
            };
            value = value.wrapping_shl(4) | digit;
        }
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<JsonVal, JsonError> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos = self.pos.saturating_add(1);
        }
        match self.peek() {
            Some(b'0') => {
                self.pos = self.pos.saturating_add(1);
                if self.peek().is_some_and(|b| b.is_ascii_digit()) {
                    return Err(JsonError::InvalidNumber {
                        text: self.slice_str(start, self.pos.saturating_add(1)),
                        offset: start,
                    });
                }
            }
            Some(b'1'..=b'9') => {
                while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                    self.pos = self.pos.saturating_add(1);
                }
            }
            _ => {
                return Err(JsonError::InvalidNumber {
                    text: self.slice_str(start, self.pos),
                    offset: start,
                });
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
                return Err(JsonError::InvalidNumber {
                    text: self.slice_str(start, self.pos),
                    offset: start,
                });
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
                return Err(JsonError::InvalidNumber {
                    text: self.slice_str(start, self.pos),
                    offset: start,
                });
            }
        }

        let text = self.slice_str(start, self.pos);
        if is_float {
            let num = text.parse::<f64>().map_err(|_err| JsonError::InvalidNumber {
                text: text.clone(),
                offset: start,
            })?;
            if !num.is_finite() {
                return Err(JsonError::InvalidNumber {
                    text,
                    offset: start,
                });
            }
            let canonical = if num == 0.0 { 0.0 } else { num };
            Ok(JsonVal::Num(canonical))
        } else if let Ok(int) = text.parse::<i64>() {
            Ok(JsonVal::Int(int))
        } else {
            let num = text.parse::<f64>().map_err(|_err| JsonError::InvalidNumber {
                text: text.clone(),
                offset: start,
            })?;
            if !num.is_finite() {
                return Err(JsonError::InvalidNumber {
                    text,
                    offset: start,
                });
            }
            Ok(JsonVal::Num(num))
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
