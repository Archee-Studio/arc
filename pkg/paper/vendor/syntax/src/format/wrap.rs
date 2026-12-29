use super::spacing::{
    LineMode, is_fit_pair_at_slash, is_value_token, render_slice, tight_pair, token_text,
};
use crate::lexer::{Token, TokenKind};
use crate::report::Source;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BlockKind {
    BraceRecord,
    BraceStatement,
    BracketList,
    BracketComp,
    ParenCall,
    ParenGroup,
}

impl BlockKind {
    pub(super) const fn is_comma_block(self) -> bool {
        matches!(
            self,
            Self::BraceRecord | Self::BracketList | Self::ParenCall
        )
    }
}

const STMT_KEYWORDS: &[&str] = &[
    "part", "rule", "change", "need", "test", "when", "with", "default", "export", "stack",
];

pub(super) fn has_top_level_mark(tokens: &[Token], target: &str) -> bool {
    let mut depth = 0_usize;
    for tok in tokens {
        match tok.kind {
            TokenKind::Mark("{" | "(" | "[") => depth += 1,
            TokenKind::Mark("}" | ")" | "]") => depth = depth.saturating_sub(1),
            TokenKind::Mark(mark) if depth == 0 && mark == target => return true,
            _ => {}
        }
    }
    false
}

pub(super) fn has_top_level_word(tokens: &[Token], target: &str) -> bool {
    let mut depth = 0_usize;
    for tok in tokens {
        match tok.kind {
            TokenKind::Mark("{" | "(" | "[") => depth += 1,
            TokenKind::Mark("}" | ")" | "]") => depth = depth.saturating_sub(1),
            TokenKind::Word(ref word) if depth == 0 && word == target => return true,
            _ => {}
        }
    }
    false
}

pub(super) fn is_statement_line(line: &[Token]) -> bool {
    matches!(
        line.first().map(|t| &t.kind),
        Some(TokenKind::Word(word)) if STMT_KEYWORDS.contains(&word.as_str())
    )
}

pub(super) fn classify_open(line: &[Token], open_idx: usize, inner: &[Token]) -> BlockKind {
    let Some(open_tok) = line.get(open_idx) else {
        return BlockKind::BraceStatement;
    };
    match open_tok.kind {
        TokenKind::Mark("{") => {
            if is_statement_line(line)
                || has_top_level_mark(inner, ";")
                || has_top_level_mark(inner, "->")
            {
                BlockKind::BraceStatement
            } else {
                BlockKind::BraceRecord
            }
        }
        TokenKind::Mark("[") => {
            if has_top_level_word(inner, "for") {
                BlockKind::BracketComp
            } else {
                BlockKind::BracketList
            }
        }
        TokenKind::Mark("(") => {
            let is_call = open_idx > 0
                && line.get(open_idx - 1).is_some_and(|prev| {
                    matches!(prev.kind, TokenKind::Word(_)) && prev.span.end == open_tok.span.start
                });
            if is_call {
                BlockKind::ParenCall
            } else {
                BlockKind::ParenGroup
            }
        }
        _ => BlockKind::BraceStatement,
    }
}

