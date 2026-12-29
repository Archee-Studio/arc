#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PerCitation {
    pub(crate) expr_start: usize,
    pub(crate) lit_start: usize,
    pub(crate) lit_end: usize,
    pub(crate) raw: String,
    pub(crate) single: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StdImportRef<'a> {
    pub(crate) namespace: &'a str,
    pub(crate) module: &'a str,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

pub(crate) fn ident_span_at(text: &str, offset: usize) -> Option<(usize, usize, &str)> {
    let bytes = text.as_bytes();
    let mut start = offset.min(bytes.len());
    while start > 0 {
        let prev = bytes.get(start.saturating_sub(1)).copied()?;
        if is_ident_byte(prev) {
            start = start.saturating_sub(1);
        } else {
            break;
        }
    }
    let mut end = offset.min(bytes.len());
    while let Some(&b) = bytes.get(end) {
        if is_ident_byte(b) {
            end = end.saturating_add(1);
        } else {
            break;
        }
    }
    if start >= end {
        return None;
    }
    Some((start, end, text.get(start..end)?))
}

pub(crate) fn trailing_ident(s: &str) -> &str {
    let bytes = s.as_bytes();
    let mut start = bytes.len();
    while start > 0 {
        match bytes.get(start.saturating_sub(1)).copied() {
            Some(b) if is_ident_byte(b) => start = start.saturating_sub(1),
            _ => break,
        }
    }
    s.get(start..).unwrap_or("")
}

fn skip_line_comment(bytes: &[u8], mut i: usize) -> usize {
    i = i.saturating_add(2);
    while let Some(&cb) = bytes.get(i) {
        i = i.saturating_add(1);
        if cb == b'\n' {
            break;
        }
    }
    i
}

fn skip_ws_and_comments(bytes: &[u8], mut i: usize) -> usize {
    while let Some(&b) = bytes.get(i) {
        if b.is_ascii_whitespace() {
            i = i.saturating_add(1);
        } else if b == b'/' && bytes.get(i.saturating_add(1)).copied() == Some(b'/') {
            i = skip_line_comment(bytes, i);
        } else {
            break;
        }
    }
    i
}

fn scan_raw_string_literal(bytes: &[u8], r_start: usize) -> Option<usize> {
    if bytes.get(r_start).copied() != Some(b'r')
        || bytes.get(r_start.saturating_add(1)).copied() != Some(b'"')
    {
        return None;
    }
    let mut i = r_start.saturating_add(2);
    while let Some(&b) = bytes.get(i) {
        if b == b'"' {
            return Some(i.saturating_add(1));
        }
        i = i.saturating_add(1);
    }
    None
}

fn scan_string_literal(text: &str, quote_start: usize) -> Option<(usize, String)> {
    let bytes = text.as_bytes();
    if bytes.get(quote_start).copied() != Some(b'"') {
        return None;
    }
    let mut i = quote_start.saturating_add(1);
    while let Some(&b) = bytes.get(i) {
        if b == b'\\' {
            let next_start = i.saturating_add(1);
            let step = text
                .get(next_start..)
                .and_then(|s| s.chars().next())
                .map_or(0, char::len_utf8);
            i = next_start.saturating_add(step);
        } else if b == b'"' {
            let inner = text.get(quote_start.saturating_add(1)..i)?.to_owned();
            return Some((i.saturating_add(1), inner));
        } else {
            i = i.saturating_add(1);
        }
    }
    None
}

