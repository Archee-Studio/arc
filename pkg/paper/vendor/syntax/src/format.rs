#[path = "format/spacing.rs"]
mod spacing;
#[path = "format/wrap.rs"]
mod wrap;

use crate::lexer::{Token, TokenKind, lex};
use crate::report::Source;

use self::spacing::{
    LineMode, is_continuation_op, is_continuation_start, is_no_comma_end, render_slice,
    split_trailing_comment, token_text,
};
use self::wrap::{BlockKind, WrapCtx, classify_open, emit_wrapped, match_close};

pub const DEFAULT_MAX_WIDTH: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormatOptions {
    pub max_width: usize,
}

impl Default for FormatOptions {
    fn default() -> Self {
        Self {
            max_width: DEFAULT_MAX_WIDTH,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AfterParams {
    No,
    Yes,
}

#[derive(Clone, Copy, Debug)]
struct BlockFrame {
    kind: BlockKind,
    open_indent: usize,
    is_part_header: bool,
}

fn leading_closes(line: &[Token]) -> usize {
    line.iter()
        .take_while(|token| matches!(token.kind, TokenKind::Mark("}" | ")" | "]")))
        .count()
}

fn header(line: &[Token]) -> bool {
    matches!(line.first().map(|token| &token.kind), Some(TokenKind::Word(word)) if word == "arc")
}

fn path_slash(line: &[Token]) -> bool {
    matches!(line.first().map(|token| &token.kind), Some(TokenKind::Word(word)) if word == "use")
}

fn next_code_line<'a>(lines: &[&'a [Token]], from: usize) -> Option<&'a [Token]> {
    for line in lines.iter().skip(from) {
        let Some(first) = line.first() else {
            continue;
        };
        if first.kind == TokenKind::Comment {
            continue;
        }
        return Some(line);
    }
    None
}

fn classify_open_across(lines: &[&[Token]], line_idx: usize, open_idx: usize) -> BlockKind {
    let Some(line) = lines.get(line_idx) else {
        return BlockKind::BraceStatement;
    };
    let Some(open_tok) = line.get(open_idx) else {
        return BlockKind::BraceStatement;
    };
    let (open_m, close_m) = match open_tok.kind {
        TokenKind::Mark("{") => ("{", "}"),
        TokenKind::Mark("[") => ("[", "]"),
        TokenKind::Mark("(") => ("(", ")"),
        _ => return BlockKind::BraceStatement,
    };
    let mut inner: Vec<Token> = Vec::new();
    let mut depth = 0_usize;
    let mut found = false;
    for (li, cur) in lines.iter().enumerate().skip(line_idx) {
        let start_col = if li == line_idx { open_idx } else { 0 };
        for tok in cur.iter().skip(start_col) {
            if tok.kind == TokenKind::Comment {
                continue;
            }
            match tok.kind {
                TokenKind::Mark(m) if m == open_m => {
                    if depth > 0 {
                        inner.push(tok.clone());
                    }
                    depth += 1;
                }
                TokenKind::Mark(m) if m == close_m => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        found = true;
                        break;
                    }
                    inner.push(tok.clone());
                }
                _ => {
                    if depth > 0 {
                        inner.push(tok.clone());
                    }
                }
            }
        }
        if found {
            break;
        }
    }
    classify_open(line, open_idx, &inner)
}

fn is_part_header_line(code: &[Token]) -> bool {
    matches!(code.first().map(|t| &t.kind), Some(TokenKind::Word(w)) if w == "part")
        || (matches!(code.first().map(|t| &t.kind), Some(TokenKind::Word(w)) if w == "export")
            && matches!(code.get(1).map(|t| &t.kind), Some(TokenKind::Word(w)) if w == "part"))
}

fn update_stack(
    stack: &mut Vec<BlockFrame>,
    lines: &[&[Token]],
    line_idx: usize,
    code: &[Token],
    line_indent: usize,
    after_params: AfterParams,
) {
    let mut skip_leading = leading_closes(code);
    let opens_part_header = is_part_header_line(code);
    for (idx, tok) in code.iter().enumerate() {
        match tok.kind {
            TokenKind::Mark("}" | "]" | ")") => {
                if skip_leading > 0 {
                    skip_leading -= 1;
                    continue;
                }
                stack.pop();
            }
            TokenKind::Mark("{" | "[" | "(") => {
                let kind = if after_params == AfterParams::Yes
                    && matches!(tok.kind, TokenKind::Mark("{"))
                {
                    BlockKind::BraceStatement
                } else if match_close(code, idx).is_some() {
                    let inner = match_close(code, idx)
                        .and_then(|close| code.get(idx + 1..close))
                        .unwrap_or(&[]);
                    classify_open(code, idx, inner)
                } else {
                    classify_open_across(lines, line_idx, idx)
                };
                let is_part_header = opens_part_header && matches!(tok.kind, TokenKind::Mark("("));
                stack.push(BlockFrame {
                    kind,
                    open_indent: line_indent,
                    is_part_header,
                });
            }
            _ => {}
        }
    }
}

