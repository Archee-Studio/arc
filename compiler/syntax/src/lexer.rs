use serde::{Deserialize, Serialize};

use crate::report::{Report, Reporter, Source};
use crate::unit::{Unit, unit};

mod scan;
mod table;

pub(crate) use scan::is_iso_fit_class;
use table::{
    CLS_DIGIT, CLS_DOT, CLS_HASH, CLS_MARK1, CLS_MARK2, CLS_NL, CLS_NON_ASCII, CLS_PLUS, CLS_QUOTE,
    CLS_SLASH, CLS_WORD, CLS_WS, POW10_U32, SIG_AT, SIG_OTHER, SIG_VAL, byte_class, is_word_byte,
    match_multi_mark, single_mark,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    #[must_use]
    pub const fn to(self, other: Self) -> Self {
        Self {
            start: self.start,
            end: other.end,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    Word(String),
    Number {
        value: f64,
        unit: Option<Unit>,
        fit: Option<String>,
    },
    Percent(f64),
    Scale {
        num: f64,
        num_span: Span,
        denom: f64,
        denom_span: Span,
    },
    AsymTol {
        upper: Box<(f64, Option<Unit>, Span)>,
        lower: Box<(f64, Option<Unit>, Span)>,
    },
    FitPair(String),
    Text(String),
    Mark(&'static str),
    Comment,
    Newline,
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

struct Cursor<'a> {
    text: &'a str,
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    #[inline]
    fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            at: 0,
        }
    }

    #[inline]
    fn rest(&self) -> &'a str {
        self.text.get(self.at..).unwrap_or("")
    }

    #[inline]
    fn byte(&self, offset: usize) -> Option<u8> {
        self.bytes.get(offset).copied()
    }

    #[inline]
    fn take_word(&mut self) -> &'a str {
        let start = self.at;
        let tail = self.bytes.get(start..).unwrap_or(&[]);
        let len = tail
            .iter()
            .position(|b| !is_word_byte(*b))
            .unwrap_or(tail.len());
        self.at = start + len;
        self.text.get(start..self.at).unwrap_or("")
    }

    #[inline]
    fn skip_to_newline(&mut self) {
        if let Some(tail) = self.bytes.get(self.at..) {
            let len = tail.iter().position(|b| *b == b'\n').unwrap_or(tail.len());
            self.at += len;
        }
    }

    #[inline]
    fn skip_ws(&mut self) {
        if let Some(tail) = self.bytes.get(self.at..) {
            let len = tail
                .iter()
                .position(|b| byte_class(*b) != CLS_WS)
                .unwrap_or(tail.len());
            self.at += len;
        }
    }
}

fn parse_grouped_number(digits: &str) -> Option<f64> {
    if digits.len() <= 64 {
        let mut buf = [0_u8; 64];
        let mut len = 0_usize;
        for &byte in digits.as_bytes() {
            if byte != b'_'
                && let Some(slot) = buf.get_mut(len)
            {
                *slot = byte;
                len += 1;
            }
        }
        return std::str::from_utf8(buf.get(..len)?)
            .ok()
            .and_then(|clean| clean.parse().ok());
    }
    digits.replace('_', "").parse().ok()
}

