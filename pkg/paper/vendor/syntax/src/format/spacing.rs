use crate::lexer::{Token, TokenKind};
use crate::report::Source;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LineMode {
    Plain,
    Header,
    Slash,
}

#[must_use]
pub(super) fn is_iso_fit_class(word: &str) -> bool {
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

#[must_use]
pub(super) fn is_value_token(token: &Token) -> bool {
    use TokenKind::{Mark, Number, Text, Word};
    matches!(
        token.kind,
        Word(_) | Number { .. } | Text(_) | Mark(")" | "]" | "}")
    )
}

pub(super) fn is_fit_pair_at_slash(tokens: &[Token], slash_idx: usize) -> bool {
    if slash_idx < 3 {
        return false;
    }
    let (Some(before_at), Some(at_tok), Some(first_tok), Some(slash_tok), Some(second_tok)) = (
        tokens.get(slash_idx - 3),
        tokens.get(slash_idx - 2),
        tokens.get(slash_idx - 1),
        tokens.get(slash_idx),
        tokens.get(slash_idx + 1),
    ) else {
        return false;
    };
    if !matches!(slash_tok.kind, TokenKind::Mark("/"))
        || !matches!(at_tok.kind, TokenKind::Mark("@"))
        || !is_value_token(before_at)
    {
        return false;
    }
    let (TokenKind::Word(first), TokenKind::Word(second)) = (&first_tok.kind, &second_tok.kind)
    else {
        return false;
    };
    first_tok.span.end == slash_tok.span.start
        && slash_tok.span.end == second_tok.span.start
        && is_iso_fit_class(first)
        && is_iso_fit_class(second)
}

pub(super) fn tight_pair(
    before: Option<&Token>,
    previous: &Token,
    next: &Token,
    after: Option<&Token>,
) -> bool {
    use TokenKind::{Mark, Number, Word};
    match (&previous.kind, &next.kind) {
        (_, Mark("," | ";" | ")" | "]" | "." | ":" | "^"))
        | (Mark("(" | "[" | "." | "^" | "\u{00d8}"), _)
        | (Mark("{"), Mark("}")) => true,
        (Mark("@"), _) => !before.is_some_and(is_value_token),
        (Number { .. }, Mark("%")) | (Mark(".."), _) | (Mark(":"), Number { .. }) => {
            previous.span.end == next.span.start
        }
        (Mark("+"), Number { .. }) => {
            previous.span.end == next.span.start
                && matches!(after.map(|t| &t.kind), Some(Mark("/")))
        }
        (Number { .. }, Mark("/")) => {
            previous.span.end == next.span.start
                && matches!(after.map(|t| &t.kind), Some(Mark("-")))
        }
        (Mark("/"), Mark("-")) => previous.span.end == next.span.start,
        (_, Mark(".." | "..=")) | (Mark("..="), _) => previous.span.end == next.span.start,
        (Word(_), Mark("(")) => previous.span.end == next.span.start,
        (Mark("-"), _) => !before.is_some_and(is_value_token),
        _ => false,
    }
}

pub(super) fn tight_at(line: &[Token], idx: usize) -> bool {
    let (Some(previous), Some(next)) = (line.get(idx.wrapping_sub(1)), line.get(idx)) else {
        return true;
    };
    if idx == 0 {
        return true;
    }
    if matches!(previous.kind, TokenKind::Word(_)) && matches!(next.kind, TokenKind::Mark("/")) {
        return is_fit_pair_at_slash(line, idx);
    }
    if matches!(previous.kind, TokenKind::Mark("/")) && matches!(next.kind, TokenKind::Word(_)) {
        return idx > 0 && is_fit_pair_at_slash(line, idx - 1);
    }
    let before = if idx >= 2 { line.get(idx - 2) } else { None };
    let after = line.get(idx + 1);
    tight_pair(before, previous, next, after)
}

pub(super) fn token_text<'a>(source: &'a Source, token: &Token) -> &'a str {
    source
        .text
        .get(token.span.start..token.span.end)
        .unwrap_or("")
        .trim_end()
}

pub(super) fn render_slice(source: &Source, line: &[Token], mode: LineMode) -> String {
    let mut out = String::new();
    let mut previous: Option<&Token> = None;
    for (idx, token) in line.iter().enumerate() {
        let joined = match previous {
            None => true,
            Some(_) if token.kind == TokenKind::Comment => false,
            Some(prev) if matches!(mode, LineMode::Header) => prev.span.end == token.span.start,
            Some(_) if matches!(mode, LineMode::Slash) && token.kind == TokenKind::Mark("/") => {
                true
            }
            Some(prev) if matches!(mode, LineMode::Slash) && prev.kind == TokenKind::Mark("/") => {
                true
            }
            Some(_) if matches!(mode, LineMode::Slash) && idx == 1 => false,
            Some(_) => tight_at(line, idx),
        };
        if !joined {
            out.push(' ');
        }
        out.push_str(token_text(source, token));
        previous = Some(token);
    }
    out
}

pub(super) fn split_trailing_comment(line: &[Token]) -> (&[Token], Option<&Token>) {
    if line.len() >= 2
        && let Some(last) = line.last()
        && last.kind == TokenKind::Comment
        && let Some(code) = line.get(..line.len() - 1)
    {
        return (code, Some(last));
    }
    (line, None)
}

pub(super) fn is_continuation_op(token: &Token) -> bool {
    match &token.kind {
        TokenKind::Mark(
            "+" | "-" | "*" | "/" | "^" | "|>" | "??" | "==" | "!=" | "<" | "<=" | ">" | ">=",
        ) => true,
        TokenKind::Word(word) => matches!(word.as_str(), "and" | "or"),
        _ => false,
    }
}

pub(super) fn is_no_comma_end(token: &Token) -> bool {
    match &token.kind {
        TokenKind::Mark(
            "{" | "[" | "(" | "," | ";" | "=" | "->" | "=>" | "+" | "-" | "*" | "/" | "^" | "|"
            | "|>" | "??" | ".." | "..=" | "==" | "!=" | "<" | "<=" | ">" | ">=",
        ) => true,
        TokenKind::Word(word) => matches!(
            word.as_str(),
            "and" | "or" | "in" | "not" | "where" | "with" | "if" | "for" | "match" | "let"
        ),
        TokenKind::Comment => true,
        _ => false,
    }
}

pub(super) fn is_continuation_start(token: &Token) -> bool {
    match &token.kind {
        TokenKind::Mark(
            "+" | "*" | "/" | "^" | "|>" | "??" | "==" | "!=" | "<" | "<=" | ">" | ">=" | "."
            | ".." | "..=" | "=>" | "|",
        ) => true,
        TokenKind::Word(word) => matches!(word.as_str(), "and" | "or" | "as" | "in"),
        _ => false,
    }
}