fn end_frame_is_comma(stack: &[BlockFrame], code: &[Token], after_params: AfterParams) -> bool {
    let mut depth_stack: Vec<bool> = stack.iter().map(|f| f.kind.is_comma_block()).collect();
    let mut skip_leading = leading_closes(code);
    for (idx, tok) in code.iter().enumerate() {
        match tok.kind {
            TokenKind::Mark("}" | "]" | ")") => {
                if skip_leading > 0 {
                    skip_leading -= 1;
                    continue;
                }
                depth_stack.pop();
            }
            TokenKind::Mark("{" | "[" | "(") => {
                let kind = if after_params == AfterParams::Yes
                    && matches!(tok.kind, TokenKind::Mark("{"))
                {
                    BlockKind::BraceStatement
                } else {
                    let inner = match_close(code, idx)
                        .and_then(|close| code.get(idx + 1..close))
                        .unwrap_or(&[]);
                    classify_open(code, idx, inner)
                };
                depth_stack.push(kind.is_comma_block());
            }
            _ => {}
        }
    }
    depth_stack.last().copied().unwrap_or(false)
}

fn needs_trailing_comma(
    code: &[Token],
    stack: &[BlockFrame],
    lines: &[&[Token]],
    line_idx: usize,
    after_params: AfterParams,
) -> bool {
    if !end_frame_is_comma(stack, code, after_params) {
        return false;
    }
    let Some(last) = code.last() else {
        return false;
    };
    if is_no_comma_end(last) {
        return false;
    }
    let Some(next) = next_code_line(lines, line_idx + 1) else {
        return false;
    };
    if let Some(next_first) = next.first()
        && is_continuation_start(next_first)
    {
        return false;
    }
    true
}

fn emit_plain_mode(
    source: &Source,
    code: &[Token],
    comment: Option<&Token>,
    mode: LineMode,
    indent: usize,
    out: &mut String,
) {
    out.push_str(&"  ".repeat(indent));
    out.push_str(&render_slice(source, code, mode));
    if let Some(c) = comment {
        out.push(' ');
        out.push_str(token_text(source, c));
    }
    out.push('\n');
}

#[must_use]
pub fn format(source: &Source) -> String {
    format_with(
        source,
        FormatOptions {
            max_width: usize::MAX,
        },
    )
}

#[must_use]
pub fn format_with(source: &Source, options: FormatOptions) -> String {
    let (tokens, _) = lex(source);
    let lines: Vec<&[Token]> = tokens
        .split(|token| matches!(token.kind, TokenKind::Newline | TokenKind::End))
        .collect();
    let mut out = String::with_capacity(source.text.len());
    let mut stack: Vec<BlockFrame> = Vec::new();
    let mut blank = true;
    let mut cont = false;
    for (line_idx, line) in lines.iter().enumerate() {
        let Some(first) = line.first() else {
            if !blank {
                out.push('\n');
                blank = true;
            }
            continue;
        };
        let (code, comment) = split_trailing_comment(line);
        let is_comment_only = first.kind == TokenKind::Comment;
        let closes = if is_comment_only {
            0
        } else {
            leading_closes(code)
        };
        if closes > 0 && out.ends_with("\n\n") {
            out.pop();
        }
        let mut popped_indent = None;
        let mut after_params = AfterParams::No;
        for _ in 0..closes {
            if let Some(frame) = stack.pop() {
                popped_indent = Some(frame.open_indent);
                if frame.is_part_header {
                    after_params = AfterParams::Yes;
                }
            }
        }
        let line_indent = if closes > 0 {
            popped_indent.unwrap_or(0)
        } else {
            let base = stack.last().map_or(0, |f| f.open_indent + 1);
            if cont && !is_comment_only {
                base + 1
            } else {
                base
            }
        };
        if is_comment_only {
            emit_plain_mode(source, line, None, LineMode::Plain, line_indent, &mut out);
            blank = false;
            continue;
        }
        let mode = if header(code) && line_indent == 0 {
            LineMode::Header
        } else if path_slash(code) && line_indent == 0 {
            LineMode::Slash
        } else {
            LineMode::Plain
        };
        let add_comma = matches!(mode, LineMode::Plain)
            && needs_trailing_comma(code, &stack, &lines, line_idx, after_params);
        let allow_comma_split = closes == 0
            && stack
                .last()
                .is_some_and(|frame| frame.kind.is_comma_block());
        let outer_indent = stack.last().map_or(0, |f| f.open_indent);
        if matches!(mode, LineMode::Plain) {
            emit_wrapped(
                source,
                code,
                comment,
                WrapCtx {
                    indent: line_indent,
                    max_width: options.max_width,
                    add_comma,
                    allow_comma_split,
                    outer_is_comma: allow_comma_split,
                    outer_indent,
                },
                &mut out,
            );
        } else {
            emit_plain_mode(source, code, comment, mode, line_indent, &mut out);
        }
        update_stack(
            &mut stack,
            &lines,
            line_idx,
            code,
            line_indent,
            after_params,
        );
        cont = code.last().is_some_and(is_continuation_op);
        let opens_block = matches!(
            code.last().map(|t| &t.kind),
            Some(TokenKind::Mark("{" | "[" | "("))
        );
        blank = opens_block;
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}