fn number(cursor: &mut Cursor<'_>) -> Option<f64> {
    let bytes = cursor.bytes;
    let start = cursor.at;
    let mut end = start;
    let mut seen_dot = false;
    let mut has_under = false;
    let mut fast_ok = true;
    let mut mant = 0_u32;
    let mut frac_digits = 0_usize;
    while let Some(&byte) = bytes.get(end) {
        if byte.is_ascii_digit() {
            if fast_ok {
                if let Some(next) = mant
                    .checked_mul(10)
                    .and_then(|v| v.checked_add(u32::from(byte - b'0')))
                    && next <= 999_999_999
                {
                    mant = next;
                } else {
                    fast_ok = false;
                }
                if seen_dot {
                    frac_digits += 1;
                    if frac_digits > 9 {
                        fast_ok = false;
                    }
                }
            }
            end += 1;
        } else if byte == b'_' && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
            has_under = true;
            fast_ok = false;
            end += 1;
        } else if byte == b'.' && !seen_dot && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
            seen_dot = true;
            end += 1;
        } else {
            break;
        }
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut pos = end + 1;
        if matches!(bytes.get(pos), Some(b'+' | b'-')) {
            pos += 1;
        }
        let digits_start = pos;
        while let Some(&b) = bytes.get(pos) {
            if b.is_ascii_digit() {
                pos += 1;
            } else if b == b'_' && bytes.get(pos + 1).is_some_and(u8::is_ascii_digit) {
                has_under = true;
                pos += 1;
            } else {
                break;
            }
        }
        let after_alnum = match bytes.get(pos) {
            None => false,
            Some(&b) if b < 0x80 => b.is_ascii_alphanumeric(),
            Some(_) => cursor
                .text
                .get(pos..)
                .and_then(|tail| tail.chars().next())
                .is_some_and(char::is_alphanumeric),
        };
        if pos > digits_start && !after_alnum {
            end = pos;
            fast_ok = false;
        }
    }
    cursor.at = end;
    if fast_ok {
        if !seen_dot {
            return Some(f64::from(mant));
        }
        if let Some(&scale) = POW10_U32.get(frac_digits) {
            return Some(f64::from(mant) / f64::from(scale));
        }
    }
    let digits = cursor.text.get(start..end)?;
    if has_under {
        parse_grouped_number(digits)
    } else {
        digits.parse().ok()
    }
}

fn dms_part(cursor: &mut Cursor<'_>, marks: &[char]) -> Option<f64> {
    let saved = cursor.at;
    if !cursor.byte(cursor.at).is_some_and(|b| b.is_ascii_digit()) {
        return None;
    }
    let value = number(cursor)?;
    let ch = cursor.rest().chars().next()?;
    if marks.contains(&ch) {
        cursor.at += ch.len_utf8();
        Some(value)
    } else {
        cursor.at = saved;
        None
    }
}

fn dms_angle(
    cursor: &mut Cursor<'_>,
    deg: f64,
    start: usize,
    reporter: &mut Reporter<'_>,
    reports: &mut Vec<Report>,
) -> Option<(f64, Unit)> {
    let saved = cursor.at;
    let mut gap = cursor.at;
    while cursor.bytes.get(gap) == Some(&b' ') {
        gap += 1;
    }
    if cursor.bytes.get(gap) != Some(&0xc2) || cursor.bytes.get(gap + 1) != Some(&0xb0) {
        return None;
    }
    cursor.at = gap + 2;
    let mut total = deg;
    if let Some(mins) = dms_part(cursor, &['\'', '\u{2032}']) {
        if !(0.0..60.0).contains(&mins) {
            let span = Span {
                start,
                end: cursor.at,
            };
            reports.push(reporter.report(
                span,
                format!("DMS minutes `{mins}` must be in 0..60"),
                "use minutes less than 60",
            ));
        } else {
            total += mins / 60.0;
        }
        if let Some(secs) = dms_part(cursor, &['"', '\u{2033}']) {
            if !(0.0..60.0).contains(&secs) {
                let span = Span {
                    start,
                    end: cursor.at,
                };
                reports.push(reporter.report(
                    span,
                    format!("DMS seconds `{secs}` must be in 0..60"),
                    "use seconds less than 60",
                ));
            } else {
                total += secs / 3600.0;
            }
        }
    }
    let u = unit("deg").or_else(|| {
        cursor.at = saved;
        None
    })?;
    Some((total, u))
}

fn fit(cursor: &mut Cursor<'_>) -> Option<String> {
    let bytes = cursor.bytes;
    let mut gap = cursor.at;
    while bytes.get(gap) == Some(&b' ') {
        gap += 1;
    }
    let mut end = gap;
    while bytes.get(end).is_some_and(u8::is_ascii_alphanumeric) {
        end += 1;
    }
    let mut split = gap;
    while split < end && bytes.get(split).is_some_and(u8::is_ascii_alphabetic) {
        split += 1;
    }
    let letters = split - gap;
    if !(1..=2).contains(&letters) || split == end || end - split > 3 {
        return None;
    }
    let mut grade = 0_u16;
    for pos in split..end {
        let &byte = bytes.get(pos)?;
        if !byte.is_ascii_digit() {
            return None;
        }
        grade = grade * 10 + u16::from(byte - b'0');
    }
    if grade > 18 {
        return None;
    }
    cursor.at = end;
    cursor.text.get(gap..end).map(str::to_owned)
}

