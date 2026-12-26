use super::{Parsed, Parser};
use crate::ast::{Expr, ExprKind, Op, Path, RecordItem};
use crate::lexer::{Span, TokenKind};

pub(super) const CMP_FLOOR: u8 = 6;
pub(super) const TALL: usize = 1000;

#[inline]
pub(super) const fn is_cmp(op: Op) -> bool {
    matches!(
        op,
        Op::Equal | Op::Differ | Op::Less | Op::AtMost | Op::More | Op::AtLeast
    )
}

#[inline]
pub(super) fn mark_binary(mark: &str) -> Option<(Op, u8)> {
    match mark {
        "==" => Some((Op::Equal, 6)),
        "!=" => Some((Op::Differ, 6)),
        "<" => Some((Op::Less, 6)),
        "<=" => Some((Op::AtMost, 6)),
        ">" => Some((Op::More, 6)),
        ">=" => Some((Op::AtLeast, 6)),
        "+" => Some((Op::Add, 8)),
        "-" => Some((Op::Sub, 8)),
        "*" => Some((Op::Mul, 10)),
        "/" => Some((Op::Div, 10)),
        "^" => Some((Op::Power, 14)),
        _ => None,
    }
}

pub(super) fn record_from_items(of: Option<crate::ast::Name>, items: Vec<RecordItem>) -> ExprKind {
    if items
        .iter()
        .any(|item| matches!(item, RecordItem::Spread(_)))
    {
        ExprKind::Spread { of, items }
    } else {
        let mut fields = Vec::with_capacity(items.len());
        for item in items {
            if let RecordItem::Field(field) = item {
                fields.push(field);
            }
        }
        ExprKind::Record { of, fields }
    }
}

