use serde::{Deserialize, Serialize};

use crate::report::{Report, Reporter, Source};
use crate::unit::{Unit, unit};

mod scan;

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
    fn new(text: &'a str) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            at: 0,
        }
    }

    fn rest(&self) -> &'a str {
        self.text.get(self.at..).unwrap_or("")
    }

    fn byte(&self, offset: usize) -> Option<u8> {
        self.bytes.get(offset).copied()
    }

    fn take_bytes(&mut self, keep: impl Fn(u8) -> bool) -> &'a str {
        let start = self.at;
        while self.byte(self.at).is_some_and(&keep) {
            self.at += 1;
        }
        self.text.get(start..self.at).unwrap_or("")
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
    let start = cursor.at;
    let mut end = start;
    let mut seen_dot = false;
    let mut has_under = false;
    while let Some(byte) = cursor.byte(end) {
        if byte.is_ascii_digit() {
            end += 1;
        } else if byte == b'_' && cursor.byte(end + 1).is_some_and(|n| n.is_ascii_digit()) {
            has_under = true;
            end += 1;
        } else if byte == b'.'
            && !seen_dot
            && cursor.byte(end + 1).is_some_and(|n| n.is_ascii_digit())
        {
            seen_dot = true;
            end += 1;
        } else {
            break;
        }
    }
    if matches!(cursor.byte(end), Some(b'e' | b'E')) {
        let mut pos = end + 1;
        if matches!(cursor.byte(pos), Some(b'+' | b'-')) {
            pos += 1;
        }
        let digits_start = pos;
        while cursor.byte(pos).is_some_and(|b| {
            b.is_ascii_digit()
                || (b == b'_' && cursor.byte(pos + 1).is_some_and(|n| n.is_ascii_digit()))
        }) {
            if cursor.byte(pos) == Some(b'_') {
                has_under = true;
            }
            pos += 1;
        }
        let after = cursor.text.get(pos..).and_then(|tail| tail.chars().next());
        if pos > digits_start && !after.is_some_and(char::is_alphanumeric) {
            end = pos;
        }
    }
    cursor.at = end;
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
    while cursor.byte(gap) == Some(b' ') {
        gap += 1;
    }
    let ch = cursor.text.get(gap..).and_then(|s| s.chars().next())?;
    if ch != '\u{00b0}' {
        return None;
    }
    cursor.at = gap + ch.len_utf8();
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

