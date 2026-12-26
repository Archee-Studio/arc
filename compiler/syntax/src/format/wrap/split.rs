use super::{has_top_level_mark, split_top_level};
use crate::format::spacing::{is_fit_pair_at_slash, is_value_token, tight_pair};
use crate::lexer::{Token, TokenKind};

fn binary_prec(tokens: &[Token], idx: usize) -> Option<u8> {
    let tok = tokens.get(idx)?;
    if idx == 0 || !tokens.get(idx - 1).is_some_and(is_value_token) {
        return None;
    }
    match &tok.kind {
        TokenKind::Mark("|>" | "??") => Some(0),
        TokenKind::Word(word) if word == "or" => Some(1),
        TokenKind::Word(word) if word == "and" => Some(2),
        TokenKind::Mark("==" | "!=" | "<" | "<=" | ">" | ">=") => Some(3),
        TokenKind::Mark("+" | "-") => Some(4),
        TokenKind::Mark("*" | "/") => {
            if matches!(tok.kind, TokenKind::Mark("/")) && is_fit_pair_at_slash(tokens, idx) {
                return None;
            }
            Some(5)
        }
        _ => None,
    }
}

pub(super) fn split_check_message(tokens: &[Token]) -> (&[Token], Option<&[Token]>) {
    if !matches!(
        tokens.first().map(|t| &t.kind),
        Some(TokenKind::Word(word)) if word == "check"
    ) {
        return (tokens, None);
    }
    let mut depth = 0_usize;
    let mut last_comma = None;
    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            TokenKind::Mark("{" | "(" | "[") => depth += 1,
            TokenKind::Mark("}" | ")" | "]") => depth = depth.saturating_sub(1),
            TokenKind::Mark(",") if depth == 0 => last_comma = Some(idx),
            _ => {}
        }
    }
    if let Some(comma) = last_comma
        && tokens.get(comma + 1..).is_some_and(|rest| !rest.is_empty())
    {
        return (tokens.get(..comma).unwrap_or(tokens), tokens.get(comma..));
    }
    (tokens, None)
}

pub(super) fn find_binary_split(tokens: &[Token]) -> Option<Vec<&[Token]>> {
    let in_stmt_header = matches!(
        tokens.first().map(|t| &t.kind),
        Some(TokenKind::Word(word)) if matches!(word.as_str(), "use" | "arc" | "part" | "rule" | "change" | "need" | "test" | "export" | "default" | "type")
    );
    if in_stmt_header {
        return None;
    }
    let mut depth = 0_usize;
    let mut lowest_prec: Option<u8> = None;
    let mut split_count = 0_usize;
    let last_idx = tokens.len().saturating_sub(1);
    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            TokenKind::Mark("{" | "(" | "[") => depth += 1,
            TokenKind::Mark("}" | ")" | "]") => depth = depth.saturating_sub(1),
            TokenKind::Mark(",") if depth == 0 => return None,
            _ if depth == 0 && idx < last_idx => {
                if let Some(prec) = binary_prec(tokens, idx) {
                    match lowest_prec {
                        None => {
                            lowest_prec = Some(prec);
                            split_count = 1;
                        }
                        Some(cur) if prec < cur => {
                            lowest_prec = Some(prec);
                            split_count = 1;
                        }
                        Some(cur) if prec == cur => {
                            split_count += 1;
                        }
                        Some(_) => {}
                    }
                }
            }
            _ => {}
        }
    }
    let min_prec = lowest_prec?;
    let mut parts = Vec::with_capacity(split_count + 1);
    let mut start = 0_usize;
    depth = 0;
    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            TokenKind::Mark("{" | "(" | "[") => depth += 1,
            TokenKind::Mark("}" | ")" | "]") => depth = depth.saturating_sub(1),
            _ if depth == 0 && idx < last_idx && binary_prec(tokens, idx) == Some(min_prec) => {
                if let Some(slice) = tokens.get(start..=idx)
                    && !slice.is_empty()
                {
                    parts.push(slice);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    if let Some(tail) = tokens.get(start..)
        && !tail.is_empty()
    {
        parts.push(tail);
    }
    (parts.len() >= 2).then_some(parts)
}

pub(super) fn try_split_comma_list(tokens: &[Token]) -> Option<Vec<&[Token]>> {
    if !has_top_level_mark(tokens, ",") {
        return None;
    }
    let items = split_top_level(tokens, ",");
    (items.len() >= 2).then_some(items)
}

pub(super) fn join_prefix_open(prefix: &[Token], open: &Token) -> bool {
    let Some(last) = prefix.last() else {
        return true;
    };
    let before = if prefix.len() >= 2 {
        prefix.get(prefix.len() - 2)
    } else {
        None
    };
    tight_pair(before, last, open, None)
}

pub(super) fn join_close_suffix(close: &Token, suffix: &[Token]) -> bool {
    let Some(first) = suffix.first() else {
        return true;
    };
    tight_pair(None, close, first, suffix.get(1))
}

pub(super) fn ends_with_comma(code: &[Token]) -> bool {
    code.last()
        .is_some_and(|t| matches!(t.kind, TokenKind::Mark(",")))
}