pub(super) fn match_close(tokens: &[Token], open_idx: usize) -> Option<usize> {
    let (open_m, close_m) = match tokens.get(open_idx).map(|t| &t.kind) {
        Some(TokenKind::Mark("{")) => ("{", "}"),
        Some(TokenKind::Mark("[")) => ("[", "]"),
        Some(TokenKind::Mark("(")) => ("(", ")"),
        _ => return None,
    };
    let mut depth = 0_usize;
    for (idx, tok) in tokens.iter().enumerate().skip(open_idx) {
        match tok.kind {
            TokenKind::Mark(m) if m == open_m => depth += 1,
            TokenKind::Mark(m) if m == close_m => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

pub(super) fn split_top_level<'a>(tokens: &'a [Token], sep: &str) -> Vec<&'a [Token]> {
    let mut parts = Vec::new();
    let mut start = 0_usize;
    let mut depth = 0_usize;
    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            TokenKind::Mark("{" | "(" | "[") => depth += 1,
            TokenKind::Mark("}" | ")" | "]") => depth = depth.saturating_sub(1),
            TokenKind::Mark(mark) if depth == 0 && mark == sep => {
                if let Some(slice) = tokens.get(start..idx)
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
    parts
}

struct GroupCandidate {
    open: usize,
    close: usize,
    kind: BlockKind,
    sep: &'static str,
}

fn wrappable_group(tokens: &[Token], open: usize) -> Option<GroupCandidate> {
    let close = match_close(tokens, open)?;
    let inner = tokens.get(open + 1..close)?;
    if inner.is_empty() {
        return None;
    }
    let kind = classify_open(tokens, open, inner);
    if matches!(kind, BlockKind::ParenGroup | BlockKind::BracketComp) {
        return None;
    }
    if kind == BlockKind::BraceStatement
        && is_statement_line(tokens)
        && !has_top_level_mark(inner, ";")
    {
        return None;
    }
    let has_semi = has_top_level_mark(inner, ";");
    let sep = if has_semi { ";" } else { "," };
    let items = split_top_level(inner, sep);
    let record_single = kind == BlockKind::BraceRecord
        && !has_semi
        && items.len() == 1
        && items
            .first()
            .is_some_and(|item| item.iter().any(|t| matches!(t.kind, TokenKind::Mark("="))));
    if items.len() >= 2 || record_single {
        return Some(GroupCandidate {
            open,
            close,
            kind,
            sep,
        });
    }
    None
}

fn find_outermost_group(tokens: &[Token]) -> Option<GroupCandidate> {
    let mut depth = 0_usize;
    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            TokenKind::Mark("{" | "[" | "(") => {
                if depth == 0
                    && let Some(cand) = wrappable_group(tokens, idx)
                {
                    return Some(cand);
                }
                depth += 1;
            }
            TokenKind::Mark("}" | "]" | ")") => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

fn is_clean_nested_group(tokens: &[Token], cand: &GroupCandidate) -> bool {
    let suffix = tokens.get(cand.close + 1..).unwrap_or(&[]);
    suffix
        .iter()
        .all(|t| matches!(t.kind, TokenKind::Mark("}" | "]" | ")" | "," | ";")))
}

fn find_nested_group(tokens: &[Token]) -> Option<GroupCandidate> {
    for (idx, tok) in tokens.iter().enumerate() {
        if matches!(tok.kind, TokenKind::Mark("{" | "[" | "("))
            && let Some(cand) = wrappable_group(tokens, idx)
            && is_clean_nested_group(tokens, &cand)
        {
            return Some(cand);
        }
    }
    None
}

fn binary_prec(tokens: &[Token], idx: usize) -> Option<u8> {
    let tok = tokens.get(idx)?;
    if idx == 0 {
        return None;
    }
    let prev = tokens.get(idx - 1)?;
    if !is_value_token(prev) {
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

fn split_check_message(tokens: &[Token]) -> (&[Token], Option<&[Token]>) {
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

fn find_binary_split(tokens: &[Token]) -> Option<Vec<&[Token]>> {
    let mut depth = 0_usize;
    let mut lowest_prec: Option<u8> = None;
    let mut positions: Vec<(usize, u8)> = Vec::new();
    let in_stmt_header = matches!(
        tokens.first().map(|t| &t.kind),
        Some(TokenKind::Word(word)) if matches!(word.as_str(), "use" | "arc" | "part" | "rule" | "change" | "need" | "test" | "export" | "default" | "type")
    );
    if in_stmt_header || has_top_level_mark(tokens, ",") {
        return None;
    }
    let last_idx = tokens.len().saturating_sub(1);
    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            TokenKind::Mark("{" | "(" | "[") => depth += 1,
            TokenKind::Mark("}" | ")" | "]") => depth = depth.saturating_sub(1),
            _ if depth == 0 && idx < last_idx => {
                if let Some(prec) = binary_prec(tokens, idx) {
                    lowest_prec = Some(lowest_prec.map_or(prec, |cur| cur.min(prec)));
                    positions.push((idx, prec));
                }
            }
            _ => {}
        }
    }
    let min_prec = lowest_prec?;
    let mut parts = Vec::new();
    let mut start = 0_usize;
    for (pos, prec) in positions {
        if prec == min_prec
            && let Some(slice) = tokens.get(start..=pos)
            && !slice.is_empty()
        {
            parts.push(slice);
            start = pos + 1;
        }
    }
    if let Some(tail) = tokens.get(start..)
        && !tail.is_empty()
    {
        parts.push(tail);
    }
    (parts.len() >= 2).then_some(parts)
}

fn try_split_comma_list(tokens: &[Token]) -> Option<Vec<&[Token]>> {
    let items = split_top_level(tokens, ",");
    (items.len() >= 2).then_some(items)
}

fn join_prefix_open(prefix: &[Token], open: &Token) -> bool {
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

fn join_close_suffix(close: &Token, suffix: &[Token]) -> bool {
    let Some(first) = suffix.first() else {
        return true;
    };
    let after = suffix.get(1);
    tight_pair(None, close, first, after)
}

fn emit_single(
    source: &Source,
    code: &[Token],
    comment: Option<&Token>,
    indent: usize,
    comma: TrailingComma,
    out: &mut String,
) {
    out.push_str(&"  ".repeat(indent));
    out.push_str(&render_slice(source, code, LineMode::Plain));
    if matches!(comma, TrailingComma::Add)
        && !code
            .last()
            .is_some_and(|t| matches!(t.kind, TokenKind::Mark(",")))
    {
        out.push(',');
    }
    if let Some(c) = comment {
        out.push(' ');
        out.push_str(token_text(source, c));
    }
    out.push('\n');
}

fn unclosed_opens(tokens: &[Token]) -> usize {
    let mut depth = 0_usize;
    for tok in tokens {
        match tok.kind {
            TokenKind::Mark("{" | "[" | "(") => depth += 1,
            TokenKind::Mark("}" | "]" | ")") => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth
}

fn suffix_leading_closes(tokens: &[Token]) -> usize {
    tokens
        .iter()
        .take_while(|t| matches!(t.kind, TokenKind::Mark("}" | "]" | ")")))
        .count()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TrailingComma {
    Keep,
    Add,
}

#[derive(Clone, Copy)]
pub(super) struct WrapCtx {
    pub(super) indent: usize,
    pub(super) max_width: usize,
    pub(super) add_comma: bool,
    pub(super) allow_comma_split: bool,
    pub(super) outer_is_comma: bool,
    pub(super) outer_indent: usize,
}

impl WrapCtx {
    const fn child(self, indent: usize, comma: TrailingComma) -> Self {
        Self {
            indent,
            max_width: self.max_width,
            add_comma: matches!(comma, TrailingComma::Add),
            allow_comma_split: false,
            outer_is_comma: self.outer_is_comma,
            outer_indent: self.outer_indent,
        }
    }
}

fn emit_group(
    source: &Source,
    code: &[Token],
    comment: Option<&Token>,
    cand: GroupCandidate,
    ctx: WrapCtx,
    out: &mut String,
) {
    let Some(open_tok) = code.get(cand.open) else {
        emit_single(
            source,
            code,
            comment,
            ctx.indent,
            if ctx.add_comma {
                TrailingComma::Add
            } else {
                TrailingComma::Keep
            },
            out,
        );
        return;
    };
    let Some(close_tok) = code.get(cand.close) else {
        emit_single(
            source,
            code,
            comment,
            ctx.indent,
            if ctx.add_comma {
                TrailingComma::Add
            } else {
                TrailingComma::Keep
            },
            out,
        );
        return;
    };
    let prefix = code.get(..cand.open).unwrap_or(&[]);
    let inner = code.get(cand.open + 1..cand.close).unwrap_or(&[]);
    let suffix = code.get(cand.close + 1..).unwrap_or(&[]);
    let items = split_top_level(inner, cand.sep);
    let trailing_comma = if cand.sep == "," && cand.kind.is_comma_block() {
        TrailingComma::Add
    } else {
        TrailingComma::Keep
    };
    out.push_str(&"  ".repeat(ctx.indent));
    if !prefix.is_empty() {
        out.push_str(&render_slice(source, prefix, LineMode::Plain));
        if !join_prefix_open(prefix, open_tok) {
            out.push(' ');
        }
    }
    out.push_str(token_text(source, open_tok));
    if let Some(c) = comment {
        out.push(' ');
        out.push_str(token_text(source, c));
    }
    out.push('\n');
    for item in items {
        emit_wrapped(
            source,
            item,
            None,
            ctx.child(ctx.indent + 1, trailing_comma),
            out,
        );
    }
    out.push_str(&"  ".repeat(ctx.indent));
    out.push_str(token_text(source, close_tok));
    let extra_closes = suffix_leading_closes(suffix).saturating_sub(unclosed_opens(prefix));
    if !suffix.is_empty() && extra_closes > 0 {
        if ctx.outer_is_comma {
            out.push(',');
        }
        out.push('\n');
        out.push_str(&"  ".repeat(ctx.outer_indent));
        out.push_str(&render_slice(source, suffix, LineMode::Plain));
    } else if !suffix.is_empty() {
        if !join_close_suffix(close_tok, suffix) {
            out.push(' ');
        }
        out.push_str(&render_slice(source, suffix, LineMode::Plain));
    }
    if ctx.add_comma
        && !code
            .last()
            .is_some_and(|t| matches!(t.kind, TokenKind::Mark(",")))
    {
        out.push(',');
    }
    out.push('\n');
}

pub(super) fn emit_wrapped(
    source: &Source,
    code: &[Token],
    comment: Option<&Token>,
    ctx: WrapCtx,
    out: &mut String,
) {
    let pad_len = ctx.indent * 2;
    let single = render_slice(source, code, LineMode::Plain);
    let extra_comma = usize::from(
        ctx.add_comma
            && !code
                .last()
                .is_some_and(|t| matches!(t.kind, TokenKind::Mark(","))),
    );
    let tail_comma = if ctx.add_comma {
        TrailingComma::Add
    } else {
        TrailingComma::Keep
    };
    if pad_len + single.chars().count() + extra_comma <= ctx.max_width {
        emit_single(source, code, comment, ctx.indent, tail_comma, out);
        return;
    }
    if ctx.allow_comma_split
        && let Some(items) = try_split_comma_list(code)
    {
        let last_idx = items.len().saturating_sub(1);
        let had_trailing_comma = code
            .last()
            .is_some_and(|t| matches!(t.kind, TokenKind::Mark(",")));
        for (idx, item) in items.iter().enumerate() {
            let item_comma = if idx < last_idx || ctx.add_comma || had_trailing_comma {
                TrailingComma::Add
            } else {
                TrailingComma::Keep
            };
            let item_comment = if idx == 0 { comment } else { None };
            emit_wrapped(
                source,
                item,
                item_comment,
                ctx.child(ctx.indent, item_comma),
                out,
            );
        }
        return;
    }
    let (expr_part, check_msg) = split_check_message(code);
    if let Some(parts) = find_binary_split(expr_part) {
        let last_idx = parts.len().saturating_sub(1);
        for (idx, part) in parts.iter().enumerate() {
            let line_indent = if idx == 0 { ctx.indent } else { ctx.indent + 1 };
            let line_comment = if idx == 0 { comment } else { None };
            if idx == last_idx {
                if let Some(msg) = check_msg {
                    let mut combined = Vec::with_capacity(part.len() + msg.len());
                    combined.extend_from_slice(part);
                    combined.extend_from_slice(msg);
                    emit_wrapped(
                        source,
                        &combined,
                        line_comment,
                        ctx.child(line_indent, tail_comma),
                        out,
                    );
                } else {
                    emit_wrapped(
                        source,
                        part,
                        line_comment,
                        ctx.child(line_indent, tail_comma),
                        out,
                    );
                }
            } else {
                emit_wrapped(
                    source,
                    part,
                    line_comment,
                    ctx.child(line_indent, TrailingComma::Keep),
                    out,
                );
            }
        }
        return;
    }
    if let Some(cand) = find_outermost_group(code) {
        emit_group(source, code, comment, cand, ctx, out);
        return;
    }
    if let Some(cand) = find_nested_group(code) {
        emit_group(source, code, comment, cand, ctx, out);
        return;
    }
    emit_single(source, code, comment, ctx.indent, tail_comma, out);
}
