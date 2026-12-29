use super::{Parsed, Parser};
use crate::ast::{Expr, ExprKind, Name, Op, RecordItem};
use crate::lexer::{Span, TokenKind};
use crate::operator::BINARY;

const PREFIX: u8 = 12;
const NOT: u8 = 4;
const CMP_FLOOR: u8 = 6;
const RANGE_FLOOR: u8 = 7;
const ADD_FLOOR: u8 = 8;
const TOL_FLOOR: u8 = 11;
const DEEP: usize = 100;
const TALL: usize = 1000;

fn is_cmp(op: Op) -> bool {
    matches!(
        op,
        Op::Equal | Op::Differ | Op::Less | Op::AtMost | Op::More | Op::AtLeast
    )
}

fn record_from_items(of: Option<crate::ast::Name>, items: Vec<RecordItem>) -> ExprKind {
    if items
        .iter()
        .any(|item| matches!(item, RecordItem::Spread(_)))
    {
        ExprKind::Spread { of, items }
    } else {
        let fields = items
            .into_iter()
            .filter_map(|item| match item {
                RecordItem::Field(field) => Some(field),
                RecordItem::Spread(_) => None,
            })
            .collect();
        ExprKind::Record { of, fields }
    }
}

impl Parser<'_> {
    pub(super) fn expr(&mut self) -> Parsed<Expr> {
        let body = self.binary(0)?;
        self.parse_where_tail(body)
    }

    fn operator(&mut self) -> Option<(Op, u8)> {
        let text = match self.peek() {
            TokenKind::Mark(mark) => *mark,
            TokenKind::Word(word) if word == "and" => "and",
            TokenKind::Word(word) if word == "or" => "or",
            _ => return None,
        };
        BINARY
            .iter()
            .find(|(known, ..)| *known == text)
            .map(|(_, op, power)| (*op, *power * 2))
    }

    fn chain(&mut self, floor: u8) -> Parsed<Expr> {
        let mut left = self.prefix()?;
        let mut tall = self.tall;
        loop {
            if let Some(asym) = self.try_asym_tol(left.clone()) {
                left = asym;
                tall += 1;
                continue;
            }
            if floor < TOL_FLOOR && self.eat("+-") {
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
            if floor < RANGE_FLOOR && self.eat("@") {
                left = if let TokenKind::FitPair(spec) = self.peek().clone() {
                    let fit_span = self.span();
                    self.step();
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
            if floor < RANGE_FLOOR && matches!(self.peek(), TokenKind::Word(w) if w == "as") {
                self.step();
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
            if floor < RANGE_FLOOR && self.eat("|>") {
                self.lines();
                left = self.parse_pipe_rhs(left)?;
                tall += 1;
                continue;
            }
            if floor < RANGE_FLOOR && self.is("??") {
                self.step();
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
            if floor < RANGE_FLOOR && (self.is("..") || self.is("..=")) {
                let inclusive = self.eat("..=");
                if !inclusive {
                    self.step();
                }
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
            if floor < CMP_FLOOR && (self.word("within") || self.word("in")) {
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
            if floor < CMP_FLOOR && self.is("~=") {
                let op_span = self.span();
                self.step();
                left = self.parse_approx_tail(left, op_span)?;
                tall += 1;
                continue;
            }
            let Some((op, power)) = self.operator() else {
                break;
            };
            if power <= floor {
                break;
            }
            if is_cmp(op) && floor < CMP_FLOOR {
                let mut cur = left;
                let mut next_op = op;
                let mut parts: Vec<Expr> = Vec::new();
                loop {
                    self.step();
                    self.lines();
                    let right = self.binary(CMP_FLOOR)?;
                    let pair_span = cur.span.to(right.span);
                    parts.push(Expr {
                        kind: ExprKind::Binary(next_op, Box::new(cur), Box::new(right.clone())),
                        span: pair_span,
                    });
                    tall = tall.max(self.tall) + 1;
                    if tall > TALL {
                        return self.fail(
                            right.span,
                            format!("this value has more than {TALL} steps in one line of sums"),
                            "give part of it a name on its own line, and use that name here",
                        );
                    }
                    cur = right;
                    match self.operator() {
                        Some((following, _)) if is_cmp(following) => next_op = following,
                        _ => break,
                    }
                }
                left = parts
                    .into_iter()
                    .reduce(|acc, item| {
                        let span = acc.span.to(item.span);
                        Expr {
                            kind: ExprKind::Binary(Op::And, Box::new(acc), Box::new(item)),
                            span,
                        }
                    })
                    .unwrap_or(cur);
                continue;
            }
            self.step();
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
        self.tall = tall;
        Ok(left)
    }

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

    fn prefix(&mut self) -> Parsed<Expr> {
        let start = self.span();
        if self.eat("\u{00d8}") {
            let inner = self.binary(PREFIX)?;
            return Ok(inner);
        }
        if self.eat("@") {
            return self.parse_anchor(start);
        }
        if self.eat("-") {
            let inner = self.binary(PREFIX)?;
            let span = start.to(inner.span);
            return Ok(Expr {
                kind: ExprKind::Negate(Box::new(inner)),
                span,
            });
        }
        if self.word("not") {
            let inner = self.binary(NOT)?;
            let span = start.to(inner.span);
            return Ok(Expr {
                kind: ExprKind::Not(Box::new(inner)),
                span,
            });
        }
        if self.eat("..=") {
            let end = self.binary(ADD_FLOOR)?;
            let span = start.to(end.span);
            return Ok(Expr {
                kind: ExprKind::Range {
                    start: None,
                    end: Some(Box::new(end)),
                    inclusive: true,
                },
                span,
            });
        }
        if self.eat("..") {
            let end = self.binary(ADD_FLOOR)?;
            let span = start.to(end.span);
            return Ok(Expr {
                kind: ExprKind::Range {
                    start: None,
                    end: Some(Box::new(end)),
                    inclusive: false,
                },
                span,
            });
        }
        self.atom()
    }

    pub(super) fn atom(&mut self) -> Parsed<Expr> {
        let start = self.span();
        let done = |kind, span: Span| Ok(Expr { kind, span });
        self.tall = 0;
        if self.is_match_expr() {
            self.step();
            return self.parse_match(start);
        }
        if self.is_if_expr() {
            return self.parse_if_expr();
        }
        match self.peek().clone() {
            TokenKind::Percent(value) => {
                self.step();
                done(
                    ExprKind::Number {
                        value: value / 100.0,
                        unit: None,
                        fit: None,
                    },
                    start,
                )
            }
            TokenKind::Scale {
                num,
                num_span,
                denom,
                denom_span,
            } => {
                self.step();
                self.finish_scale(num, num_span, denom, denom_span)
            }
            TokenKind::Number { value, unit, fit } => {
                self.step();
                if let Some(u) = &unit
                    && u.name == "in"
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
                done(ExprKind::Number { value, unit, fit }, start)
            }
            TokenKind::Text(text) => {
                self.step();
                if self.source.text.get(start.start..start.start + 3) == Some("\"\"\"") {
                    done(ExprKind::Text(text), start)
                } else {
                    self.parse_interp(&text, start)
                }
            }
            TokenKind::Word(word) if word == "true" || word == "false" => {
                let flag = word == "true";
                self.step();
                done(ExprKind::Flag(flag), start)
            }
            TokenKind::Word(word) if word == "none" => {
                self.step();
                done(ExprKind::None, start)
            }
            TokenKind::Mark("?") => {
                self.step();
                self.parse_hole(start)
            }
            TokenKind::Word(_) => {
                if let TokenKind::Word(word) = self.peek().clone()
                    && word == "thread"
                    && matches!(
                        self.tokens.get(self.at + 1).map(|t| &t.kind),
                        Some(TokenKind::Mark("("))
                    )
                {
                    let of = self.name("thread")?;
                    self.step();
                    let args = if let Some(arg) = self.try_thread_arg() {
                        self.need(")", "close `thread(...)` with `)`")?;
                        vec![arg]
                    } else {
                        self.list(")")?
                    };
                    return done(ExprKind::Call { name: of, args }, start.to(self.last()));
                }
                if let TokenKind::Word(word) = self.peek().clone()
                    && crate::parse::more::is_thread_stem(&word)
                {
                    let first = self.name("a thread size")?;
                    if let Some(thread_expr) = self.try_thread_literal(&first) {
                        return Ok(thread_expr);
                    }
                }
                let path = self.path()?;
                if let [name] = path.names.as_slice() {
                    let of = name.clone();
                    if self.eat("(") {
                        let args = self.list(")")?;
                        return done(ExprKind::Call { name: of, args }, start.to(self.last()));
                    }
                    if !self.no_struct && self.eat("{") {
                        let (_, items) = self.record_items()?;
                        let kind = record_from_items(Some(of), items);
                        return done(kind, start.to(self.last()));
                    }
                }
                let span = path.span;
                done(ExprKind::Path(path), span)
            }
            TokenKind::Mark("{") => {
                self.step();
                let (has_spread, items) = self.record_items()?;
                if !has_spread {
                    let fields: Vec<_> = items
                        .iter()
                        .filter_map(|item| match item {
                            RecordItem::Field(field) => Some(field.clone()),
                            RecordItem::Spread(_) => None,
                        })
                        .collect();
                    self.bare(&fields);
                }
                done(record_from_items(None, items), start.to(self.last()))
            }
            TokenKind::Mark("[") => {
                self.step();
                self.nest += 1;
                if self.eat("]") {
                    self.nest -= 1;
                    let items = self.try_broadcast_unit(Vec::new())?;
                    return done(ExprKind::List(items), start.to(self.last()));
                }
                let first = self.expr()?;
                if self.word("for") {
                    let comp = self.parse_comp_tail(first, start)?;
                    self.nest -= 1;
                    return Ok(comp);
                }
                let mut items = vec![first];
                let mut tall = self.tall;
                while self.eat(",") {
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
                done(ExprKind::List(items), start.to(self.last()))
            }
            TokenKind::Mark("(") => {
                self.step();
                self.nest += 1;
                let inner = self.expr()?;
                self.need(")", "close the bracket")?;
                self.nest -= 1;
                done(inner.kind, start.to(self.last()))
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

    pub(super) fn list(&mut self, close: &str) -> Parsed<Vec<Expr>> {
        self.nest += 1;
        let mut items = Vec::new();
        let mut tall = 0;
        while !self.is(close) {
            items.push(self.expr()?);
            tall = tall.max(self.tall);
            if !self.eat(",") {
                break;
            }
        }
        self.need(close, "separate the items with commas")?;
        self.nest -= 1;
        self.tall = tall + 1;
        Ok(items)
    }
}
