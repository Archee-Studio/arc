use super::{Parsed, Parser};
use crate::ast::{CompClause, Expr, ExprKind, Name, Op};
use crate::lexer::{Span, TokenKind};
use crate::unit::{Unit, unit};

#[inline]
pub(crate) fn is_non_unit_keyword(word: &str) -> bool {
    matches!(
        word,
        "and"
            | "or"
            | "not"
            | "as"
            | "in"
            | "within"
            | "if"
            | "else"
            | "for"
            | "match"
            | "where"
            | "with"
            | "let"
            | "join"
            | "stack"
            | "check"
            | "when"
            | "cut"
            | "part"
            | "use"
            | "type"
            | "export"
            | "default"
            | "rule"
            | "change"
            | "need"
            | "test"
            | "from"
            | "on"
            | "given"
            | "measured"
            | "assumed"
            | "arc"
    )
}

impl Parser<'_> {
    pub(super) fn parse_comp_tail(&mut self, body: Expr, start: Span) -> Parsed<Expr> {
        let mut clauses = Vec::new();
        loop {
            let name = self.name("a loop variable name")?;
            if !self.word("in") {
                let span = self.span();
                return self.fail(
                    span,
                    "expected `in` after loop variable",
                    "write `[expr for x in 0..6]`",
                );
            }
            let iter = self.expr()?;
            let mut guards = Vec::new();
            while self.word("if") {
                guards.push(self.expr()?);
            }
            clauses.push(CompClause { name, iter, guards });
            if !self.word("for") {
                break;
            }
        }
        self.need("]", "close the list comprehension with `]`")?;
        Ok(Expr {
            kind: ExprKind::Comp {
                body: Box::new(body),
                clauses,
            },
            span: start.to(self.last()),
        })
    }

    pub(super) fn try_broadcast_unit(&mut self, items: Vec<Expr>) -> Parsed<Vec<Expr>> {
        self.settle();
        let word = self.word_str(self.at);
        if word.is_empty() {
            return Ok(items);
        }
        if word == "in" {
            if self.next_starts_expr() {
                return Ok(items);
            }
        } else if is_non_unit_keyword(word) {
            return Ok(items);
        }
        let Some(u) = unit(word) else {
            return Ok(items);
        };
        let u_span = self.span();
        self.bump();
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            out.push(self.apply_unit(item, &u, u_span)?);
        }
        Ok(out)
    }

    fn next_starts_expr(&self) -> bool {
        matches!(
            self.tokens.get(self.at + 1).map(|t| &t.kind),
            Some(
                TokenKind::Number { .. }
                    | TokenKind::Text(_)
                    | TokenKind::Word(_)
                    | TokenKind::Mark("[" | "(" | "{" | ".." | "..=" | "-")
            )
        )
    }

    fn apply_unit(&mut self, expr: Expr, u: &Unit, u_span: Span) -> Parsed<Expr> {
        let span = expr.span;
        match expr.kind {
            ExprKind::Number {
                value,
                unit: None,
                fit,
            } => Ok(Expr {
                kind: ExprKind::Number {
                    value,
                    unit: Some(u.clone()),
                    fit,
                },
                span: span.to(u_span),
            }),
            ExprKind::Number {
                unit: Some(existing),
                ..
            } => self.fail(
                span,
                format!(
                    "cannot apply unit `{}` to a number that already has unit `{}`",
                    u.name, existing.name
                ),
                "remove one of the units",
            ),
            ExprKind::Negate(inner) => {
                let updated = self.apply_unit(*inner, u, u_span)?;
                Ok(Expr {
                    kind: ExprKind::Negate(Box::new(updated)),
                    span: span.to(u_span),
                })
            }
            ExprKind::List(sub) => {
                let mut out = Vec::with_capacity(sub.len());
                for item in sub {
                    out.push(self.apply_unit(item, u, u_span)?);
                }
                Ok(Expr {
                    kind: ExprKind::List(out),
                    span: span.to(u_span),
                })
            }
            _ => self.fail(
                span,
                format!(
                    "cannot broadcast unit `{}` onto a non-literal expression",
                    u.name
                ),
                format!(
                    "attach `{}` to each numeric element (e.g. `[x, 10 {}]`)",
                    u.name, u.name
                ),
            ),
        }
    }

    pub(super) fn propagate_range_unit(left: Expr, right: &Expr) -> Expr {
        let right_unit = match &right.kind {
            ExprKind::Number { unit: Some(u), .. } => Some(u),
            ExprKind::Negate(inner) => match &inner.kind {
                ExprKind::Number { unit: Some(u), .. } => Some(u),
                _ => None,
            },
            _ => None,
        };
        let Some(u) = right_unit else {
            return left;
        };
        match left.kind {
            ExprKind::Number {
                value,
                unit: None,
                fit,
            } => Expr {
                kind: ExprKind::Number {
                    value,
                    unit: Some(u.clone()),
                    fit,
                },
                span: left.span,
            },
            ExprKind::Negate(inner) => match inner.kind {
                ExprKind::Number {
                    value,
                    unit: None,
                    fit,
                } => Expr {
                    kind: ExprKind::Negate(Box::new(Expr {
                        kind: ExprKind::Number {
                            value,
                            unit: Some(u.clone()),
                            fit,
                        },
                        span: inner.span,
                    })),
                    span: left.span,
                },
                other => Expr {
                    kind: ExprKind::Negate(Box::new(Expr {
                        kind: other,
                        span: inner.span,
                    })),
                    span: left.span,
                },
            },
            other => Expr {
                kind: other,
                span: left.span,
            },
        }
    }

    pub(super) fn build_asym_tol(&mut self, nominal: Expr) -> Expr {
        let Some(((up_val, up_unit, up_span), (lo_val, lo_unit, lo_span), tok_span)) =
            self.take_asym_tol()
        else {
            return nominal;
        };
        let upper_expr = Expr {
            kind: ExprKind::Number {
                value: up_val,
                unit: up_unit,
                fit: None,
            },
            span: up_span,
        };
        let lower_expr = Expr {
            kind: ExprKind::Number {
                value: lo_val,
                unit: lo_unit,
                fit: None,
            },
            span: lo_span,
        };
        let span = nominal.span.to(tok_span);
        Expr {
            kind: ExprKind::Tolerance {
                nominal: Box::new(nominal),
                upper: Box::new(upper_expr),
                lower: Box::new(lower_expr),
                symmetric: false,
            },
            span,
        }
    }

    pub(super) fn parse_unit_name(&mut self) -> Parsed<Unit> {
        let start = self.span();
        let first = self.name("a unit such as deg, Nm, rpm or mm")?;
        let mut text = first.text;
        while let Some(mark) = match self.peek() {
            TokenKind::Mark(m @ ("/" | "*" | "^")) => Some(*m),
            _ => None,
        } {
            if self.last().end != self.span().start {
                break;
            }
            let saved = self.at;
            self.bump();
            let candidate = match self.peek() {
                TokenKind::Word(_) => {
                    let piece = self.word_str(self.at);
                    format!("{text}{mark}{piece}")
                }
                TokenKind::Number {
                    value, unit: None, ..
                } if mark == "^" && value.fract().abs() < 1e-12 => {
                    format!("{text}{mark}{value:.0}")
                }
                _ => {
                    self.at = saved;
                    break;
                }
            };
            if unit(&candidate).is_some() {
                text = candidate;
                self.bump();
            } else {
                self.at = saved;
                break;
            }
        }
        let span = start.to(self.last());
        unit(&text).ok_or_else(|| {
            self.reports.push(self.reporter.report(
                span,
                format!("unknown unit `{text}`"),
                "use a known unit such as mm, deg, Nm, rpm, MPa or kW",
            ));
            super::Stop
        })
    }

    pub(super) fn parse_pipe_rhs(&mut self, left: Expr) -> Parsed<Expr> {
        let name = self.name("a function name after `|>`")?;
        let mut args = vec![left];
        if self.eat("(") {
            let mut rest = self.list(")")?;
            args.append(&mut rest);
        }
        let span = args
            .first()
            .map_or(name.span, |first| first.span.to(self.last()));
        Ok(Expr {
            kind: ExprKind::Call { name, args },
            span,
        })
    }

    pub(super) fn next_is_in_rhs(&mut self) -> bool {
        match self.peek() {
            TokenKind::Mark("[" | "(" | ".." | "..=")
            | TokenKind::Number { .. }
            | TokenKind::Text(_) => true,
            TokenKind::Word(_) => !is_non_unit_keyword(self.word_str(self.at)),
            _ => false,
        }
    }

    pub(super) fn is_match_expr(&self) -> bool {
        self.word_str(self.at) == "match"
            && !matches!(
                self.tokens.get(self.at + 1).map(|t| &t.kind),
                Some(TokenKind::Mark(
                    "(" | "{" | "=" | "." | "," | ")" | "]" | "}"
                )) | Some(TokenKind::Newline | TokenKind::End)
                    | None
            )
    }

    pub(super) fn is_if_expr(&self) -> bool {
        let Some(first) = self.tokens.get(self.at) else {
            return false;
        };
        if self.word_str(self.at) != "if" {
            return false;
        }
        let Some(next) = self.tokens.get(self.at + 1) else {
            return false;
        };
        if !matches!(next.kind, TokenKind::Mark("(")) {
            return !matches!(
                next.kind,
                TokenKind::Mark("." | "," | "=" | ")" | "]" | "}" | ";")
                    | TokenKind::Newline
                    | TokenKind::End
            );
        }
        if first.span.end == next.span.start {
            return false;
        }
        let mut depth = 0_usize;
        let mut pos = self.at + 1;
        while let Some(tok) = self.tokens.get(pos) {
            match tok.kind {
                TokenKind::Mark("(") => depth += 1,
                TokenKind::Mark(")") => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        let mut after = pos + 1;
                        while matches!(
                            self.tokens.get(after).map(|t| &t.kind),
                            Some(TokenKind::Newline)
                        ) {
                            after += 1;
                        }
                        return matches!(
                            self.tokens.get(after).map(|t| &t.kind),
                            Some(TokenKind::Mark("{"))
                        );
                    }
                }
                TokenKind::End => return false,
                _ => {}
            }
            pos += 1;
        }
        false
    }

    pub(super) fn parse_if_expr(&mut self) -> Parsed<Expr> {
        let start = self.span();
        self.bump();
        let prev = self.no_struct;
        self.no_struct = true;
        let cond = self.expr();
        self.no_struct = prev;
        let cond = cond?;
        self.lines();
        self.need("{", "open the `if` branch with `{`")?;
        self.nest += 1;
        let then_expr = self.expr();
        self.nest -= 1;
        let then_expr = then_expr?;
        self.lines();
        self.need("}", "close the `if` branch with `}`")?;
        let after_then = self.at;
        self.lines();
        if !self.word("else") {
            self.at = after_then;
            let span = self.last();
            return self.fail(
                span,
                "expected `else` after `if` branch",
                "write `if cond { a } else { b }`",
            );
        }
        self.lines();
        let else_expr = if self.is_if_expr() {
            self.parse_if_expr()?
        } else {
            self.need("{", "open the `else` branch with `{`")?;
            self.nest += 1;
            let expr = self.expr();
            self.nest -= 1;
            let expr = expr?;
            self.lines();
            self.need("}", "close the `else` branch with `}`")?;
            expr
        };
        let span = start.to(self.last());
        Ok(Expr {
            kind: ExprKind::Call {
                name: Name {
                    text: "if".to_owned(),
                    span: start,
                },
                args: vec![cond, then_expr, else_expr],
            },
            span,
        })
    }

    pub(super) fn finish_scale(
        &mut self,
        value: f64,
        num_span: Span,
        denom: f64,
        denom_span: Span,
    ) -> Parsed<Expr> {
        if denom.abs() < 1e-300 {
            return self.fail(
                denom_span,
                "scale denominator cannot be zero",
                "write a non-zero ratio like `1:2`",
            );
        }
        let num = Expr {
            kind: ExprKind::Number {
                value,
                unit: None,
                fit: None,
            },
            span: num_span,
        };
        let den = Expr {
            kind: ExprKind::Number {
                value: denom,
                unit: None,
                fit: None,
            },
            span: denom_span,
        };
        Ok(Expr {
            kind: ExprKind::Binary(Op::Div, Box::new(num), Box::new(den)),
            span: num_span.to(denom_span),
        })
    }

    pub(super) fn parse_hole(&mut self, span: Span) -> Parsed<Expr> {
        if self.word("in") || self.word("from") {
            let domain = self.expr()?;
            let full = span.to(domain.span);
            return Ok(Expr {
                kind: ExprKind::HolePick {
                    domain: Box::new(domain),
                },
                span: full,
            });
        }
        Ok(Expr {
            kind: ExprKind::Hole,
            span,
        })
    }

    pub(super) fn parse_approx_tail(&mut self, left: Expr, op_span: Span) -> Parsed<Expr> {
        let right = self.binary(7)?;
        if !self.word("within") {
            let span = self.span();
            let at = if span.start == 0 && span.end == 0 {
                op_span
            } else {
                span
            };
            return self.fail(
                at,
                "expected `within` after `~=` comparison",
                "write `check a ~= b within 1%` or `check a ~= b within 0.5 mm`",
            );
        }
        let tol_start = self.span();
        let (tol, relative) = if let TokenKind::Percent(value) = *self.peek() {
            self.bump();
            (
                Expr {
                    kind: ExprKind::Number {
                        value: value / 100.0,
                        unit: None,
                        fit: None,
                    },
                    span: tol_start,
                },
                true,
            )
        } else {
            (self.binary(7)?, false)
        };
        let span = left.span.to(tol.span);
        Ok(Expr {
            kind: ExprKind::Approx {
                left: Box::new(left),
                right: Box::new(right),
                tol: Box::new(tol),
                relative,
            },
            span,
        })
    }
}
