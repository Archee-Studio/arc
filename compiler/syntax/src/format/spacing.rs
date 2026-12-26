use crate::lexer::{Token, TokenKind};
use crate::report::Source;

const SPACES: &str = "                                                                ";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LineMode {
    Plain,
    Header,
    Slash,
}

pub(super) fn push_spaces(out: &mut String, indent: usize) {
    let mut rem = indent.saturating_mul(2);
    while rem > 0 {
        let take = rem.min(SPACES.len());
        if let Some(chunk) = SPACES.get(..take) {
            out.push_str(chunk);
        }
        rem -= take;
    }
}

pub(super) fn is_iso_fit_class(word: &str) -> bool {
    crate::lexer::is_iso_fit_class(word)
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
    if idx == 0 {
        return true;
    }
    let (Some(previous), Some(next)) = (line.get(idx - 1), line.get(idx)) else {
        return true;
    };
    if matches!(previous.kind, TokenKind::Word(_)) && matches!(next.kind, TokenKind::Mark("/")) {
        return is_fit_pair_at_slash(line, idx);
    }
    if matches!(previous.kind, TokenKind::Mark("/")) && matches!(next.kind, TokenKind::Word(_)) {
        return is_fit_pair_at_slash(line, idx - 1);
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

fn is_joined(line: &[Token], idx: usize, previous: &Token, token: &Token, mode: LineMode) -> bool {
    if token.kind == TokenKind::Comment {
        return false;
    }
    match mode {
        LineMode::Header => previous.span.end == token.span.start,
        LineMode::Slash => {
            if token.kind == TokenKind::Mark("/") || previous.kind == TokenKind::Mark("/") {
                true
            } else if idx == 1 {
                false
            } else {
                tight_at(line, idx)
            }
        }
        LineMode::Plain => tight_at(line, idx),
    }
}

pub(super) fn render_slice_into(source: &Source, line: &[Token], mode: LineMode, out: &mut String) {
    let mut previous: Option<&Token> = None;
    for (idx, token) in line.iter().enumerate() {
        if let Some(prev) = previous
            && !is_joined(line, idx, prev, token, mode)
        {
            out.push(' ');
        }
        out.push_str(token_text(source, token));
        previous = Some(token);
    }
}

pub(super) fn render_slice_if_fits(
    source: &Source,
    line: &[Token],
    mode: LineMode,
    limit: usize,
    out: &mut String,
) -> bool {
    let mut width = 0_usize;
    let mut previous: Option<&Token> = None;
    for (idx, token) in line.iter().enumerate() {
        if let Some(prev) = previous
            && !is_joined(line, idx, prev, token, mode)
        {
            width += 1;
            if width > limit {
                return false;
            }
            out.push(' ');
        }
        let text = token_text(source, token);
        width += if text.is_ascii() {
            text.len()
        } else {
            text.chars().count()
        };
        if width > limit {
            return false;
        }
        out.push_str(text);
        previous = Some(token);
    }
    true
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
