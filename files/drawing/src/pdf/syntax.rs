use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(super) struct Stream {
    pub(super) dict: BTreeMap<String, Obj>,
    pub(super) raw: Vec<u8>,
}

#[derive(Clone, Debug)]
pub(super) enum Obj {
    Null,
    Bool,
    Int(i64),
    Real(f64),
    Name(String),
    Str,
    Array(Vec<Obj>),
    Dict(BTreeMap<String, Obj>),
    Ref(u32),
    Stream(Stream),
}

impl Obj {
    pub(super) fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Int(value) => i32::try_from(*value)
                .ok()
                .map(f64::from)
                .or_else(|| value.to_string().parse().ok()),
            Self::Real(value) => value.is_finite().then_some(*value),
            _ => None,
        }
    }

    pub(super) fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(value) => Some(*value),
            _ => None,
        }
    }

    pub(super) fn as_usize(&self) -> Option<usize> {
        usize::try_from(self.as_i64()?).ok()
    }

    pub(super) fn as_name(&self) -> Option<&str> {
        match self {
            Self::Name(name) => Some(name.as_str()),
            _ => None,
        }
    }

    pub(super) fn as_array(&self) -> Option<&[Obj]> {
        match self {
            Self::Array(items) => Some(items.as_slice()),
            _ => None,
        }
    }

    pub(super) fn as_dict(&self) -> Option<&BTreeMap<String, Obj>> {
        match self {
            Self::Dict(dict) => Some(dict),
            Self::Stream(stream) => Some(&stream.dict),
            _ => None,
        }
    }

    pub(super) fn as_stream(&self) -> Option<&Stream> {
        match self {
            Self::Stream(stream) => Some(stream),
            _ => None,
        }
    }
}

pub(super) struct Cursor<'a> {
    data: &'a [u8],
    pub(super) pos: usize,
}

pub(super) fn is_ws(byte: u8) -> bool {
    matches!(byte, 0 | 9 | 10 | 12 | 13 | 32)
}

