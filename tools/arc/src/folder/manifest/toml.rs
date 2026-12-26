use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SectionKind {
    Table,
    Array,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) key: String,
    pub(crate) value: String,
    pub(crate) list: Option<Vec<String>>,
    pub(crate) line: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Section {
    pub(crate) name: String,
    pub(crate) kind: SectionKind,
    pub(crate) line: usize,
    pub(crate) entries: Vec<Entry>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Document {
    pub(crate) root: Vec<Entry>,
    pub(crate) sections: Vec<Section>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SyntaxError {
    pub(crate) line: usize,
    pub(crate) message: String,
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

pub(crate) fn parse_document(input: &str) -> Result<Document, SyntaxError> {
    let mut doc = Document {
        root: Vec::new(),
        sections: Vec::with_capacity(input.len() / 128),
    };
    let mut current: Option<usize> = None;

    for (idx, raw) in input.lines().enumerate() {
        let line_no = idx.saturating_add(1);
        let stripped = strip_comment(raw, line_no)?;
        let line = stripped.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("[[") {
            let name = rest
                .strip_suffix("]]")
                .map(str::trim)
                .filter(|s| valid_ident(s))
                .ok_or_else(|| SyntaxError {
                    line: line_no,
                    message: format!("malformed array table header `{line}`"),
                })?;
            doc.sections.push(Section {
                name: name.to_owned(),
                kind: SectionKind::Array,
                line: line_no,
                entries: Vec::new(),
            });
            current = Some(doc.sections.len().saturating_sub(1));
            continue;
        }
        if let Some(rest) = line.strip_prefix('[') {
            let name = rest
                .strip_suffix(']')
                .map(str::trim)
                .filter(|s| valid_ident(s))
                .ok_or_else(|| SyntaxError {
                    line: line_no,
                    message: format!("malformed table header `{line}`"),
                })?;
            doc.sections.push(Section {
                name: name.to_owned(),
                kind: SectionKind::Table,
                line: line_no,
                entries: Vec::new(),
            });
            current = Some(doc.sections.len().saturating_sub(1));
            continue;
        }
        let (raw_key, raw_value) = line.split_once('=').ok_or_else(|| SyntaxError {
            line: line_no,
            message: format!("expected `key = \"value\"`, got `{line}`"),
        })?;
        let key = raw_key.trim();
        if !valid_ident(key) {
            return Err(SyntaxError {
                line: line_no,
                message: format!("invalid key `{key}`"),
            });
        }
        let raw_trimmed = raw_value.trim();
        let (value, list) = if raw_trimmed.starts_with('[') {
            (
                String::new(),
                Some(parse_string_list(raw_trimmed, line_no)?),
            )
        } else {
            (parse_string(raw_trimmed, line_no)?, None)
        };
        let entry = Entry {
            key: key.to_owned(),
            value,
            list,
            line: line_no,
        };
        match current.and_then(|pos| doc.sections.get_mut(pos)) {
            Some(section) => section.entries.push(entry),
            None => doc.root.push(entry),
        }
    }

    Ok(doc)
}

pub(crate) fn quote_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len().saturating_add(2));
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn valid_ident(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn strip_comment(line: &str, line_no: usize) -> Result<&str, SyntaxError> {
    let bytes = line.as_bytes();
    let Some(first) = bytes
        .iter()
        .position(|&byte| byte == b'"' || byte == b'\'' || byte == b'#')
    else {
        return Ok(line);
    };
    if bytes.get(first) == Some(&b'#') {
        return Ok(line.get(..first).unwrap_or(line));
    }
    let mut in_basic = bytes.get(first) == Some(&b'"');
    let mut in_literal = bytes.get(first) == Some(&b'\'');
    let mut escaped = false;
    let mut idx = first.saturating_add(1);

    while let Some(&byte) = bytes.get(idx) {
        if in_basic {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_basic = false;
            }
        } else if in_literal {
            if byte == b'\'' {
                in_literal = false;
            }
        } else {
            match byte {
                b'"' => in_basic = true,
                b'\'' => in_literal = true,
                b'#' => return Ok(line.get(..idx).unwrap_or(line)),
                _ => {}
            }
        }
        idx = idx.saturating_add(1);
    }

    if in_basic || in_literal {
        return Err(SyntaxError {
            line: line_no,
            message: "unterminated string literal".to_owned(),
        });
    }
    Ok(line)
}

fn parse_string(raw: &str, line_no: usize) -> Result<String, SyntaxError> {
    if let Some(inner) = raw.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        if inner.as_bytes().contains(&b'\'') {
            return Err(SyntaxError {
                line: line_no,
                message: format!("unexpected quote inside literal string `{raw}`"),
            });
        }
        return Ok(inner.to_owned());
    }
    let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return Err(SyntaxError {
            line: line_no,
            message: format!("expected quoted string value, got `{raw}`"),
        });
    };
    if !inner.as_bytes().contains(&b'\\') {
        return Ok(inner.to_owned());
    }
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        let next = chars.next().ok_or_else(|| SyntaxError {
            line: line_no,
            message: "dangling escape at end of string".to_owned(),
        })?;
        match next {
            '"' => out.push('"'),
            '\\' => out.push('\\'),
            'n' => out.push('\n'),
            'r' => out.push('\r'),
            't' => out.push('\t'),
            other => {
                return Err(SyntaxError {
                    line: line_no,
                    message: format!("unsupported escape `\\{other}`"),
                });
            }
        }
    }
    Ok(out)
}

fn parse_string_list(raw: &str, line_no: usize) -> Result<Vec<String>, SyntaxError> {
    let Some(inner) = raw.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return Err(SyntaxError {
            line: line_no,
            message: format!("malformed array value `{raw}`"),
        });
    };
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    let mut start = 0usize;
    let mut in_basic = false;
    let mut in_literal = false;
    let mut escaped = false;
    for (idx, ch) in trimmed.char_indices() {
        if in_basic {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_basic = false;
            }
        } else if in_literal {
            if ch == '\'' {
                in_literal = false;
            }
        } else {
            match ch {
                '"' => in_basic = true,
                '\'' => in_literal = true,
                ',' => {
                    let piece = trimmed.get(start..idx).unwrap_or("").trim();
                    items.push(parse_string(piece, line_no)?);
                    start = idx.saturating_add(1);
                }
                _ => {}
            }
        }
    }
    if in_basic || in_literal {
        return Err(SyntaxError {
            line: line_no,
            message: "unterminated string literal in array".to_owned(),
        });
    }
    let tail = trimmed.get(start..).unwrap_or("").trim();
    if !tail.is_empty() {
        items.push(parse_string(tail, line_no)?);
    }
    Ok(items)
}
