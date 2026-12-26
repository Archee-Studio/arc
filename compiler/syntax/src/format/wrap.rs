#[path = "wrap/split.rs"]
mod split;

use split::{
    ends_with_comma, find_binary_split, join_close_suffix, join_prefix_open, split_check_message,
    try_split_comma_list,
};

use super::spacing::{LineMode, push_spaces, render_slice_if_fits, render_slice_into, token_text};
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
    "part", "rule", "change", "need", "test", "when", "with", "default", "enum", "spec", "stack",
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
    match (line.first().map(|t| &t.kind), line.get(1).map(|t| &t.kind)) {
        (Some(TokenKind::Word(word)), _) if STMT_KEYWORDS.contains(&word.as_str()) => true,
        (Some(TokenKind::Word(first)), Some(TokenKind::Word(second)))
            if first == "export" && second == "part" =>
        {
            true
        }
        _ => false,
    }
}

fn is_if_or_else_brace(line: &[Token], open_idx: usize) -> bool {
    if open_idx == 0 {
        return false;
    }
    if matches!(
        line.get(open_idx - 1).map(|t| &t.kind),
        Some(TokenKind::Word(w)) if w == "else"
    ) {
        return true;
    }
    let mut depth = 0_usize;
    for tok in line.get(..open_idx).unwrap_or(&[]).iter().rev() {
        match &tok.kind {
            TokenKind::Mark(")" | "]" | "}") => depth += 1,
            TokenKind::Mark("(" | "[" | "{") => {
                if depth == 0 {
                    return false;
                }
                depth -= 1;
            }
            TokenKind::Mark("=" | "," | ";" | "=>" | "->") if depth == 0 => return false,
            TokenKind::Word(w) if depth == 0 && w == "if" => return true,
            _ => {}
        }
    }
    false
}

pub(super) fn classify_open(line: &[Token], open_idx: usize, inner: &[Token]) -> BlockKind {
    let Some(open_tok) = line.get(open_idx) else {
        return BlockKind::BraceStatement;
    };
    match open_tok.kind {
        TokenKind::Mark("{") => {
            if is_statement_line(line)
                || is_if_or_else_brace(line, open_idx)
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

fn has_wrappable_items(tokens: &[Token], sep: &str, kind: BlockKind) -> bool {
    let mut start = 0_usize;
    let mut depth = 0_usize;
    let mut count = 0_usize;
    let mut first_has_eq = false;
    for (idx, tok) in tokens.iter().enumerate() {
        match tok.kind {
            TokenKind::Mark("{" | "(" | "[") => depth += 1,
            TokenKind::Mark("}" | ")" | "]") => depth = depth.saturating_sub(1),
            TokenKind::Mark("=") if count == 0 => first_has_eq = true,
            TokenKind::Mark(mark) if depth == 0 && mark == sep => {
                if idx > start {
                    count += 1;
                    if count >= 2 {
                        return true;
                    }
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    if tokens.len() > start {
        count += 1;
        if count >= 2 {
            return true;
        }
    }
    kind == BlockKind::BraceRecord && sep == "," && count == 1 && first_has_eq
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
    let has_semi = has_top_level_mark(inner, ";");
    if kind == BlockKind::BraceStatement && is_statement_line(tokens) && !has_semi {
        return None;
    }
    let sep = if has_semi { ";" } else { "," };
    if has_wrappable_items(inner, sep, kind) {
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
    tokens
        .get(cand.close + 1..)
        .unwrap_or(&[])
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

fn emit_single(
    source: &Source,
    code: &[Token],
    comment: Option<&Token>,
    indent: usize,
    comma: TrailingComma,
    out: &mut String,
) {
    push_spaces(out, indent);
    render_slice_into(source, code, LineMode::Plain, out);
    if matches!(comma, TrailingComma::Add) && !ends_with_comma(code) {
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

    const fn tail_comma(self) -> TrailingComma {
        if self.add_comma {
            TrailingComma::Add
        } else {
            TrailingComma::Keep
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
    let (Some(open_tok), Some(close_tok)) = (code.get(cand.open), code.get(cand.close)) else {
        emit_single(source, code, comment, ctx.indent, ctx.tail_comma(), out);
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
    push_spaces(out, ctx.indent);
    if !prefix.is_empty() {
        render_slice_into(source, prefix, LineMode::Plain, out);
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
    push_spaces(out, ctx.indent);
    out.push_str(token_text(source, close_tok));
    let extra_closes = suffix_leading_closes(suffix).saturating_sub(unclosed_opens(prefix));
    if !suffix.is_empty() && extra_closes > 0 {
        if ctx.outer_is_comma {
            out.push(',');
        }
        out.push('\n');
        push_spaces(out, ctx.outer_indent);
        render_slice_into(source, suffix, LineMode::Plain, out);
    } else if !suffix.is_empty() {
        if !join_close_suffix(close_tok, suffix) {
            out.push(' ');
        }
        render_slice_into(source, suffix, LineMode::Plain, out);
    }
    if ctx.add_comma && !ends_with_comma(code) {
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
    let tail_comma = ctx.tail_comma();
    if ctx.max_width == usize::MAX {
        emit_single(source, code, comment, ctx.indent, tail_comma, out);
        return;
    }
    let extra_comma = usize::from(ctx.add_comma && !ends_with_comma(code));
    let base_len = ctx.indent.saturating_mul(2).saturating_add(extra_comma);
    if base_len <= ctx.max_width {
        let saved = out.len();
        push_spaces(out, ctx.indent);
        if render_slice_if_fits(source, code, LineMode::Plain, ctx.max_width - base_len, out) {
            if matches!(tail_comma, TrailingComma::Add) && !ends_with_comma(code) {
                out.push(',');
            }
            if let Some(c) = comment {
                out.push(' ');
                out.push_str(token_text(source, c));
            }
            out.push('\n');
            return;
        }
        out.truncate(saved);
    }
    if ctx.allow_comma_split
        && let Some(items) = try_split_comma_list(code)
    {
        let last_idx = items.len().saturating_sub(1);
        let had_trailing_comma = ends_with_comma(code);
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
    if let Some(cand) = find_outermost_group(code).or_else(|| find_nested_group(code)) {
        emit_group(source, code, comment, cand, ctx, out);
        return;
    }
    emit_single(source, code, comment, ctx.indent, tail_comma, out);
}