pub(super) fn is_delim(byte: u8) -> bool {
    matches!(
        byte,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

impl<'a> Cursor<'a> {
    pub(super) fn new(data: &'a [u8], pos: usize) -> Self {
        Self { data, pos }
    }

    pub(super) fn peek(&self) -> Option<u8> {
        self.data.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.data.get(self.pos.checked_add(offset)?).copied()
    }

    fn bump(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.pos += 1;
        Some(byte)
    }

    pub(super) fn skip_ws(&mut self) {
        while let Some(byte) = self.peek() {
            if is_ws(byte) {
                self.pos += 1;
            } else if byte == b'%' {
                while let Some(next) = self.bump() {
                    if next == b'\n' || next == b'\r' {
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }

    pub(super) fn starts_with(&self, needle: &[u8]) -> bool {
        self.data
            .get(self.pos..)
            .is_some_and(|rest| rest.starts_with(needle))
    }

    pub(super) fn read_word(&mut self) -> Option<&'a [u8]> {
        self.skip_ws();
        let start = self.pos;
        while let Some(byte) = self.peek() {
            if is_ws(byte) || is_delim(byte) {
                break;
            }
            self.pos += 1;
        }
        if self.pos == start {
            None
        } else {
            self.data.get(start..self.pos)
        }
    }

    pub(super) fn read_name(&mut self) -> Option<String> {
        if self.peek() != Some(b'/') {
            return None;
        }
        self.pos += 1;
        let mut bytes = Vec::new();
        while let Some(byte) = self.peek() {
            if is_ws(byte) || is_delim(byte) {
                break;
            }
            self.pos += 1;
            if byte == b'#'
                && let (Some(a), Some(b)) = (
                    self.peek().and_then(hex_val),
                    self.peek_at(1).and_then(hex_val),
                )
            {
                self.pos += 2;
                bytes.push((a << 4) | b);
            } else {
                bytes.push(byte);
            }
        }
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn read_escape(&mut self, out: &mut Vec<u8>) {
        let Some(next) = self.bump() else { return };
        match next {
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'b' => out.push(8),
            b'f' => out.push(12),
            b'(' => out.push(b'('),
            b')' => out.push(b')'),
            b'\\' => out.push(b'\\'),
            b'\r' => {
                if self.peek() == Some(b'\n') {
                    self.pos += 1;
                }
            }
            b'\n' => {}
            b'0'..=b'7' => {
                let mut value = next - b'0';
                for _ in 0..2 {
                    if let Some(digit) = self.peek().filter(|byte| (b'0'..=b'7').contains(byte)) {
                        self.pos += 1;
                        value = value.wrapping_mul(8).wrapping_add(digit - b'0');
                    } else {
                        break;
                    }
                }
                out.push(value);
            }
            other => out.push(other),
        }
    }

    pub(super) fn read_literal_str(&mut self) -> Option<Vec<u8>> {
        if self.bump() != Some(b'(') {
            return None;
        }
        let mut out = Vec::new();
        let mut depth: usize = 1;
        while let Some(byte) = self.bump() {
            match byte {
                b'\\' => self.read_escape(&mut out),
                b'(' => {
                    depth += 1;
                    out.push(b'(');
                }
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(out);
                    }
                    out.push(b')');
                }
                b'\r' => {
                    if self.peek() == Some(b'\n') {
                        self.pos += 1;
                    }
                    out.push(b'\n');
                }
                other => out.push(other),
            }
        }
        Some(out)
    }

    pub(super) fn read_hex_str(&mut self) -> Option<Vec<u8>> {
        if self.bump() != Some(b'<') {
            return None;
        }
        let mut nibbles = Vec::new();
        while let Some(byte) = self.bump() {
            if byte == b'>' {
                break;
            }
            if let Some(value) = hex_val(byte) {
                nibbles.push(value);
            }
        }
        let mut out = Vec::with_capacity(nibbles.len().div_ceil(2));
        let mut iter = nibbles.into_iter();
        while let Some(high) = iter.next() {
            let low = iter.next().unwrap_or(0);
            out.push((high << 4) | low);
        }
        Some(out)
    }

    fn parse_number(word: &[u8]) -> Option<Obj> {
        let text = std::str::from_utf8(word).ok()?;
        if text.contains('.') {
            text.parse::<f64>().ok().map(Obj::Real)
        } else if let Ok(value) = text.parse::<i64>() {
            Some(Obj::Int(value))
        } else {
            text.parse::<f64>().ok().map(Obj::Real)
        }
    }

    fn read_array(&mut self, depth: usize) -> Option<Obj> {
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            if self.peek()? == b']' {
                self.pos += 1;
                return Some(Obj::Array(items));
            }
            items.push(self.read_obj(depth + 1)?);
        }
    }

    fn read_dict(&mut self, depth: usize) -> Option<BTreeMap<String, Obj>> {
        self.pos += 2;
        let mut dict = BTreeMap::new();
        loop {
            self.skip_ws();
            if self.starts_with(b">>") {
                self.pos += 2;
                return Some(dict);
            }
            let key = self.read_name()?;
            let value = self.read_obj(depth + 1)?;
            dict.insert(key, value);
        }
    }

    fn try_read_ref(&mut self, num: i64) -> Option<Obj> {
        let num = u32::try_from(num).ok()?;
        let saved = self.pos;
        let gen_word = self.read_word()?;
        let gen_text = std::str::from_utf8(gen_word).ok()?;
        let _gen = gen_text.parse::<u16>().ok()?;
        if self.read_word()? == b"R" {
            Some(Obj::Ref(num))
        } else {
            self.pos = saved;
            None
        }
    }

    fn read_stream_body(&mut self, dict: &BTreeMap<String, Obj>) -> Option<Vec<u8>> {
        let saved = self.pos;
        self.skip_ws();
        if !self.starts_with(b"stream") {
            self.pos = saved;
            return None;
        }
        let after = self.pos + 6;
        let start = if self.data.get(after..after + 2) == Some(b"\r\n") {
            after + 2
        } else if matches!(self.data.get(after), Some(b'\n' | b'\r')) {
            after + 1
        } else {
            self.pos = saved;
            return None;
        };
        let rest = self.data.get(start..)?;
        if let Some(len) = dict.get("Length").and_then(Obj::as_usize)
            && let Some(candidate) = rest.get(..len)
        {
            let mut probe = Cursor::new(self.data, start + len);
            probe.skip_ws();
            if probe.starts_with(b"endstream") {
                self.pos = probe.pos + 9;
                return Some(candidate.to_vec());
            }
        }
        let rel = find_bytes(rest, b"endstream")?;
        let mut end = rel;
        if rest.get(..end).is_some_and(|head| head.ends_with(b"\r\n")) {
            end = end.saturating_sub(2);
        } else if rest
            .get(..end)
            .is_some_and(|head| head.ends_with(b"\n") || head.ends_with(b"\r"))
        {
            end = end.saturating_sub(1);
        }
        self.pos = start + rel + 9;
        Some(rest.get(..end)?.to_vec())
    }

    pub(super) fn read_obj(&mut self, depth: usize) -> Option<Obj> {
        if depth > 64 {
            return None;
        }
        self.skip_ws();
        match self.peek()? {
            b'/' => self.read_name().map(Obj::Name),
            b'(' => {
                let _bytes = self.read_literal_str()?;
                Some(Obj::Str)
            }
            b'<' if self.peek_at(1) == Some(b'<') => {
                let dict = self.read_dict(depth)?;
                if let Some(raw) = self.read_stream_body(&dict) {
                    Some(Obj::Stream(Stream { dict, raw }))
                } else {
                    Some(Obj::Dict(dict))
                }
            }
            b'<' => {
                let _bytes = self.read_hex_str()?;
                Some(Obj::Str)
            }
            b'[' => self.read_array(depth),
            _ => {
                let word = self.read_word()?;
                match word {
                    b"null" => Some(Obj::Null),
                    b"true" | b"false" => Some(Obj::Bool),
                    _ => {
                        let parsed = Self::parse_number(word)?;
                        if let Obj::Int(num) = parsed
                            && num >= 0
                            && let Some(reference) = self.try_read_ref(num)
                        {
                            return Some(reference);
                        }
                        Some(parsed)
                    }
                }
            }
        }
    }
}

pub(super) fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

pub(super) fn rfind_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(haystack.len());
    }
    haystack
        .windows(needle.len())
        .rposition(|window| window == needle)
}

pub(super) fn decode_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let (pairs, _) = rest.as_chunks::<2>();
        let units = pairs.iter().map(|&pair| u16::from_be_bytes(pair));
        return char::decode_utf16(units)
            .map(|ch| ch.unwrap_or('\u{FFFD}'))
            .collect();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF])
        && let Ok(text) = std::str::from_utf8(rest)
    {
        return text.to_owned();
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    bytes.iter().copied().map(char::from).collect()
}

