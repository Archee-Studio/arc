use super::PcbError;

const MAX_DEPTH: usize = 128;

#[derive(Debug, Clone)]
pub(super) enum Sexpr {
    Atom(String),
    List(Vec<Sexpr>),
}

impl Sexpr {
    pub(super) fn as_atom(&self) -> Option<&str> {
        match self {
            Self::Atom(s) => Some(s.as_str()),
            Self::List(_) => None,
        }
    }

    pub(super) fn as_list(&self) -> Option<&[Self]> {
        match self {
            Self::List(items) => Some(items.as_slice()),
            Self::Atom(_) => None,
        }
    }

    pub(super) fn tag(&self) -> Option<&str> {
        self.as_list()?.first()?.as_atom()
    }

    pub(super) fn child(&self, key: &str) -> Option<&[Self]> {
        let items = self.as_list()?;
        for item in items.iter().skip(1) {
            if item.tag() == Some(key) {
                return item.as_list();
            }
        }
        None
    }

    pub(super) fn f64_at(&self, idx: usize) -> Option<f64> {
        let raw = self.as_list()?.get(idx)?.as_atom()?;
        raw.parse::<f64>().ok().filter(|v| v.is_finite())
    }
}

fn parse_quoted(bytes: &[u8], src: &str, pos: &mut usize) -> Result<String, PcbError> {
    *pos += 1;
    let mut out = String::new();
    while let Some(&b) = bytes.get(*pos) {
        if b == b'"' {
            *pos += 1;
            return Ok(out);
        }
        if b == b'\\' {
            *pos += 1;
            let next = bytes
                .get(*pos)
                .ok_or_else(|| PcbError::Parse("unterminated escape".to_owned()))?;
            out.push(match *next {
                b'n' => '\n',
                b'r' => '\r',
                b't' => '\t',
                other => char::from(other),
            });
            *pos += 1;
        } else {
            let ch = src
                .get(*pos..)
                .and_then(|s| s.chars().next())
                .ok_or_else(|| PcbError::Parse("invalid utf-8".to_owned()))?;
            out.push(ch);
            *pos += ch.len_utf8();
        }
    }
    Err(PcbError::Parse("unterminated string".to_owned()))
}

pub(super) fn parse_sexpr(src: &str) -> Result<Sexpr, PcbError> {
    let bytes = src.as_bytes();
    let mut pos = 0usize;
    let mut stack: Vec<Vec<Sexpr>> = Vec::new();
    let mut root: Option<Sexpr> = None;

    while let Some(&b) = bytes.get(pos) {
        if b.is_ascii_whitespace() {
            pos += 1;
            continue;
        }
        if b == b'(' {
            if stack.len() >= MAX_DEPTH {
                return Err(PcbError::Parse("sexpr nesting exceeds limit".to_owned()));
            }
            stack.push(Vec::new());
            pos += 1;
            continue;
        }
        if b == b')' {
            pos += 1;
            let finished = stack
                .pop()
                .ok_or_else(|| PcbError::Parse("unexpected ')'".to_owned()))?;
            let node = Sexpr::List(finished);
            if let Some(parent) = stack.last_mut() {
                parent.push(node);
            } else if root.is_some() {
                return Err(PcbError::Parse("multiple root expressions".to_owned()));
            } else {
                root = Some(node);
            }
            continue;
        }
        let atom = if b == b'"' {
            parse_quoted(bytes, src, &mut pos)?
        } else {
            let start = pos;
            while let Some(&c) = bytes.get(pos) {
                if c.is_ascii_whitespace() || matches!(c, b'(' | b')' | b'"') {
                    break;
                }
                pos += 1;
            }
            src.get(start..pos).unwrap_or("").to_owned()
        };
        let node = Sexpr::Atom(atom);
        if let Some(parent) = stack.last_mut() {
            parent.push(node);
        } else if root.is_some() {
            return Err(PcbError::Parse("multiple root expressions".to_owned()));
        } else {
            root = Some(node);
        }
    }

    if !stack.is_empty() {
        return Err(PcbError::Parse("unclosed '('".to_owned()));
    }
    root.ok_or_else(|| PcbError::Parse("empty kicad_pcb input".to_owned()))
}