fn strip_common_indent(raw: &str) -> String {
    let trimmed = raw
        .strip_prefix("\r\n")
        .or_else(|| raw.strip_prefix('\n'))
        .unwrap_or(raw);
    let mut lines: Vec<&str> = trimmed.split('\n').collect();
    if let Some(last) = lines.last()
        && last.chars().all(|c| c == ' ' || c == '\t' || c == '\r')
    {
        lines.pop();
    }
    let min_indent = lines
        .iter()
        .filter(|line| !line.trim_end_matches('\r').is_empty())
        .map(|line| {
            line.bytes()
                .take_while(|b| *b == b' ' || *b == b'\t')
                .count()
        })
        .min()
        .unwrap_or(0);
    lines
        .into_iter()
        .map(|line| {
            let clean = line.trim_end_matches('\r');
            if clean.is_empty() {
                ""
            } else {
                clean.get(min_indent..).unwrap_or(clean)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn scan_raw_text(
    cursor: &mut Cursor<'_>,
    start: usize,
    reporter: &mut Reporter<'_>,
    reports: &mut Vec<Report>,
) -> String {
    cursor.at += 3;
    let body_start = cursor.at;
    let mut body_end = None;
    while let Some(byte) = cursor.byte(cursor.at) {
        if byte == b'"'
            && cursor.byte(cursor.at + 1) == Some(b'"')
            && cursor.byte(cursor.at + 2) == Some(b'"')
        {
            body_end = Some(cursor.at);
            cursor.at += 3;
            break;
        }
        cursor.at += 1;
    }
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

fn fit(cursor: &mut Cursor<'_>) -> Option<String> {
    let mut gap = cursor.at;
    while cursor.byte(gap) == Some(b' ') {
        gap += 1;
    }
    let mut end = gap;
    while cursor.byte(end).is_some_and(|b| b.is_ascii_alphanumeric()) {
        end += 1;
    }
    let mut split = gap;
    while split < end && cursor.byte(split).is_some_and(|b| b.is_ascii_alphabetic()) {
        split += 1;
    }
    let letters = split - gap;
    if !(1..=2).contains(&letters) || split == end || end - split > 3 {
        return None;
    }
    let mut grade = 0_u16;
    for pos in split..end {
        let byte = cursor.byte(pos)?;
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
    if cursor.byte(start) == Some(b'/') {
        cursor.at = start + 1;
        if let Some(second) = fit(cursor) {
            return Some(format!("{first}/{second}"));
        }
        cursor.at = start;
    }
    Some(first)
}

fn mark(cursor: &mut Cursor<'_>, byte: u8) -> Option<&'static str> {
    let next = cursor.byte(cursor.at + 1);
    let third = cursor.byte(cursor.at + 2);
    let found = match (byte, next, third) {
        (b'.', Some(b'.'), Some(b'=')) => "..=",
        (b'.', Some(b'.'), _) => "..",
        (b'+', Some(b'-'), _) => "+-",
        (b'+', Some(b'='), _) => "+=",
        (b'-', Some(b'>'), _) => "->",
        (b'|', Some(b'>'), _) => "|>",
        (b'=', Some(b'>'), _) => "=>",
        (b'?', Some(b'?'), _) => "??",
        (b'~', Some(b'='), _) => "~=",
        (b'<', Some(b'='), _) => "<=",
        (b'>', Some(b'='), _) => ">=",
        (b'=', Some(b'='), _) => "==",
        (b'!', Some(b'='), _) => "!=",
        (b'{', _, _) => "{",
        (b'}', _, _) => "}",
        (b'(', _, _) => "(",
        (b')', _, _) => ")",
        (b'[', _, _) => "[",
        (b']', _, _) => "]",
        (b',', _, _) => ",",
        (b':', _, _) => ":",
        (b'.', _, _) => ".",
        (b'=', _, _) => "=",
        (b'<', _, _) => "<",
        (b'>', _, _) => ">",
        (b'+', _, _) => "+",
        (b'-', _, _) => "-",
        (b'*', _, _) => "*",
        (b'/', _, _) => "/",
        (b'^', _, _) => "^",
        (b'%', _, _) => "%",
        (b'|', _, _) => "|",
        (b'?', _, _) => "?",
        (b'@', _, _) => "@",
        (b';', _, _) => ";",
        _ => return None,
    };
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
    let mut tokens = Vec::with_capacity(source.text.len() / 6 + 1);
    let mut reports = Vec::new();
    while let Some(byte) = cursor.byte(cursor.at) {
        let start = cursor.at;
        let kind = match byte {
            b'\n' => {
                cursor.at += 1;
                TokenKind::Newline
            }
            b' ' | b'\t' | b'\r' | 0x0b | 0x0c => {
                cursor.at += 1;
                continue;
            }
            b'/' if cursor.byte(start + 1) == Some(b'/') => {
                cursor.at += 2;
                cursor.take_bytes(|b| b != b'\n');
                if !COMMENTS {
                    continue;
                }
                TokenKind::Comment
            }
            b'#' => {
                cursor.at += 1;
                cursor.take_bytes(|b| b != b'\n');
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
            b'"' if cursor.byte(start + 1) == Some(b'"')
                && cursor.byte(start + 2) == Some(b'"') =>
            {
                TokenKind::Text(scan_raw_text(&mut cursor, start, reporter, &mut reports))
            }
            b'"' => {
                cursor.at += 1;
                let text = cursor.take_bytes(|b| b != b'"' && b != b'\n').to_owned();
                if cursor.byte(cursor.at) == Some(b'"') {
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
                TokenKind::Text(text)
            }
            b'0'..=b'9' => match number(&mut cursor) {
                Some(value) => {
                    let num_span = Span {
                        start,
                        end: cursor.at,
                    };
                    if let Some((deg, deg_unit)) =
                        dms_angle(&mut cursor, value, start, reporter, &mut reports)
                    {
                        TokenKind::Number {
                            value: deg,
                            unit: Some(deg_unit),
                            fit: None,
                        }
                    } else if cursor.byte(cursor.at) == Some(b'%') {
                        cursor.at += 1;
                        TokenKind::Percent(value)
                    } else if let Some(scale) = scan::scan_scale(&mut cursor, value, num_span) {
                        scale
                    } else {
                        let unit = scan::number_unit(&mut cursor);
                        let fit = unit.as_ref().and_then(|_| fits(&mut cursor));
                        TokenKind::Number { value, unit, fit }
                    }
                }
                None => continue,
            },
            b'+' if cursor.byte(start + 1).is_some_and(|b| b.is_ascii_digit()) => {
                if let Some(asym) = scan::scan_asym_tol(&mut cursor) {
                    asym
                } else if let Some(found) = mark(&mut cursor, byte) {
                    TokenKind::Mark(found)
                } else {
                    continue;
                }
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let word = cursor
                    .take_bytes(|b| b.is_ascii_alphanumeric() || b == b'_')
                    .to_owned();
                if let Some(pair) = scan::scan_fit_pair(&mut cursor, &tokens, &word) {
                    pair
                } else {
                    TokenKind::Word(word)
                }
            }
            _ if byte.is_ascii() => {
                if let Some(found) = mark(&mut cursor, byte) {
                    TokenKind::Mark(found)
                } else {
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
                    continue;
                }
            }
            _ => {
                let Some(c) = cursor.rest().chars().next() else {
                    break;
                };
                cursor.at += c.len_utf8();
                if c.is_whitespace() {
                    continue;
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
                if let Some(mark_text) = mapped {
                    TokenKind::Mark(mark_text)
                } else {
                    let span = Span {
                        start,
                        end: cursor.at,
                    };
                    reports.push(reporter.report(
                        span,
                        format!("`{c}` means nothing here"),
                        "remove it; names use letters, digits and _",
                    ));
                    continue;
                }
            }
        };
        tokens.push(Token {
            kind,
            span: Span {
                start,
                end: cursor.at,
            },
        });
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