fn fits(cursor: &mut Cursor<'_>) -> Option<String> {
    let first = fit(cursor)?;
    let start = cursor.at;
    if cursor.bytes.get(start) == Some(&b'/') {
        cursor.at = start + 1;
        if let Some(second) = fit(cursor) {
            return Some(format!("{first}/{second}"));
        }
        cursor.at = start;
    }
    Some(first)
}

fn report_unknown_ascii(
    cursor: &mut Cursor<'_>,
    byte: u8,
    start: usize,
    reporter: &mut Reporter<'_>,
    reports: &mut Vec<Report>,
) {
    let c = char::from(byte);
    cursor.at += 1;
    let span = Span {
        start,
        end: cursor.at,
    };
    reports.push(reporter.report(
        span,
        format!("`{c}` means nothing here"),
        "remove it; names use letters, digits and _",
    ));
}

fn scan_non_ascii(
    cursor: &mut Cursor<'_>,
    start: usize,
    reporter: &mut Reporter<'_>,
    reports: &mut Vec<Report>,
) -> Option<&'static str> {
    let c = cursor.rest().chars().next()?;
    cursor.at += c.len_utf8();
    if c.is_whitespace() {
        return None;
    }
    let mapped = match c {
        '\u{00b1}' => Some("+-"),
        '\u{00d7}' => Some("*"),
        '\u{00f7}' => Some("/"),
        '\u{2264}' => Some("<="),
        '\u{2265}' => Some(">="),
        '\u{2260}' => Some("!="),
        '\u{00d8}' | '\u{2205}' => Some("\u{00d8}"),
        _ => None,
    };
    if mapped.is_none() {
        let span = Span {
            start,
            end: cursor.at,
        };
        reports.push(reporter.report(
            span,
            format!("`{c}` means nothing here"),
            "remove it; names use letters, digits and _",
        ));
    }
    mapped
}

