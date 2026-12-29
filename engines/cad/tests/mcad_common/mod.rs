use std::collections::BTreeMap;

use arc_cad::mcad::{
    validate_glb, GLB_CHUNK_BIN, GLB_CHUNK_HEADER_SIZE, GLB_CHUNK_JSON, GLB_HEADER_SIZE,
};

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(BTreeMap<String, JsonVal>),
}

impl JsonVal {
    pub(crate) fn as_obj(&self) -> Result<&BTreeMap<String, JsonVal>, String> {
        match self {
            Self::Obj(m) => Ok(m),
            _ => Err("expected json object".to_owned()),
        }
    }

    pub(crate) fn as_arr(&self) -> Result<&[JsonVal], String> {
        match self {
            Self::Arr(a) => Ok(a),
            _ => Err("expected json array".to_owned()),
        }
    }

    pub(crate) fn as_str(&self) -> Result<&str, String> {
        match self {
            Self::Str(s) => Ok(s),
            _ => Err("expected json string".to_owned()),
        }
    }

    pub(crate) fn as_num(&self) -> Result<f64, String> {
        match self {
            Self::Num(n) => Ok(*n),
            _ => Err("expected json number".to_owned()),
        }
    }

    pub(crate) fn as_usize(&self) -> Result<usize, String> {
        let n = self.as_num()?;
        let rounded = n.round();
        if !n.is_finite() || n < 0.0 || (n - rounded).abs() > 1e-9 {
            return Err(format!("expected non-negative integer, got {n}"));
        }
        format!("{rounded:.0}").parse::<usize>().map_err(|err| err.to_string())
    }

    pub(crate) fn get<'a>(&'a self, key: &str) -> Result<&'a JsonVal, String> {
        self.as_obj()?.get(key).ok_or_else(|| format!("missing key {key}"))
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self { bytes: input.as_bytes(), pos: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.pos += 1;
        }
    }

    fn eat(&mut self, expected: u8) -> Result<(), String> {
        self.skip_ws();
        match self.peek() {
            Some(b) if b == expected => {
                self.pos += 1;
                Ok(())
            }
            other => Err(format!("expected {}, got {other:?} at {}", char::from(expected), self.pos)),
        }
    }

    fn parse_val(&mut self) -> Result<JsonVal, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_obj(),
            Some(b'[') => self.parse_arr(),
            Some(b'"') => self.parse_str().map(JsonVal::Str),
            Some(b't') => self.parse_lit(b"true", JsonVal::Bool(true)),
            Some(b'f') => self.parse_lit(b"false", JsonVal::Bool(false)),
            Some(b'n') => self.parse_lit(b"null", JsonVal::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_num().map(JsonVal::Num),
            other => Err(format!("unexpected byte {other:?} at {}", self.pos)),
        }
    }

    fn parse_lit(&mut self, lit: &[u8], val: JsonVal) -> Result<JsonVal, String> {
        let end = self.pos.checked_add(lit.len()).ok_or("overflow")?;
        if self.bytes.get(self.pos..end) == Some(lit) {
            self.pos = end;
            Ok(val)
        } else {
            Err(format!("invalid literal at {}", self.pos))
        }
    }

    fn parse_str(&mut self) -> Result<String, String> {
        self.eat(b'"')?;
        let mut out = String::new();
        while let Some(b) = self.peek() {
            self.pos += 1;
            if b == b'"' {
                return Ok(out);
            }
            if b == b'\\' {
                let esc = self.peek().ok_or("unterminated escape")?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{08}'),
                    b'f' => out.push('\u{0C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    _ => return Err(format!("unsupported escape {esc}")),
                }
            } else {
                out.push(char::from(b));
            }
        }
        Err("unterminated string".to_owned())
    }

    fn parse_num(&mut self) -> Result<f64, String> {
        let start = self.pos;
        while matches!(self.peek(), Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) {
            self.pos += 1;
        }
        let slice = self.bytes.get(start..self.pos).ok_or("bad number slice")?;
        let text = std::str::from_utf8(slice).map_err(|err| err.to_string())?;
        text.parse::<f64>().map_err(|err| format!("bad number {text}: {err}"))
    }

    fn parse_arr(&mut self) -> Result<JsonVal, String> {
        self.eat(b'[')?;
        let mut out = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Arr(out));
        }
        loop {
            out.push(self.parse_val()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonVal::Arr(out));
                }
                other => return Err(format!("expected , or ], got {other:?}")),
            }
        }
    }

    fn parse_obj(&mut self) -> Result<JsonVal, String> {
        self.eat(b'{')?;
        let mut out = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Obj(out));
        }
        loop {
            let key = self.parse_str()?;
            self.eat(b':')?;
            let val = self.parse_val()?;
            let _prev = out.insert(key, val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Obj(out));
                }
                other => return Err(format!("expected , or }}, got {other:?}")),
            }
        }
    }
}

pub(crate) fn read_u32_le(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let end = offset.checked_add(4).ok_or("offset overflow")?;
    let s = bytes.get(offset..end).ok_or("truncated u32")?;
    let (Some(&b0), Some(&b1), Some(&b2), Some(&b3)) =
        (s.first(), s.get(1), s.get(2), s.get(3))
    else {
        return Err("short u32".to_owned());
    };
    Ok(u32::from_le_bytes([b0, b1, b2, b3]))
}

pub(crate) fn read_f32_le(bytes: &[u8], offset: usize) -> Result<f32, String> {
    Ok(f32::from_bits(read_u32_le(bytes, offset)?))
}

pub(crate) fn extract_chunks(glb: &[u8]) -> Result<(JsonVal, &[u8]), String> {
    let _summary = validate_glb(glb).map_err(|err| err.to_string())?;
    let json_len = usize::try_from(read_u32_le(glb, GLB_HEADER_SIZE)?).map_err(|e| e.to_string())?;
    if read_u32_le(glb, GLB_HEADER_SIZE + 4)? != GLB_CHUNK_JSON {
        return Err("chunk 0 is not JSON".to_owned());
    }
    let json_start = GLB_HEADER_SIZE + GLB_CHUNK_HEADER_SIZE;
    let json_end = json_start + json_len;
    let json_str = std::str::from_utf8(glb.get(json_start..json_end).ok_or("bad json range")?)
        .map_err(|err| err.to_string())?;
    let doc = JsonParser::new(json_str).parse_val()?;

    let bin_len = usize::try_from(read_u32_le(glb, json_end)?).map_err(|e| e.to_string())?;
    if read_u32_le(glb, json_end + 4)? != GLB_CHUNK_BIN {
        return Err("chunk 1 is not BIN".to_owned());
    }
    let bin_start = json_end + GLB_CHUNK_HEADER_SIZE;
    let bin = glb.get(bin_start..bin_start + bin_len).ok_or("bad bin range")?;
    Ok((doc, bin))
}

pub(crate) fn approx(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}
