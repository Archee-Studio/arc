use super::{Parsed, Parser};
use crate::ast::{Expr, ExprKind, Field, Member, Name, RecordItem, Refinement};
use crate::lexer::{Span, TokenKind};

fn is_iso_fit_word(text: &str) -> bool {
    let bytes = text.as_bytes();
    let split = bytes
        .iter()
        .position(|b| !b.is_ascii_alphabetic())
        .unwrap_or(bytes.len());
    if !(1..=2).contains(&split) || split == bytes.len() || bytes.len() - split > 2 {
        return false;
    }
    bytes
        .get(split..)
        .is_some_and(|rest| rest.iter().all(u8::is_ascii_digit))
}

pub(super) fn is_thread_stem(word: &str) -> bool {
    let Some(rest) = word.strip_prefix('M') else {
        return false;
    };
    let Some((d_part, p_part)) = rest.split_once('x') else {
        return false;
    };
    !d_part.is_empty()
        && !p_part.is_empty()
        && d_part.bytes().all(|b| b.is_ascii_digit())
        && p_part.bytes().all(|b| b.is_ascii_digit())
}

fn is_bare_metric_word(word: &str) -> bool {
    let Some(rest) = word.strip_prefix('M') else {
        return false;
    };
    !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
}

fn inject_cut_flag(expr: &mut Expr, cut_span: Span) -> Result<(), &'static str> {
    let flag_field = Field {
        name: Name {
            text: "cut".to_owned(),
            span: cut_span,
        },
        value: Expr {
            kind: ExprKind::Flag(true),
            span: cut_span,
        },
        origin: None,
    };
    match &mut expr.kind {
        ExprKind::Record {
            of: Some(_),
            fields,
        } => {
            if fields.iter().any(|f| f.name.text == "cut") {
                return Err("`cut` binding already sets `cut` inside the body");
            }
            fields.push(flag_field);
            Ok(())
        }
        ExprKind::Spread { of: Some(_), items } => {
            if items
                .iter()
                .any(|item| matches!(item, RecordItem::Field(f) if f.name.text == "cut"))
            {
                return Err("`cut` binding already sets `cut` inside the body");
            }
            items.push(RecordItem::Field(flag_field));
            Ok(())
        }
        _ => Err("`cut` requires a solid or part body such as `cylinder { ... }`"),
    }
}