pub(super) fn decode_ascii_hex(data: &[u8]) -> Vec<u8> {
    let mut nibbles = Vec::new();
    for byte in data {
        if *byte == b'>' {
            break;
        }
        if let Some(value) = hex_val(*byte) {
            nibbles.push(value);
        }
    }
    let mut out = Vec::with_capacity(nibbles.len().div_ceil(2));
    let mut iter = nibbles.into_iter();
    while let Some(high) = iter.next() {
        out.push((high << 4) | iter.next().unwrap_or(0));
    }
    out
}

pub(super) fn unpack_obj_stream(raw: &[u8], count: usize, first: usize) -> Vec<(u32, Obj)> {
    let mut header = Cursor::new(raw, 0);
    let mut pairs = Vec::with_capacity(count);
    for _ in 0..count {
        let Some(num) = header
            .read_word()
            .and_then(|word| std::str::from_utf8(word).ok())
            .and_then(|text| text.parse::<u32>().ok())
        else {
            break;
        };
        let Some(offset) = header
            .read_word()
            .and_then(|word| std::str::from_utf8(word).ok())
            .and_then(|text| text.parse::<usize>().ok())
        else {
            break;
        };
        pairs.push((num, offset));
    }
    let mut out = Vec::with_capacity(pairs.len());
    for (num, offset) in pairs {
        let Some(start) = first.checked_add(offset) else {
            continue;
        };
        let mut cursor = Cursor::new(raw, start);
        if let Some(obj) = cursor.read_obj(0) {
            out.push((num, obj));
        }
    }
    out
}