#[inline]
fn mark_multi(cursor: &mut Cursor<'_>, byte: u8) -> Option<&'static str> {
    let found = match_multi_mark(byte, cursor.byte(cursor.at + 1), cursor.byte(cursor.at + 2))?;
    cursor.at += found.len();
    Some(found)
}

#[must_use]
pub fn lex(source: &Source) -> (Vec<Token>, Vec<Report>) {
    scan::<true>(&mut Reporter::new(source))
}

pub(crate) fn scan<const COMMENTS: bool>(reporter: &mut Reporter<'_>) -> (Vec<Token>, Vec<Report>) {
    let source = reporter.source;
    let mut cursor = Cursor::new(&source.text);
    let mut tokens = Vec::with_capacity(source.text.len() / 4 + 1);
    let mut reports = Vec::new();
    let mut prev_sig = SIG_OTHER;
    let mut last_sig = SIG_OTHER;
    while let Some(byte) = cursor.byte(cursor.at) {
        let start = cursor.at;
        let cls = byte_class(byte);
        let (kind, sig) = match cls {
            CLS_WS => {
                cursor.at += 1;
                cursor.skip_ws();
                continue;
            }
            CLS_WORD => {
                let word = cursor.take_word();
                if let Some(pair) = scan::scan_fit_pair(&mut cursor, prev_sig, last_sig, word) {
                    (pair, SIG_OTHER)
                } else {
                    (TokenKind::Word(word.to_owned()), SIG_VAL)
                }
            }
            CLS_MARK1 => {
                cursor.at += 1;
                let s = single_mark(byte);
                let next_sig = if byte == b'@' {
                    SIG_AT
                } else if matches!(byte, b')' | b']' | b'}') {
                    SIG_VAL
                } else {
                    SIG_OTHER
                };
                (TokenKind::Mark(s), next_sig)
            }
            CLS_DIGIT => {
                let Some(value) = number(&mut cursor) else {
                    continue;
                };
                let num_span = Span {
                    start,
                    end: cursor.at,
                };
                if let Some((deg, deg_unit)) =
                    dms_angle(&mut cursor, value, start, reporter, &mut reports)
                {
                    (
                        TokenKind::Number {
                            value: deg,
                            unit: Some(deg_unit),
                            fit: None,
                        },
                        SIG_VAL,
                    )
                } else if cursor.bytes.get(cursor.at) == Some(&b'%') {
                    cursor.at += 1;
                    (TokenKind::Percent(value), SIG_VAL)
                } else if let Some(scale) = scan::scan_scale(&mut cursor, value, num_span) {
                    (scale, SIG_OTHER)
                } else {
                    let unit = scan::number_unit(&mut cursor);
                    let fit = unit.as_ref().and_then(|_| fits(&mut cursor));
                    (TokenKind::Number { value, unit, fit }, SIG_VAL)
                }
            }
            CLS_NL => {
                cursor.at += 1;
                tokens.push(Token {
                    kind: TokenKind::Newline,
                    span: Span {
                        start,
                        end: cursor.at,
                    },
                });
                continue;
            }
            CLS_QUOTE => {
                let text_tok = if cursor.bytes.get(start + 1) == Some(&b'"')
                    && cursor.bytes.get(start + 2) == Some(&b'"')
                {
                    scan::scan_raw_text(&mut cursor, start, reporter, &mut reports)
                } else {
                    cursor.at += 1;
                    let text_start = cursor.at;
                    let tail = cursor.bytes.get(text_start..).unwrap_or(&[]);
                    let len = tail
                        .iter()
                        .position(|b| *b == b'"' || *b == b'\n')
                        .unwrap_or(tail.len());
                    cursor.at = text_start + len;
                    let text = cursor
                        .text
                        .get(text_start..cursor.at)
                        .unwrap_or("")
                        .to_owned();
                    if cursor.bytes.get(cursor.at) == Some(&b'"') {
                        cursor.at += 1;
                    } else {
                        let span = Span {
                            start,
                            end: cursor.at,
                        };
                        reports.push(reporter.report(
                            span,
                            "this text never ends",
                            "close it with \" on the same line",
                        ));
                    }
                    text
                };
                (TokenKind::Text(text_tok), SIG_VAL)
            }
            CLS_SLASH => {
                if cursor.bytes.get(start + 1) == Some(&b'/') {
                    cursor.at += 2;
                    cursor.skip_to_newline();
                    if !COMMENTS {
                        continue;
                    }
                    tokens.push(Token {
                        kind: TokenKind::Comment,
                        span: Span {
                            start,
                            end: cursor.at,
                        },
                    });
                    continue;
                }
                cursor.at += 1;
                (TokenKind::Mark("/"), SIG_OTHER)
            }
            CLS_DOT | CLS_MARK2 => {
                let Some(found) = mark_multi(&mut cursor, byte) else {
                    report_unknown_ascii(&mut cursor, byte, start, reporter, &mut reports);
                    continue;
                };
                (TokenKind::Mark(found), SIG_OTHER)
            }
            CLS_PLUS => {
                if cursor.bytes.get(start + 1).is_some_and(u8::is_ascii_digit)
                    && let Some(asym) = scan::scan_asym_tol(&mut cursor)
                {
                    (asym, SIG_OTHER)
                } else if let Some(found) = mark_multi(&mut cursor, byte) {
                    (TokenKind::Mark(found), SIG_OTHER)
                } else {
                    report_unknown_ascii(&mut cursor, byte, start, reporter, &mut reports);
                    continue;
                }
            }
            CLS_HASH => {
                cursor.at += 1;
                cursor.skip_to_newline();
                let span = Span {
                    start,
                    end: start + 1,
                };
                reports.push(reporter.report(
                    span,
                    "`#` does not start a comment",
                    "comments start with `//`",
                ));
                continue;
            }
            CLS_NON_ASCII => {
                let Some(mark_text) = scan_non_ascii(&mut cursor, start, reporter, &mut reports)
                else {
                    continue;
                };
                (TokenKind::Mark(mark_text), SIG_OTHER)
            }
            _ => {
                report_unknown_ascii(&mut cursor, byte, start, reporter, &mut reports);
                continue;
            }
        };
        tokens.push(Token {
            kind,
            span: Span {
                start,
                end: cursor.at,
            },
        });
        prev_sig = last_sig;
        last_sig = sig;
    }
    tokens.push(Token {
        kind: TokenKind::End,
        span: Span {
            start: cursor.at,
            end: cursor.at,
        },
    });
    (tokens, reports)
}

#[cfg(test)]
#[path = "lexer.test.rs"]
mod tests;

#[cfg(test)]
#[path = "lexer/equivalence.test.rs"]
mod equivalence;
