use super::table::{SIG_AT, SIG_VAL, scan_flag};
use super::{Cursor, Span, TokenKind, number};
use crate::report::{Report, Reporter};
use crate::unit::{Unit, atom_bytes, parse_unit_bytes};

const FLAG_WORD: u8 = 1;
const FLAG_UNIT: u8 = 2;
const FLAG_UNIT_SEP: u8 = 4;
const FLAG_AFTER_STOP: u8 = 8;

#[inline]
fn is_unit_start_byte(bytes: &[u8], gap: usize) -> bool {
    let Some(&first) = bytes.get(gap) else {
        return false;
    };
    if first.is_ascii_alphabetic() {
        return true;
    }
    matches!(
        (first, bytes.get(gap + 1).copied()),
        (0xc2, Some(0xb5 | 0xb0)) | (0xce, Some(0xbc))
    )
}

#[inline]
fn is_after_unit_blocked(cursor: &Cursor<'_>, end: usize) -> bool {
    let Some(&byte) = cursor.bytes.get(end) else {
        return false;
    };
    if byte < 0x80 {
        return (scan_flag(byte) & FLAG_AFTER_STOP) != 0;
    }
    cursor
        .text
        .get(end..)
        .and_then(|s| s.chars().next())
        .is_some_and(|ch| matches!(ch, '(' | '_') || ch.is_alphanumeric())
}

pub(crate) fn is_iso_fit_class(word: &str) -> bool {
    let bytes = word.as_bytes();
    let len = bytes.len();
    if !(2..=4).contains(&len) {
        return false;
    }
    let mut split = 0_usize;
    while let Some(&b) = bytes.get(split) {
        if !b.is_ascii_alphabetic() {
            break;
        }
        split += 1;
    }
    let dlen = len - split;
    if !(1..=2).contains(&split) || !(1..=2).contains(&dlen) {
        return false;
    }
    let Some(&c0) = bytes.first() else {
        return false;
    };
    let upper = c0.is_ascii_uppercase();
    let known = if split == 1 {
        matches!(
            c0 | 0x20,
            b'a' | b'b'
                | b'c'
                | b'd'
                | b'e'
                | b'f'
                | b'g'
                | b'h'
                | b'j'
                | b'k'
                | b'm'
                | b'n'
                | b'p'
                | b'r'
                | b's'
                | b't'
                | b'u'
                | b'v'
                | b'x'
                | b'y'
                | b'z'
        )
    } else {
        let Some(&c1) = bytes.get(1) else {
            return false;
        };
        if c1.is_ascii_uppercase() != upper {
            return false;
        }
        matches!(
            [c0 | 0x20, c1 | 0x20],
            [b'c', b'd'] | [b'e', b'f'] | [b'f', b'g'] | [b'j', b's'] | [b'z', b'a' | b'b' | b'c']
        )
    };
    if !known {
        return false;
    }
    let Some(digits) = bytes.get(split..) else {
        return false;
    };
    let mut grade = 0_u16;
    for &byte in digits {
        if !byte.is_ascii_digit() {
            return false;
        }
        grade = grade * 10 + u16::from(byte - b'0');
    }
    grade <= 18
}

