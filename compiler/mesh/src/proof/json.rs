const MAX_JSON_DEPTH: usize = 64;

pub(super) enum JsonValue {
    Null,
    Bool,
    Number(f64),
    Str(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub(super) fn get(&self, key: &str) -> Option<&Self> {
        let Self::Object(entries) = self else {
            return None;
        };
        entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub(super) fn as_array(&self) -> Option<&[Self]> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    pub(super) fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }

    pub(super) fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(v) if v.is_finite() => Some(*v),
            _ => None,
        }
    }

    pub(super) fn as_usize(&self) -> Option<usize> {
        match self {
            Self::Number(v) if v.is_finite() && *v >= 0.0 && v.fract().abs() < f64::EPSILON => {
                format!("{v:.0}").parse::<usize>().ok()
            }
            _ => None,
        }
    }
}

pub(super) struct JsonParser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\n' | b'\r' | b'\t') {
                self.pos = self.pos.saturating_add(1);
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn take(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos = self.pos.saturating_add(1);
        Some(b)
    }

    pub(super) fn parse(mut self) -> Option<JsonValue> {
        let value = self.parse_value(0)?;
        self.skip_ws();
        (self.pos == self.bytes.len()).then_some(value)
    }

    fn parse_value(&mut self, depth: usize) -> Option<JsonValue> {
        if depth > MAX_JSON_DEPTH {
            return None;
        }
        self.skip_ws();
        match self.peek()? {
            b'"' => self.parse_string().map(JsonValue::Str),
            b'{' => self.parse_object(depth.saturating_add(1)),
            b'[' => self.parse_array(depth.saturating_add(1)),
            b't' => self.consume_literal(b"true", JsonValue::Bool),
            b'f' => self.consume_literal(b"false", JsonValue::Bool),
            b'n' => self.consume_literal(b"null", JsonValue::Null),
            b'-' | b'0'..=b'9' => self.parse_number().map(JsonValue::Number),
            _ => None,
        }
    }

    fn consume_literal(&mut self, lit: &[u8], out: JsonValue) -> Option<JsonValue> {
        let end = self.pos.checked_add(lit.len())?;
        if self.bytes.get(self.pos..end)? == lit {
            self.pos = end;
            Some(out)
        } else {
            None
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        if self.take()? != b'"' {
            return None;
        }
        let mut start = self.pos;
        let mut out: Option<String> = None;
        loop {
            let tail = self.bytes.get(start..)?;
            let rel = tail
                .iter()
                .position(|&b| b == b'"' || b == b'\\' || b < 0x20)?;
            let stop = start.saturating_add(rel);
            let &b = tail.get(rel)?;
            let chunk = self.text.get(start..stop)?;
            match b {
                b'"' => {
                    self.pos = stop.saturating_add(1);
                    return Some(match out {
                        Some(mut buf) => {
                            buf.push_str(chunk);
                            buf
                        }
                        None => chunk.to_owned(),
                    });
                }
                b'\\' => {
                    let buf = out.get_or_insert_with(String::new);
                    buf.push_str(chunk);
                    self.pos = stop.saturating_add(1);
                    self.parse_escape(buf)?;
                    start = self.pos;
                }
                _ => return None,
            }
        }
    }

    fn parse_escape(&mut self, out: &mut String) -> Option<()> {
        let esc = self.take()?;
        match esc {
            b'"' => out.push('"'),
            b'\\' => out.push('\\'),
            b'/' => out.push('/'),
            b'b' => out.push('\u{08}'),
            b'f' => out.push('\u{0c}'),
            b'n' => out.push('\n'),
            b'r' => out.push('\r'),
            b't' => out.push('\t'),
            b'u' => {
                let end = self.pos.checked_add(4)?;
                let hex = self.text.get(self.pos..end)?;
                if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return None;
                }
                let code = u32::from_str_radix(hex, 16).ok()?;
                self.pos = end;
                out.push(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER));
            }
            _ => return None,
        }
        Some(())
    }

    fn parse_number(&mut self) -> Option<f64> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos = self.pos.saturating_add(1);
        }
        match self.take()? {
            b'0' => {}
            b'1'..=b'9' => {
                while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                    self.pos = self.pos.saturating_add(1);
                }
            }
            _ => return None,
        }
        if self.peek() == Some(b'.') {
            self.pos = self.pos.saturating_add(1);
            let frac_start = self.pos;
            while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                self.pos = self.pos.saturating_add(1);
            }
            if self.pos == frac_start {
                return None;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos = self.pos.saturating_add(1);
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos = self.pos.saturating_add(1);
            }
            let exp_start = self.pos;
            while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                self.pos = self.pos.saturating_add(1);
            }
            if self.pos == exp_start {
                return None;
            }
        }
        let raw = self.text.get(start..self.pos)?;
        let value = raw.parse::<f64>().ok()?;
        value.is_finite().then_some(value)
    }

    fn parse_array(&mut self, depth: usize) -> Option<JsonValue> {
        if self.take()? != b'[' {
            return None;
        }
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos = self.pos.saturating_add(1);
            return Some(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.take()? {
                b',' => continue,
                b']' => return Some(JsonValue::Array(items)),
                _ => return None,
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Option<JsonValue> {
        if self.take()? != b'{' {
            return None;
        }
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos = self.pos.saturating_add(1);
            return Some(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.take()? != b':' {
                return None;
            }
            let value = self.parse_value(depth)?;
            entries.push((key, value));
            self.skip_ws();
            match self.take()? {
                b',' => continue,
                b'}' => return Some(JsonValue::Object(entries)),
                _ => return None,
            }
        }
    }
}
