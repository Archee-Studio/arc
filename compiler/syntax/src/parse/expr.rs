use super::pratt::{CMP_FLOOR, TALL, is_cmp, mark_binary, record_from_items};
use super::{Parsed, Parser};
use crate::ast::{Expr, ExprKind, Name, Op};
use crate::lexer::TokenKind;

const PREFIX: u8 = 12;
const NOT: u8 = 4;
const RANGE_FLOOR: u8 = 7;
const ADD_FLOOR: u8 = 8;
const TOL_FLOOR: u8 = 11;
const DEEP: usize = 100;

impl Parser<'_> {
    #[inline]
    pub(super) fn expr(&mut self) -> Parsed<Expr> {
        let body = self.binary(0)?;
        self.parse_where_tail(body)
    }

    fn chain(&mut self, floor: u8) -> Parsed<Expr> {
        let mut left = self.prefix()?;
        let mut tall = self.tall;
        loop {
            self.settle();
            let Some(token) = self.tokens.get(self.at) else {
                break;
            };
            match &token.kind {
                TokenKind::AsymTol { .. } => {
                    left = self.build_asym_tol(left);
                    tall += 1;
                }
                TokenKind::Mark(mark) => {
                    let mark = *mark;
                    if floor < TOL_FLOOR && mark == "+-" {
                        self.bump();
                        self.lines();
                        let tol = self.binary(TOL_FLOOR)?;
                        let span = left.span.to(tol.span);
                        left = Expr {
                            kind: ExprKind::Tolerance {
                                nominal: Box::new(left),
                                upper: Box::new(tol.clone()),
                                lower: Box::new(tol),
                                symmetric: true,
                            },
                            span,
                        };
                        tall += 1;
                        continue;
                    }
                    if floor < RANGE_FLOOR {
                        match mark {
                            "@" => {
                                self.bump();
                                left = if let Some((spec, fit_span)) = self.take_fit_pair() {
                                    let span = left.span.to(fit_span);
                                    Expr {
                                        kind: ExprKind::Call {
                                            name: Name {
                                                text: "fit".to_owned(),
                                                span: fit_span,
                                            },
                                            args: vec![
                                                left,
                                                Expr {
                                                    kind: ExprKind::Text(spec),
                                                    span: fit_span,
                                                },
                                            ],
                                        },
                                        span,
                                    }
                                } else {
                                    self.parse_fit_suffix(left)?
                                };
                                tall += 1;
                                continue;
                            }
                            "|>" => {
                                self.bump();
                                self.lines();
                                left = self.parse_pipe_rhs(left)?;
                                tall += 1;
                                continue;
                            }
                            "??" => {
                                self.bump();
                                self.lines();
                                let right = self.binary(CMP_FLOOR)?;
                                let span = left.span.to(right.span);
                                left = Expr {
                                    kind: ExprKind::Coalesce(Box::new(left), Box::new(right)),
                                    span,
                                };
                                tall += 1;
                                continue;
                            }
                            ".." | "..=" => {
                                let inclusive = mark == "..=";
                                self.bump();
                                let right = self.binary(RANGE_FLOOR)?;
                                let start = Self::propagate_range_unit(left, &right);
                                let span = start.span.to(right.span);
                                left = Expr {
                                    kind: ExprKind::Range {
                                        start: Some(Box::new(start)),
                                        end: Some(Box::new(right)),
                                        inclusive,
                                    },
                                    span,
                                };
                                tall += 1;
                                continue;
                            }
                            _ => {}
                        }
                    }
                    if floor < CMP_FLOOR && mark == "~=" {
                        let op_span = token.span;
                        self.bump();
                        left = self.parse_approx_tail(left, op_span)?;
                        tall += 1;
                        continue;
                    }
                    let Some((op, power)) = mark_binary(mark) else {
                        break;
                    };
                    if power <= floor {
                        break;
                    }
                    if is_cmp(op) && floor < CMP_FLOOR {
                        let (next_left, next_tall) = self.parse_cmp_chain(left, op, tall)?;
                        left = next_left;
                        tall = next_tall;
                        continue;
                    }
                    self.bump();
                    self.lines();
                    let right = self.binary(op.right_floor(power))?;
                    let span = left.span.to(right.span);
                    tall = tall.max(self.tall) + 1;
                    if tall > TALL {
                        return self.fail(
                            right.span,
                            format!("this value has more than {TALL} steps in one line of sums"),
                            "give part of it a name on its own line, and use that name here",
                        );
                    }
                    left = Expr {
                        kind: ExprKind::Binary(op, Box::new(left), Box::new(right)),
                        span,
                    };
                }
                TokenKind::Word(_) => {
                    let word = self.word_str(self.at);
                    let (op, power) = match word {
                        "as" if floor < RANGE_FLOOR => {
                            self.bump();
                            let target = self.parse_unit_name()?;
                            let span = left.span.to(self.last());
                            left = Expr {
                                kind: ExprKind::Convert {
                                    value: Box::new(left),
                                    unit: target,
                                },
                                span,
                            };
                            tall += 1;
                            continue;
                        }
                        "within" | "in" if floor < CMP_FLOOR => {
                            self.bump();
                            let target = self.binary(CMP_FLOOR)?;
                            let span = left.span.to(target.span);
                            left = Expr {
                                kind: ExprKind::In {
                                    value: Box::new(left),
                                    target: Box::new(target),
                                },
                                span,
                            };
                            tall += 1;
                            continue;
                        }
                        "and" => (Op::And, 4),
                        "or" => (Op::Or, 2),
                        _ => break,
                    };
                    if power <= floor {
                        break;
                    }
                    self.bump();
                    self.lines();
                    let right = self.binary(op.right_floor(power))?;
                    let span = left.span.to(right.span);
                    tall = tall.max(self.tall) + 1;
                    if tall > TALL {
                        return self.fail(
                            right.span,
                            format!("this value has more than {TALL} steps in one line of sums"),
                            "give part of it a name on its own line, and use that name here",
                        );
                    }
                    left = Expr {
                        kind: ExprKind::Binary(op, Box::new(left), Box::new(right)),
                        span,
                    };
                }
                _ => break,
            }
        }
        self.tall = tall;
        Ok(left)
    }

    #[inline]
    pub(super) fn binary(&mut self, floor: u8) -> Parsed<Expr> {
        if self.deep >= DEEP {
            let span = self.span();
            return self.fail(
                span,
                format!("this is nested more than {DEEP} deep"),
                "give an inner part a name on its own line, and use that name here",
            );
        }
        self.deep += 1;
        let read = self.chain(floor);
        self.deep -= 1;
        read
    }

    #[inline]
    fn prefix(&mut self) -> Parsed<Expr> {
        self.settle();
        let Some(token) = self.tokens.get(self.at) else {
            return self.atom();
        };
        let start = token.span;
        match &token.kind {
            TokenKind::Mark("\u{00d8}") => {
                self.bump();
                self.binary(PREFIX)
            }
            TokenKind::Mark("@") => {
                self.bump();
                self.parse_anchor(start)
            }
            TokenKind::Mark("-") => {
                self.bump();
                let inner = self.binary(PREFIX)?;
                let span = start.to(inner.span);
                Ok(Expr {
                    kind: ExprKind::Negate(Box::new(inner)),
                    span,
                })
            }
            TokenKind::Mark("..=") => {
                self.bump();
                let end = self.binary(ADD_FLOOR)?;
                let span = start.to(end.span);
                Ok(Expr {
                    kind: ExprKind::Range {
                        start: None,
                        end: Some(Box::new(end)),
                        inclusive: true,
                    },
                    span,
                })
            }
            TokenKind::Mark("..") => {
                self.bump();
                let end = self.binary(ADD_FLOOR)?;
                let span = start.to(end.span);
                Ok(Expr {
                    kind: ExprKind::Range {
                        start: None,
                        end: Some(Box::new(end)),
                        inclusive: false,
                    },
                    span,
                })
            }
            TokenKind::Word(_) if self.word_str(self.at) == "not" => {
                self.bump();
                let inner = self.binary(NOT)?;
                let span = start.to(inner.span);
                Ok(Expr {
                    kind: ExprKind::Not(Box::new(inner)),
                    span,
                })
            }
            _ => self.atom(),
        }
    }

    pub(super) fn atom(&mut self) -> Parsed<Expr> {
        let start = self.span();
        self.tall = 0;
        let Some(token) = self.tokens.get(self.at) else {
            let found = self.found();
            return self.fail(
                start,
                format!("expected a value, found {found}"),
                "write a number with its unit, a \"text\", a name, a list or a part",
            );
        };
        match &token.kind {
            TokenKind::Percent(value) => {
                let value = *value;
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Number {
                        value: value / 100.0,
                        unit: None,
                        fit: None,
                    },
                    span: start,
                })
            }
            TokenKind::Scale {
                num,
                num_span,
                denom,
                denom_span,
            } => {
                let (num, num_span, denom, denom_span) = (*num, *num_span, *denom, *denom_span);
                self.bump();
                self.finish_scale(num, num_span, denom, denom_span)
            }
            TokenKind::Number { .. } => {
                let Some((value, unit, fit, _)) = self.take_number() else {
                    return Err(super::Stop);
                };
                if unit.as_ref().is_some_and(|u| u.name == "in")
                    && fit.is_none()
                    && self.next_is_in_rhs()
                {
                    let num = Expr {
                        kind: ExprKind::Number {
                            value,
                            unit: None,
                            fit: None,
                        },
                        span: start,
                    };
                    let target = self.binary(CMP_FLOOR)?;
                    let span = num.span.to(target.span);
                    return Ok(Expr {
                        kind: ExprKind::In {
                            value: Box::new(num),
                            target: Box::new(target),
                        },
                        span,
                    });
                }
                Ok(Expr {
                    kind: ExprKind::Number { value, unit, fit },
                    span: start,
                })
            }
            TokenKind::Text(_) => {
                let Some((text, _)) = self.take_text() else {
                    return Err(super::Stop);
                };
                if self.source.text.get(start.start..start.start + 3) == Some("\"\"\"") {
                    Ok(Expr {
                        kind: ExprKind::Text(text),
                        span: start,
                    })
                } else {
                    self.parse_interp(text, start)
                }
            }
            TokenKind::Mark("?") => {
                self.bump();
                self.parse_hole(start)
            }
            TokenKind::Word(_) => self.atom_word(start),
            TokenKind::Mark("{") => {
                self.bump();
                let (has_spread, items) = self.record_items()?;
                if !has_spread {
                    self.bare_items(&items);
                }
                Ok(Expr {
                    kind: record_from_items(None, items),
                    span: start.to(self.last()),
                })
            }
            TokenKind::Mark("[") => {
                self.bump();
                self.nest += 1;
                if self.eat("]") {
                    self.nest -= 1;
                    let items = self.try_broadcast_unit(Vec::new())?;
                    return Ok(Expr {
                        kind: ExprKind::List(items),
                        span: start.to(self.last()),
                    });
                }
                let first = self.expr()?;
                if self.word("for") {
                    let comp = self.parse_comp_tail(first, start)?;
                    self.nest -= 1;
                    return Ok(comp);
                }
                let mut items = vec![first];
                let mut tall = self.tall;
                while self.item_break() {
                    if self.is("]") {
                        break;
                    }
                    items.push(self.expr()?);
                    tall = tall.max(self.tall);
                }
                self.need("]", "separate the items with commas")?;
                self.nest -= 1;
                self.tall = tall + 1;
                let items = self.try_broadcast_unit(items)?;
                Ok(Expr {
                    kind: ExprKind::List(items),
                    span: start.to(self.last()),
                })
            }
            TokenKind::Mark("(") => {
                self.bump();
                self.nest += 1;
                let inner = self.expr()?;
                self.need(")", "close the bracket")?;
                self.nest -= 1;
                Ok(Expr {
                    kind: inner.kind,
                    span: start.to(self.last()),
                })
            }
            _ => {
                let found = self.found();
                self.fail(
                    start,
                    format!("expected a value, found {found}"),
                    "write a number with its unit, a \"text\", a name, a list or a part",
                )
            }
        }
    }

    fn item_break(&mut self) -> bool {
        let newline = |at: Option<usize>| {
            at.and_then(|at| self.tokens.get(at))
                .is_some_and(|token| token.kind == TokenKind::Newline)
        };
        let line_ended = newline(Some(self.at)) || newline(self.at.checked_sub(1));
        if self.eat(",") {
            return true;
        }
        line_ended
            && !matches!(
                self.peek(),
                TokenKind::End | TokenKind::Mark("}" | ")" | "]")
            )
    }

    pub(super) fn list(&mut self, close: &str) -> Parsed<Vec<Expr>> {
        self.nest += 1;
        let mut items = Vec::new();
        let mut tall = 0;
        if !self.is(close) {
            loop {
                items.push(self.expr()?);
                tall = tall.max(self.tall);
                if !self.item_break() || self.is(close) {
                    break;
                }
            }
        }
        self.need(close, "separate the items with commas")?;
        self.nest -= 1;
        self.tall = tall + 1;
        Ok(items)
    }
}