impl Parser<'_> {
    pub(super) fn parse_refinement(&mut self) -> Parsed<Refinement> {
        let start = self.last();
        let name = self.name("a type name")?;
        self.need("=", "write `type Name = length where self > 0 mm`")?;
        let base = self.name("a base type such as length, angle or number")?;
        let pred = if self.word("where") {
            Some(self.expr()?)
        } else {
            None
        };
        let span = start.to(self.last());
        self.end()?;
        Ok(Refinement {
            name,
            base,
            pred,
            span,
        })
    }

    pub(super) fn parse_check_member(&mut self) -> Parsed<Member> {
        let label = if matches!(self.peek(), TokenKind::Word(_))
            && matches!(
                self.tokens.get(self.at + 1).map(|t| &t.kind),
                Some(TokenKind::Mark(":"))
            ) {
            let name = self.name("a check name")?;
            self.step();
            Some(name)
        } else {
            None
        };
        let test = self.compared()?;
        let say = if self.eat(",") {
            Some(self.text("the message")?)
        } else {
            None
        };
        Ok(Member::Check { label, test, say })
    }

    pub(super) fn is_cut_member(&self) -> bool {
        self.word_str(self.at) == "cut"
            && matches!(
                self.tokens.get(self.at + 1).map(|t| &t.kind),
                Some(TokenKind::Word(_))
            )
    }

    pub(super) fn parse_cut_member(&mut self) -> Parsed<Member> {
        let cut_span = self.span();
        self.step();
        let name = self.name("a name")?;
        self.need("=", "write `cut name = cylinder { ... }`")?;
        let mut value = self.value();
        let origin = self.origin()?;
        if let Err(msg) = inject_cut_flag(&mut value, cut_span) {
            return self.fail(
                value.span,
                msg,
                "write `cut bore = cylinder { d = 14 mm, length = 9 mm }`",
            );
        }
        Ok(Member::Set(Field {
            name,
            value,
            origin,
        }))
    }

    pub(super) fn parse_when_member(&mut self) -> Parsed<Member> {
        let start = self.last();
        let prev = self.no_struct;
        self.no_struct = true;
        let cond = self.expr();
        self.no_struct = prev;
        let cond = cond?;
        self.lines();
        self.need("{", "open the `when` block with `{`")?;
        let mut members = Vec::new();
        loop {
            while *self.peek() == TokenKind::Newline || self.is(";") {
                self.step();
            }
            if self.eat("}") {
                break;
            }
            if *self.peek() == TokenKind::End {
                return self.fail(start, "this `when` block is never closed", "add `}`");
            }
            let batch = self.member_list()?;
            members.extend(batch);
            if self.is("}") {
                continue;
            }
            if !self.eat(";") && *self.peek() != TokenKind::Newline {
                let span = self.span();
                let found = self.found();
                return self.fail(
                    span,
                    format!("expected `;`, newline or `}}`, found {found}"),
                    "separate statements inside `when` with `;` or new lines",
                );
            }
        }
        Ok(Member::When {
            cond,
            members,
            span: start.to(self.last()),
        })
    }

    pub(super) fn parse_where_tail(&mut self, body: Expr) -> Parsed<Expr> {
        if !self.word("where") {
            return Ok(body);
        }
        let mut bindings = Vec::new();
        loop {
            self.lines();
            let name = self.name("a binding name after `where`")?;
            self.need("=", "write `where name = value`")?;
            let value = self.binary(0)?;
            bindings.push(Field {
                name,
                value,
                origin: None,
            });
            if !self.eat(",") {
                break;
            }
        }
        let span = body.span.to(self.last());
        Ok(Expr {
            kind: ExprKind::Where {
                body: Box::new(body),
                bindings,
            },
            span,
        })
    }

    pub(super) fn parse_fit_suffix(&mut self, left: Expr) -> Parsed<Expr> {
        let first_span = self.span();
        let Some(first) = self.peek_word() else {
            let found = self.found();
            return self.fail(
                first_span,
                format!("expected an ISO fit class after `@`, found {found}"),
                "write e.g. `40 mm @ H7` or `40 mm @ H7/k6`",
            );
        };
        if !is_iso_fit_word(first) {
            let first = first.to_owned();
            return self.fail(
                first_span,
                format!("`{first}` is not a valid ISO fit class"),
                "write e.g. `40 mm @ H7` or `40 mm @ H7/k6`",
            );
        }
        let Some((mut spec, _)) = self.take_word() else {
            return Err(super::Stop);
        };
        if self.is("/")
            && self.last().end == self.span().start
            && matches!(
                self.tokens.get(self.at + 1).map(|t| &t.kind),
                Some(TokenKind::Word(_))
            )
            && is_iso_fit_word(self.word_str(self.at + 1))
        {
            self.bump();
            if let Some(second) = self.peek_word() {
                spec.push('/');
                spec.push_str(second);
                self.bump();
            }
        }
        let span = left.span.to(self.last());
        let fit_arg = Expr {
            kind: ExprKind::Text(spec),
            span: first_span.to(self.last()),
        };
        Ok(Expr {
            kind: ExprKind::Call {
                name: Name {
                    text: "fit".to_owned(),
                    span: first_span,
                },
                args: vec![left, fit_arg],
            },
            span,
        })
    }

    pub(super) fn parse_anchor(&mut self, start: Span) -> Parsed<Expr> {
        let path = self.path()?;
        let span = start.to(path.span);
        Ok(Expr {
            kind: ExprKind::Anchor(path),
            span,
        })
    }

    pub(super) fn try_thread_literal(&mut self, first: &Name) -> Option<Expr> {
        if !is_thread_stem(&first.text) {
            return None;
        }
        let mut spec = first.text.clone();
        let mut end = first.span;
        if self.is(".")
            && self.last().end == self.span().start
            && let Some((num_kind, num_span)) = self
                .tokens
                .get(self.at + 1)
                .map(|t| (t.kind.clone(), t.span))
            && matches!(
                num_kind,
                TokenKind::Number {
                    unit: None,
                    fit: None,
                    ..
                }
            )
            && self.span().end == num_span.start
        {
            let frac = self
                .source
                .text
                .get(num_span.start..num_span.end)
                .unwrap_or("");
            if !frac.is_empty() && frac.bytes().all(|b| b.is_ascii_digit()) {
                spec = format!("{spec}.{frac}");
                end = num_span;
                self.step();
                self.step();
            }
        }
        let span = first.span.to(end);
        Some(Expr {
            kind: ExprKind::Call {
                name: Name {
                    text: "thread".to_owned(),
                    span: first.span,
                },
                args: vec![Expr {
                    kind: ExprKind::Text(spec),
                    span,
                }],
            },
            span,
        })
    }

    pub(super) fn try_thread_arg(&mut self) -> Option<Expr> {
        let word = self.peek_word()?;
        if is_thread_stem(word) {
            let (text, span) = self.take_word()?;
            let name = Name { text, span };
            return self
                .try_thread_literal(&name)
                .and_then(|expr| match expr.kind {
                    ExprKind::Call { mut args, .. } => args.pop(),
                    _ => None,
                });
        }
        if is_bare_metric_word(word) {
            let (text, span) = self.take_word()?;
            return Some(Expr {
                kind: ExprKind::Text(text),
                span,
            });
        }
        None
    }
}

#[cfg(test)]
#[path = "more.test.rs"]
mod tests;