fn scan_unit_from(cursor: &mut Cursor<'_>, gap: usize) -> Option<Unit> {
    let bytes = cursor.bytes;
    if !is_unit_start_byte(bytes, gap) {
        return None;
    }
    let mut end = gap;
    let mut depth = 0_usize;
    let mut prev = 0_u8;
    let mut has_sep = false;
    while let Some(&byte) = bytes.get(end) {
        if byte < 0x80 {
            let flags = scan_flag(byte);
            if (flags & FLAG_UNIT) == 0 {
                break;
            }
            if byte == b'-' && prev != b'^' {
                break;
            }
            if byte == b'/' && bytes.get(end + 1) == Some(&b'/') {
                break;
            }
            if byte == b'(' {
                if depth == 0 && !matches!(prev, b'/' | b'*') {
                    break;
                }
                depth += 1;
            } else if byte == b')' {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            if (flags & FLAG_UNIT_SEP) != 0 {
                has_sep = true;
            }
            prev = byte;
            end += 1;
        } else if matches!(
            (byte, bytes.get(end + 1).copied()),
            (0xc2, Some(0xb5 | 0xb0)) | (0xce, Some(0xbc))
        ) {
            prev = 0;
            end += 2;
        } else {
            break;
        }
    }
    if !has_sep {
        let slice = bytes.get(gap..end)?;
        let (dims, factor, offset) = atom_bytes(slice)?;
        if is_after_unit_blocked(cursor, end) {
            return None;
        }
        let name = cursor.text.get(gap..end)?.to_owned();
        cursor.at = end;
        return Some(Unit {
            name,
            dims,
            factor,
            offset,
        });
    }
    loop {
        if let Some(slice) = bytes.get(gap..end)
            && let Some((dims, factor, offset)) = parse_unit_bytes(slice)
        {
            if is_after_unit_blocked(cursor, end) {
                return None;
            }
            let name = cursor.text.get(gap..end)?.to_owned();
            cursor.at = end;
            return Some(Unit {
                name,
                dims,
                factor,
                offset,
            });
        }
        let mut cut = end;
        let mut found = None;
        while cut > gap {
            cut -= 1;
            if let Some(&b) = bytes.get(cut)
                && (scan_flag(b) & FLAG_UNIT_SEP) != 0
            {
                found = Some(cut);
                break;
            }
        }
        end = found?;
        if end == gap {
            return None;
        }
    }
}

#[inline]
pub(super) fn number_unit(cursor: &mut Cursor<'_>) -> Option<Unit> {
    let mut gap = cursor.at;
    while cursor.bytes.get(gap) == Some(&b' ') {
        gap += 1;
    }
    scan_unit_from(cursor, gap)
}

#[inline]
fn number_unit_tight(cursor: &mut Cursor<'_>) -> Option<Unit> {
    scan_unit_from(cursor, cursor.at)
}

#[inline]
pub(super) fn scan_scale(cursor: &mut Cursor<'_>, num: f64, num_span: Span) -> Option<TokenKind> {
    if cursor.bytes.get(cursor.at) != Some(&b':')
        || !cursor
            .bytes
            .get(cursor.at + 1)
            .is_some_and(u8::is_ascii_digit)
    {
        return None;
    }
    let saved = cursor.at;
    cursor.at += 1;
    let denom_start = cursor.at;
    let Some(denom) = number(cursor) else {
        cursor.at = saved;
        return None;
    };
    let blocked = match cursor.bytes.get(cursor.at) {
        None => false,
        Some(&b) if b < 0x80 => (scan_flag(b) & FLAG_WORD) != 0 || matches!(b, b'%' | b':'),
        Some(_) => cursor.rest().chars().next().is_some_and(|c| {
            c.is_alphanumeric()
                || matches!(c, '_' | '%' | ':' | '\u{00b5}' | '\u{03bc}' | '\u{00b0}')
        }),
    };
    if blocked {
        cursor.at = saved;
        return None;
    }
    let denom_span = Span {
        start: denom_start,
        end: cursor.at,
    };
    Some(TokenKind::Scale {
        num,
        num_span,
        denom,
        denom_span,
    })
}

pub(super) fn scan_asym_tol(cursor: &mut Cursor<'_>) -> Option<TokenKind> {
    if cursor.bytes.get(cursor.at) != Some(&b'+')
        || !cursor
            .bytes
            .get(cursor.at + 1)
            .is_some_and(u8::is_ascii_digit)
    {
        return None;
    }
    let saved = cursor.at;
    cursor.at += 1;
    let up_start = cursor.at;
    let Some(up_val) = number(cursor) else {
        cursor.at = saved;
        return None;
    };
    let up_unit = if cursor.bytes.get(cursor.at) == Some(&b'/') {
        None
    } else {
        number_unit_tight(cursor)
    };
    let up_span = Span {
        start: up_start,
        end: cursor.at,
    };
    if cursor.bytes.get(cursor.at) != Some(&b'/')
        || cursor.bytes.get(cursor.at + 1) != Some(&b'-')
        || !cursor
            .bytes
            .get(cursor.at + 2)
            .is_some_and(u8::is_ascii_digit)
    {
        cursor.at = saved;
        return None;
    }
    cursor.at += 2;
    let lo_start = cursor.at;
    let Some(lo_val) = number(cursor) else {
        cursor.at = saved;
        return None;
    };
    let lo_unit = number_unit(cursor);
    let lo_span = Span {
        start: lo_start,
        end: cursor.at,
    };
    Some(TokenKind::AsymTol {
        upper: Box::new((up_val, up_unit, up_span)),
        lower: Box::new((lo_val, lo_unit, lo_span)),
    })
}

#[inline]
pub(super) fn scan_fit_pair(
    cursor: &mut Cursor<'_>,
    prev_sig: u8,
    last_sig: u8,
    first: &str,
) -> Option<TokenKind> {
    if last_sig != SIG_AT || prev_sig != SIG_VAL {
        return None;
    }
    if cursor.bytes.get(cursor.at) != Some(&b'/')
        || !cursor
            .bytes
            .get(cursor.at + 1)
            .is_some_and(u8::is_ascii_alphabetic)
        || !is_iso_fit_class(first)
    {
        return None;
    }
    let saved = cursor.at;
    cursor.at += 1;
    let second = cursor.take_word();
    if !is_iso_fit_class(second) {
        cursor.at = saved;
        return None;
    }
    Some(TokenKind::FitPair(format!("{first}/{second}")))
}

fn strip_common_indent(raw: &str) -> String {
    let trimmed = raw
        .strip_prefix("\r\n")
        .or_else(|| raw.strip_prefix('\n'))
        .unwrap_or(raw);
    let mut end = trimmed.len();
    if let Some(pos) = trimmed.rfind('\n') {
        let tail = trimmed.get(pos + 1..).unwrap_or("");
        if tail.bytes().all(|b| matches!(b, b' ' | b'\t' | b'\r')) {
            end = pos;
        }
    } else if trimmed.bytes().all(|b| matches!(b, b' ' | b'\t' | b'\r')) {
        return String::new();
    }
    let body = trimmed.get(..end).unwrap_or("");
    let mut min_indent = usize::MAX;
    for line in body.split('\n') {
        let clean = line.trim_end_matches('\r');
        if !clean.is_empty() {
            let indent = clean
                .bytes()
                .take_while(|b| *b == b' ' || *b == b'\t')
                .count();
            min_indent = min_indent.min(indent);
        }
    }
    let min_indent = if min_indent == usize::MAX {
        0
    } else {
        min_indent
    };
    let mut out = String::with_capacity(body.len());
    for (idx, line) in body.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let clean = line.trim_end_matches('\r');
        if !clean.is_empty() {
            out.push_str(clean.get(min_indent..).unwrap_or(clean));
        }
    }
    out
}

pub(super) fn scan_raw_text(
    cursor: &mut Cursor<'_>,
    start: usize,
    reporter: &mut Reporter<'_>,
    reports: &mut Vec<Report>,
) -> String {
    cursor.at += 3;
    let body_start = cursor.at;
    let bytes = cursor.bytes;
    let mut pos = body_start;
    let mut body_end = None;
    while let Some(tail) = bytes.get(pos..) {
        let Some(rel) = tail.iter().position(|b| *b == b'"') else {
            pos = bytes.len();
            break;
        };
        let at = pos + rel;
        if bytes.get(at + 1) == Some(&b'"') && bytes.get(at + 2) == Some(&b'"') {
            body_end = Some(at);
            pos = at + 3;
            break;
        }
        pos = at + 1;
    }
    cursor.at = pos;
    let Some(end) = body_end else {
        let span = Span {
            start,
            end: cursor.at,
        };
        reports.push(reporter.report(
            span,
            "this multi-line text never ends",
            "close it with \"\"\"",
        ));
        return strip_common_indent(cursor.text.get(body_start..cursor.at).unwrap_or(""));
    };
    strip_common_indent(cursor.text.get(body_start..end).unwrap_or(""))
}
