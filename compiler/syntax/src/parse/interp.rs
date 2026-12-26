use super::{Parsed, Parser};
use crate::ast::{Expr, ExprKind, MatchArm, Op, Pattern};
use crate::lexer::{Span, TokenKind};
use crate::report::Source;

impl Parser<'_> {
    pub(super) fn parse_interp(&mut self, raw: String, span: Span) -> Parsed<Expr> {
        let bytes = raw.as_bytes();
        let mut idx = 0_usize;
        let mut has_magic = false;
        while let Some(byte) = bytes.get(idx).copied() {
            match byte {
                b'{' if bytes.get(idx + 1) == Some(&b'{') => {
                    has_magic = true;
                    idx += 2;
                }
                b'}' if bytes.get(idx + 1) == Some(&b'}') => {
                    has_magic = true;
                    idx += 2;
                }
                b'{' if bytes.get(idx + 1).is_some_and(|b| !b.is_ascii_whitespace()) => {
                    has_magic = true;
                    break;
                }
                _ => idx += 1,
            }
        }
        if !has_magic {
            return Ok(Expr {
                kind: ExprKind::Text(raw),
                span,
            });
        }
        let mut parts: Vec<(bool, String, usize)> = Vec::new();
        let mut lit = String::new();
        let mut has_expr = false;
        let mut chars = raw.char_indices().peekable();
        while let Some((pos, ch)) = chars.next() {
            if ch == '{' {
                if let Some(&(_, '{')) = chars.peek() {
                    chars.next();
                    lit.push('{');
                    continue;
                }
                if let Some(&(_, next)) = chars.peek()
                    && !next.is_ascii_whitespace()
                {
                    if !lit.is_empty() {
                        parts.push((false, std::mem::take(&mut lit), pos));
                    }
                    let start_byte = pos + 1;
                    let mut depth = 1_usize;
                    let mut end_byte = None;
                    for (inner_pos, inner_ch) in chars.by_ref() {
                        if inner_ch == '{' {
                            depth += 1;
                        } else if inner_ch == '}' {
                            depth -= 1;
                            if depth == 0 {
                                end_byte = Some(inner_pos);
                                break;
                            }
                        }
                    }
                    let Some(end_byte) = end_byte else {
                        return self.fail(
                            Span {
                                start: span.start + 1 + pos,
                                end: span.end,
                            },
                            "unclosed `{` in text interpolation",
                            "close it with `}` or escape a literal brace as `{{`",
                        );
                    };
                    let inner = raw.get(start_byte..end_byte).unwrap_or("").trim();
                    if inner.is_empty() {
                        return self.fail(
                            Span {
                                start: span.start + 1 + pos,
                                end: span.start + 2 + end_byte,
                            },
                            "empty `{}` in text interpolation",
                            "put an expression inside `{...}`",
                        );
                    }
                    has_expr = true;
                    parts.push((true, inner.to_owned(), span.start + 1 + start_byte));
                    continue;
                }
                lit.push('{');
            } else if ch == '}' {
                if let Some(&(_, '}')) = chars.peek() {
                    chars.next();
                }
                lit.push('}');
            } else {
                lit.push(ch);
            }
        }
        if !lit.is_empty() {
            parts.push((false, lit, span.start));
        }
        if !has_expr {
            let joined: String = parts.into_iter().map(|(_, s, _)| s).collect();
            return Ok(Expr {
                kind: ExprKind::Text(joined),
                span,
            });
        }
        let mut acc: Option<Expr> = None;
        for (is_expr, chunk, offset) in parts {
            let piece = if is_expr {
                let sub = Source::new(&self.source.name, &chunk);
                let (expr, sub_reports) = super::expression(&sub);
                for rep in sub_reports {
                    let start_chars = rep.column.saturating_sub(1);
                    let width_chars = rep.width.max(1);
                    let rel_start = chunk
                        .char_indices()
                        .nth(start_chars)
                        .map_or(chunk.len(), |(byte_at, _)| byte_at);
                    let rel_end = chunk
                        .char_indices()
                        .nth(start_chars + width_chars)
                        .map_or(chunk.len(), |(byte_at, _)| byte_at);
                    let sub_span = Span {
                        start: offset + rel_start,
                        end: offset + rel_end.max(rel_start),
                    };
                    self.reports
                        .push(self.reporter.report(sub_span, rep.message, rep.fix));
                }
                expr.ok_or(super::Stop)?
            } else {
                Expr {
                    kind: ExprKind::Text(chunk),
                    span,
                }
            };
            acc = Some(match acc {
                None if is_expr => Expr {
                    kind: ExprKind::Binary(
                        Op::Add,
                        Box::new(Expr {
                            kind: ExprKind::Text(String::new()),
                            span,
                        }),
                        Box::new(piece),
                    ),
                    span,
                },
                None => piece,
                Some(prev) => Expr {
                    kind: ExprKind::Binary(Op::Add, Box::new(prev), Box::new(piece)),
                    span,
                },
            });
        }
        Ok(acc.unwrap_or(Expr {
            kind: ExprKind::Text(String::new()),
            span,
        }))
    }

    pub(super) fn parse_match(&mut self, start: Span) -> Parsed<Expr> {
        let prev = self.no_struct;
        self.no_struct = true;
        let value = self.expr();
        self.no_struct = prev;
        let value = value?;
        self.lines();
        self.need("{", "open the `match` arms with `{`")?;
        let mut arms = Vec::new();
        loop {
            self.lines();
            if self.eat("}") {
                break;
            }
            if *self.peek() == TokenKind::End {
                return self.fail(start, "this `match` is never closed", "add `}`");
            }
            let arm_start = self.span();
            let mut patterns = vec![self.parse_pattern()?];
            while self.eat("|") {
                patterns.push(self.parse_pattern()?);
            }
            self.need("=>", "write `=> value` after the pattern")?;
            let body = self.expr()?;
            let span = arm_start.to(body.span);
            arms.push(MatchArm {
                patterns,
                body,
                span,
            });
            if !self.eat(",") && !self.is("}") && *self.peek() != TokenKind::Newline {
                let span = self.span();
                let found = self.found();
                return self.fail(
                    span,
                    format!("expected `,`, newline or `}}`, found {found}"),
                    "separate match arms with commas or new lines",
                );
            }
        }
        Ok(Expr {
            kind: ExprKind::Match {
                value: Box::new(value),
                arms,
            },
            span: start.to(self.last()),
        })
    }

    fn parse_pattern(&mut self) -> Parsed<Pattern> {
        if self.peek_word() == Some("_") {
            self.bump();
            return Ok(Pattern::Wild);
        }
        if self.eat("..=") {
            let end = self.pattern_atom()?;
            return Ok(Pattern::Range {
                start: None,
                end: Some(end),
                inclusive: true,
            });
        }
        if self.eat("..") {
            let end = self.pattern_atom()?;
            return Ok(Pattern::Range {
                start: None,
                end: Some(end),
                inclusive: false,
            });
        }
        let first = self.pattern_atom()?;
        if self.eat("..=") {
            let end = self.pattern_atom()?;
            let first = Self::propagate_range_unit(first, &end);
            return Ok(Pattern::Range {
                start: Some(first),
                end: Some(end),
                inclusive: true,
            });
        }
        if self.eat("..") {
            if self.is("=>") || self.is("|") {
                return Ok(Pattern::Range {
                    start: Some(first),
                    end: None,
                    inclusive: false,
                });
            }
            let end = self.pattern_atom()?;
            let first = Self::propagate_range_unit(first, &end);
            return Ok(Pattern::Range {
                start: Some(first),
                end: Some(end),
                inclusive: false,
            });
        }
        Ok(Pattern::Value(first))
    }

    fn pattern_atom(&mut self) -> Parsed<Expr> {
        let start = self.span();
        if self.eat("-") {
            let inner = self.atom()?;
            let span = start.to(inner.span);
            return Ok(Expr {
                kind: ExprKind::Negate(Box::new(inner)),
                span,
            });
        }
        self.atom()
    }
}
