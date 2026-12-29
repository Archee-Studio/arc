use super::{Cursor, Span, Token, TokenKind, number};
use crate::unit::{Unit, unit};

fn is_iso_fit_class(word: &str) -> bool {
    let bytes = word.as_bytes();
    let split = bytes
        .iter()
        .position(|b| !b.is_ascii_alphabetic())
        .unwrap_or(bytes.len());
    if !(1..=2).contains(&split) || split == bytes.len() || bytes.len() - split > 2 {
        return false;
    }
    let Some(letters) = word.get(..split) else {
        return false;
    };
    let Some(digits) = bytes.get(split..) else {
        return false;
    };
    let all_upper = letters.bytes().all(|b| b.is_ascii_uppercase());
    let all_lower = letters.bytes().all(|b| b.is_ascii_lowercase());
    if !(all_upper || all_lower) {
        return false;
    }
    let known = matches!(
        letters.to_ascii_lowercase().as_str(),
        "a" | "b"
            | "c"
            | "cd"
            | "d"
            | "e"
            | "ef"
            | "f"
            | "fg"
            | "g"
            | "h"
            | "j"
            | "js"
            | "k"
            | "m"
            | "n"
            | "p"
            | "r"
            | "s"
            | "t"
            | "u"
            | "v"
            | "x"
            | "y"
            | "z"
            | "za"
            | "zb"
            | "zc"
    );
    if !known {
        return false;
    }
    let mut grade = 0_u16;
    for &byte in digits {
        if !byte.is_ascii_digit() {
            return false;
        }
        grade = grade * 10 + u16::from(byte - b'0');
    }
    grade <= 18
}

pub(super) fn unit_char_ok(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
        || matches!(
            ch,
            '/' | '*' | '^' | '-' | '(' | ')' | '\u{00b5}' | '\u{03bc}' | '\u{00b0}'
        )
}

fn scan_unit_from(cursor: &mut Cursor<'_>, gap: usize) -> Option<Unit> {
    let first = cursor.text.get(gap..)?.chars().next()?;
    if !first.is_ascii_alphabetic() && !matches!(first, '\u{00b5}' | '\u{03bc}' | '\u{00b0}') {
        return None;
    }
    let mut end = gap;
    let mut depth = 0_usize;
    let mut prev: Option<char> = None;
    for ch in cursor.text.get(gap..).unwrap_or("").chars() {
        if !unit_char_ok(ch) {
            break;
        }
        if ch == '-' && prev != Some('^') {
            break;
        }
        if ch == '/' && cursor.byte(end + 1) == Some(b'/') {
            break;
        }
        if ch == '(' {
            if depth == 0 && !matches!(prev, Some('/' | '*')) {
                break;
            }
            depth += 1;
        } else if ch == ')' {
            if depth == 0 {
                break;
            }
            depth -= 1;
        }
        end += ch.len_utf8();
        prev = Some(ch);
    }
    loop {
        if let Some(found) = cursor.text.get(gap..end).and_then(unit) {
            let after = cursor.text.get(end..).and_then(|s| s.chars().next());
            if matches!(after, Some('(' | '_')) || after.is_some_and(char::is_alphanumeric) {
                return None;
            }
            cursor.at = end;
            return Some(found);
        }
        let mut cut = end;
        let mut found = None;
        while cut > gap {
            cut -= 1;
            if matches!(
                cursor.byte(cut),
                Some(b'/' | b'*' | b'-' | b'^' | b'(' | b')')
            ) {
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

pub(super) fn number_unit(cursor: &mut Cursor<'_>) -> Option<Unit> {
    let mut gap = cursor.at;
    while cursor.byte(gap) == Some(b' ') {
        gap += 1;
    }
    scan_unit_from(cursor, gap)
}

fn number_unit_tight(cursor: &mut Cursor<'_>) -> Option<Unit> {
    scan_unit_from(cursor, cursor.at)
}

pub(super) fn scan_scale(cursor: &mut Cursor<'_>, num: f64, num_span: Span) -> Option<TokenKind> {
    if cursor.byte(cursor.at) != Some(b':')
        || !cursor
            .byte(cursor.at + 1)
            .is_some_and(|b| b.is_ascii_digit())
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
    let next = cursor.rest().chars().next();
    if next.is_some_and(|c| {
        c.is_alphanumeric() || matches!(c, '_' | '%' | ':' | '\u{00b5}' | '\u{03bc}' | '\u{00b0}')
    }) {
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
    if cursor.byte(cursor.at) != Some(b'+')
        || !cursor
            .byte(cursor.at + 1)
            .is_some_and(|b| b.is_ascii_digit())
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
    let up_unit = if cursor.byte(cursor.at) == Some(b'/') {
        None
    } else {
        number_unit_tight(cursor)
    };
    let up_span = Span {
        start: up_start,
        end: cursor.at,
    };
    if cursor.byte(cursor.at) != Some(b'/')
        || cursor.byte(cursor.at + 1) != Some(b'-')
        || !cursor
            .byte(cursor.at + 2)
            .is_some_and(|b| b.is_ascii_digit())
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

pub(super) fn scan_fit_pair(
    cursor: &mut Cursor<'_>,
    tokens: &[Token],
    first: &str,
) -> Option<TokenKind> {
    let mut back = tokens
        .iter()
        .rev()
        .filter(|t| !matches!(t.kind, TokenKind::Newline | TokenKind::Comment));
    let prev_sig = back.next()?;
    if !matches!(prev_sig.kind, TokenKind::Mark("@")) {
        return None;
    }
    let before_at = back.next()?;
    let is_value = matches!(
        before_at.kind,
        TokenKind::Word(_)
            | TokenKind::Number { .. }
            | TokenKind::Percent(_)
            | TokenKind::Text(_)
            | TokenKind::Mark(")" | "]" | "}")
    );
    if !is_value {
        return None;
    }
    if !is_iso_fit_class(first) {
        return None;
    }
    if cursor.byte(cursor.at) != Some(b'/')
        || !cursor
            .byte(cursor.at + 1)
            .is_some_and(|b| b.is_ascii_alphabetic())
    {
        return None;
    }
    let saved = cursor.at;
    cursor.at += 1;
    let second = cursor.take_bytes(|b| b.is_ascii_alphanumeric() || b == b'_');
    if !is_iso_fit_class(second) {
        cursor.at = saved;
        return None;
    }
    Some(TokenKind::FitPair(format!("{first}/{second}")))
}