pub(crate) fn collect_per_citations(text: &str) -> Vec<PerCitation> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while let Some(&b) = bytes.get(i) {
        if b == b'/' && bytes.get(i.saturating_add(1)).copied() == Some(b'/') {
            i = skip_line_comment(bytes, i);
            continue;
        }
        if b == b'"' {
            i = scan_string_literal(text, i).map_or(bytes.len(), |(end, _)| end);
            continue;
        }
        if is_ident_byte(b) {
            let start = i;
            while let Some(&cb) = bytes.get(i) {
                if is_ident_byte(cb) {
                    i = i.saturating_add(1);
                } else {
                    break;
                }
            }
            if text.get(start..i) == Some("r") && bytes.get(i).copied() == Some(b'"') {
                i = scan_raw_string_literal(bytes, start).unwrap_or(bytes.len());
                continue;
            }
            if text.get(start..i) == Some("per") {
                i = read_per_target(text, bytes, start, i, &mut out);
            }
            continue;
        }
        i = i.saturating_add(1);
    }
    out
}

fn read_per_target(
    text: &str,
    bytes: &[u8],
    expr_start: usize,
    after_per: usize,
    out: &mut Vec<PerCitation>,
) -> usize {
    let next = skip_ws_and_comments(bytes, after_per);
    match bytes.get(next).copied() {
        Some(b'"') => {
            if let Some((lit_end, raw)) = scan_string_literal(text, next) {
                out.push(PerCitation {
                    expr_start,
                    lit_start: next,
                    lit_end,
                    raw,
                    single: true,
                });
                return lit_end;
            }
            after_per
        }
        Some(b'[') => {
            let mut cur = next.saturating_add(1);
            while cur < bytes.len() {
                cur = skip_ws_and_comments(bytes, cur);
                match bytes.get(cur).copied() {
                    Some(b'"') => {
                        if let Some((lit_end, raw)) = scan_string_literal(text, cur) {
                            out.push(PerCitation {
                                expr_start,
                                lit_start: cur,
                                lit_end,
                                raw,
                                single: false,
                            });
                            cur = lit_end;
                        } else {
                            return bytes.len();
                        }
                    }
                    Some(b',') => cur = cur.saturating_add(1),
                    Some(b']') => return cur.saturating_add(1),
                    _ => break,
                }
            }
            after_per
        }
        _ => after_per,
    }
}

pub(crate) fn find_per_citation_at(text: &str, offset: usize) -> Option<PerCitation> {
    let citations = collect_per_citations(text);
    citations
        .iter()
        .find(|c| offset >= c.lit_start && offset <= c.lit_end)
        .or_else(|| {
            citations
                .iter()
                .find(|c| c.single && offset >= c.expr_start && offset <= c.lit_end)
        })
        .cloned()
}

pub(crate) fn is_in_string(text: &str, offset: usize) -> bool {
    let bytes = text.as_bytes();
    let limit = offset.min(bytes.len());
    let mut i = 0usize;
    while i < limit {
        let Some(&b) = bytes.get(i) else {
            break;
        };
        if b == b'/' && bytes.get(i.saturating_add(1)).copied() == Some(b'/') {
            i = skip_line_comment(bytes, i);
            continue;
        }
        if b == b'"' {
            match scan_string_literal(text, i) {
                Some((end, _)) => {
                    if limit < end {
                        return true;
                    }
                    i = end;
                }
                None => return true,
            }
            continue;
        }
        if is_ident_byte(b) {
            let start = i;
            while let Some(&cb) = bytes.get(i) {
                if is_ident_byte(cb) {
                    i = i.saturating_add(1);
                } else {
                    break;
                }
            }
            if i.saturating_sub(start) == 1
                && b == b'r'
                && bytes.get(i).copied() == Some(b'"')
            {
                match scan_raw_string_literal(bytes, start) {
                    Some(end) => {
                        if limit > start.saturating_add(1) && limit < end {
                            return true;
                        }
                        i = end;
                    }
                    None => return limit > start.saturating_add(1),
                }
            }
            continue;
        }
        i = i.saturating_add(1);
    }
    false
}