impl Parser<'_> {
    #[inline]
    fn peek_binary(&mut self) -> Option<(Op, u8)> {
        self.settle();
        let token = self.tokens.get(self.at)?;
        match &token.kind {
            TokenKind::Mark(mark) => mark_binary(mark),
            TokenKind::Word(_) => match self.word_str(self.at) {
                "and" => Some((Op::And, 4)),
                "or" => Some((Op::Or, 2)),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn parse_cmp_chain(
        &mut self,
        first_left: Expr,
        first_op: Op,
        mut tall: usize,
    ) -> Parsed<(Expr, usize)> {
        self.bump();
        self.lines();
        let first_right = self.binary(CMP_FLOOR)?;
        let first_span = first_left.span.to(first_right.span);
        tall = tall.max(self.tall) + 1;
        if tall > TALL {
            return self.fail(
                first_right.span,
                format!("this value has more than {TALL} steps in one line of sums"),
                "give part of it a name on its own line, and use that name here",
            );
        }
        let Some((following, _)) = self.peek_binary() else {
            return Ok((
                Expr {
                    kind: ExprKind::Binary(first_op, Box::new(first_left), Box::new(first_right)),
                    span: first_span,
                },
                tall,
            ));
        };
        if !is_cmp(following) {
            return Ok((
                Expr {
                    kind: ExprKind::Binary(first_op, Box::new(first_left), Box::new(first_right)),
                    span: first_span,
                },
                tall,
            ));
        }
        let mut acc = Expr {
            kind: ExprKind::Binary(
                first_op,
                Box::new(first_left),
                Box::new(first_right.clone()),
            ),
            span: first_span,
        };
        let mut cur = first_right;
        let mut next_op = following;
        loop {
            self.bump();
            self.lines();
            let right = self.binary(CMP_FLOOR)?;
            let pair_span = cur.span.to(right.span);
            tall = tall.max(self.tall) + 1;
            if tall > TALL {
                return self.fail(
                    right.span,
                    format!("this value has more than {TALL} steps in one line of sums"),
                    "give part of it a name on its own line, and use that name here",
                );
            }
            let more = match self.peek_binary() {
                Some((op2, _)) if is_cmp(op2) => Some(op2),
                _ => None,
            };
            let pair = if more.is_some() {
                let node = Expr {
                    kind: ExprKind::Binary(next_op, Box::new(cur), Box::new(right.clone())),
                    span: pair_span,
                };
                cur = right;
                node
            } else {
                let node = Expr {
                    kind: ExprKind::Binary(next_op, Box::new(cur), Box::new(right)),
                    span: pair_span,
                };
                let span = acc.span.to(node.span);
                return Ok((
                    Expr {
                        kind: ExprKind::Binary(Op::And, Box::new(acc), Box::new(node)),
                        span,
                    },
                    tall,
                ));
            };
            let span = acc.span.to(pair.span);
            acc = Expr {
                kind: ExprKind::Binary(Op::And, Box::new(acc), Box::new(pair)),
                span,
            };
            if let Some(op2) = more {
                next_op = op2;
            }
        }
    }

    pub(super) fn atom_word(&mut self, start: Span) -> Parsed<Expr> {
        let word = self.word_str(self.at);
        match word {
            "true" => {
                self.bump();
                return Ok(Expr {
                    kind: ExprKind::Flag(true),
                    span: start,
                });
            }
            "false" => {
                self.bump();
                return Ok(Expr {
                    kind: ExprKind::Flag(false),
                    span: start,
                });
            }
            "none" => {
                self.bump();
                return Ok(Expr {
                    kind: ExprKind::None,
                    span: start,
                });
            }
            "match" if self.is_match_expr() => {
                self.bump();
                return self.parse_match(start);
            }
            "if" if self.is_if_expr() => {
                return self.parse_if_expr();
            }
            "thread"
                if matches!(
                    self.tokens.get(self.at + 1).map(|t| &t.kind),
                    Some(TokenKind::Mark("("))
                ) =>
            {
                let of = self.name("thread")?;
                self.bump();
                let args = if let Some(arg) = self.try_thread_arg() {
                    self.need(")", "close `thread(...)` with `)`")?;
                    vec![arg]
                } else {
                    self.list(")")?
                };
                return Ok(Expr {
                    kind: ExprKind::Call { name: of, args },
                    span: start.to(self.last()),
                });
            }
            other
                if other.as_bytes().first() == Some(&b'M')
                    && crate::parse::more::is_thread_stem(other) =>
            {
                let first = self.name("a thread size")?;
                if let Some(thread_expr) = self.try_thread_literal(&first) {
                    return Ok(thread_expr);
                }
                let mut names = vec![first];
                while self.eat(".") {
                    names.push(self.name("a name after the dot")?);
                }
                let path = Path {
                    names,
                    span: start.to(self.last()),
                };
                return self.finish_path_atom(path, start);
            }
            _ => {}
        }
        let Some((text, first_span)) = self.take_word() else {
            return Err(super::Stop);
        };
        let first = crate::ast::Name {
            text,
            span: first_span,
        };
        if self.nest == 0 {
            match self.tokens.get(self.at).map(|t| &t.kind) {
                Some(TokenKind::Mark("(")) => {
                    self.bump();
                    let args = self.list(")")?;
                    return Ok(Expr {
                        kind: ExprKind::Call { name: first, args },
                        span: start.to(self.last()),
                    });
                }
                Some(TokenKind::Mark("{")) if !self.no_struct => {
                    self.bump();
                    let (_, items) = self.record_items()?;
                    return Ok(Expr {
                        kind: record_from_items(Some(first), items),
                        span: start.to(self.last()),
                    });
                }
                Some(TokenKind::Mark(".")) => {
                    let mut names = vec![first];
                    while self.eat(".") {
                        names.push(self.name("a name after the dot")?);
                    }
                    let span = start.to(self.last());
                    return Ok(Expr {
                        kind: ExprKind::Path(Path { names, span }),
                        span,
                    });
                }
                _ => {
                    let span = first.span;
                    return Ok(Expr {
                        kind: ExprKind::Path(Path {
                            names: vec![first],
                            span,
                        }),
                        span,
                    });
                }
            }
        }
        let mut names = vec![first];
        while self.eat(".") {
            names.push(self.name("a name after the dot")?);
        }
        let path = Path {
            names,
            span: start.to(self.last()),
        };
        self.finish_path_atom(path, start)
    }

    #[inline]
    fn finish_path_atom(&mut self, mut path: Path, start: Span) -> Parsed<Expr> {
        if path.names.len() == 1 {
            if self.eat("(") {
                let Some(of) = path.names.pop() else {
                    return Err(super::Stop);
                };
                let args = self.list(")")?;
                return Ok(Expr {
                    kind: ExprKind::Call { name: of, args },
                    span: start.to(self.last()),
                });
            }
            if !self.no_struct && self.eat("{") {
                let Some(of) = path.names.pop() else {
                    return Err(super::Stop);
                };
                let (_, items) = self.record_items()?;
                let kind = record_from_items(Some(of), items);
                return Ok(Expr {
                    kind,
                    span: start.to(self.last()),
                });
            }
        }
        let span = path.span;
        Ok(Expr {
            kind: ExprKind::Path(path),
            span,
        })
    }
}