pub(crate) fn is_in_cad_block(text: &str, offset: usize) -> bool {
    let bytes = text.as_bytes();
    let limit = offset.min(bytes.len());
    let mut stack: Vec<bool> = Vec::new();
    let mut prev_tokens: Vec<&str> = Vec::new();
    let mut i = 0usize;
    while i < limit {
        let Some(&b) = bytes.get(i) else {
            break;
        };
        if b == b'/' && bytes.get(i.saturating_add(1)).copied() == Some(b'/') {
            i = skip_line_comment(bytes, i);
            continue;
        }
        if b == b'"' {
            i = scan_string_literal(text, i).map_or(limit, |(end, _)| end);
            prev_tokens.clear();
            continue;
        }
        if b == b'{' {
            let parent_cad = stack.last().copied().unwrap_or(false);
            let is_cad = parent_cad
                || matches!(
                    prev_tokens.as_slice(),
                    [.., "Cad"] | [.., "cad", "="] | [.., "cad", ":"]
                );
            stack.push(is_cad);
            prev_tokens.clear();
            i = i.saturating_add(1);
            continue;
        }
        if b == b'}' {
            let _ = stack.pop();
            prev_tokens.clear();
            i = i.saturating_add(1);
            continue;
        }
        if is_ident_byte(b) {
            let start = i;
            while let Some(&cb) = bytes.get(i) {
                if is_ident_byte(cb) {
                    i = i.saturating_add(1);
                } else {
                    break;
                }
            }
            if text.get(start..i) == Some("r") && bytes.get(i).copied() == Some(b'"') {
                i = scan_raw_string_literal(bytes, start).unwrap_or(limit);
                prev_tokens.clear();
                continue;
            }
            if let Some(tok) = text.get(start..i) {
                prev_tokens.push(tok);
                if prev_tokens.len() > 3 {
                    prev_tokens.remove(0);
                }
            }
            continue;
        }
        if b == b'=' || b == b':' {
            if let Some(tok) = text.get(i..i.saturating_add(1)) {
                prev_tokens.push(tok);
                if prev_tokens.len() > 3 {
                    prev_tokens.remove(0);
                }
            }
            i = i.saturating_add(1);
            continue;
        }
        if !b.is_ascii_whitespace() {
            prev_tokens.clear();
        }
        i = i.saturating_add(1);
    }
    stack.last().copied().unwrap_or(false)
}

pub(crate) fn find_std_import_at(text: &str, offset: usize) -> Option<StdImportRef<'_>> {
    let bytes = text.as_bytes();
    let clamped = offset.min(bytes.len());
    let mut line_start = clamped;
    while line_start > 0 && bytes.get(line_start.saturating_sub(1)).copied() != Some(b'\n') {
        line_start = line_start.saturating_sub(1);
    }
    let mut line_end = clamped;
    while let Some(&b) = bytes.get(line_end) {
        if b == b'\n' {
            break;
        }
        line_end = line_end.saturating_add(1);
    }
    let line = text.get(line_start..line_end)?;
    let leading_ws = line.len().saturating_sub(line.trim_start().len());
    let trimmed = line.get(leading_ws..)?;
    let after_use = trimmed
        .strip_prefix("use")
        .and_then(|s| s.strip_prefix(|c: char| c.is_ascii_whitespace()))?;
    let path_start_in_line =
        leading_ws.saturating_add(trimmed.len().saturating_sub(after_use.trim_start().len()));
    let path_part = line.get(path_start_in_line..)?;
    let path_len = path_part
        .bytes()
        .position(|b| b.is_ascii_whitespace() || matches!(b, b'{' | b'}' | b';'))
        .unwrap_or(path_part.len());
    let path = path_part.get(..path_len)?;
    let rest = path.strip_prefix("std/")?;
    let (namespace, module) = rest.split_once('/')?;
    if module.is_empty() || module.contains('/') {
        return None;
    }
    let start = line_start.saturating_add(path_start_in_line);
    let end = start.saturating_add(path_len);
    if offset < start || offset > end {
        return None;
    }
    Some(StdImportRef {
        namespace,
        module,
        start,
        end,
    })
}
