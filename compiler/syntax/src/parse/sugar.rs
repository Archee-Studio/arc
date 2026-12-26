use super::{MEMBERS, Parsed, Parser, Stop};
use crate::ast::{Expr, ExprKind, Field, Member, Name, Path, RecordItem};
use crate::lexer::TokenKind;
use crate::report::nearest;

#[derive(Clone, Copy)]
pub(super) enum Bind {
    Let,
    Set,
}

impl Bind {
    fn wrap(self, field: Field) -> Member {
        match self {
            Self::Let => Member::Let(field),
            Self::Set => Member::Set(field),
        }
    }
}

impl Parser<'_> {
    pub(super) fn dotted_cad(&self) -> Option<String> {
        let mut idx = self.at;
        let mut tail = Vec::new();
        while matches!(
            self.tokens.get(idx).map(|t| &t.kind),
            Some(TokenKind::Mark("."))
        ) {
            idx += 1;
            match self.tokens.get(idx).map(|t| &t.kind) {
                Some(TokenKind::Word(_)) => {
                    tail.push(self.word_str(idx));
                    idx += 1;
                }
                _ => return None,
            }
        }
        if tail.last() == Some(&"cad")
            && matches!(
                self.tokens.get(idx).map(|t| &t.kind),
                Some(TokenKind::Mark("="))
            )
        {
            tail.pop();
            Some(tail.join("."))
        } else {
            None
        }
    }

    pub(super) fn field(&mut self, fields: &mut Vec<Field>) -> Parsed<()> {
        let name = self.name("a field name or `}`")?;
        if self.field_shorthand_ok() {
            let twice = fields
                .iter()
                .any(|existing| existing.name.text == name.text);
            if twice {
                return self.fail(
                    name.span,
                    format!("`{}` is given twice", name.text),
                    "keep one of them",
                );
            }
            fields.push(self.make_shorthand_field(name));
            self.eat(",");
            return Ok(());
        }
        let missing = !self.eat("=");
        if missing {
            let span = self.span();
            let found = self.found();
            self.reports.push(self.reporter.report(
                span,
                format!("expected `=`, found {found}"),
                "write the field as name = value",
            ));
            self.stuck = true;
        }
        let value = if missing {
            Expr {
                kind: ExprKind::Hole,
                span: name.span,
            }
        } else {
            self.value()
        };
        let (origin_val, origin_err) = match self.origin() {
            Ok(origin) => (origin, false),
            Err(Stop) => (None, true),
        };
        let twice = fields.iter().any(|field| field.name.text == name.text);
        if !twice {
            fields.push(Field {
                name: name.clone(),
                value,
                origin: origin_val,
            });
        }
        if origin_err {
            return Err(Stop);
        }
        if std::mem::take(&mut self.stuck) {
            return Err(Stop);
        }
        if twice {
            return self.fail(
                name.span,
                format!("`{}` is given twice", name.text),
                "keep one of them",
            );
        }
        if !self.eat(",") && !self.is("}") && *self.peek() != TokenKind::Newline {
            let span = self.span();
            let found = self.found();
            return self.fail(
                span,
                format!("expected `,` or `}}`, found {found}"),
                "separate fields with commas or new lines",
            );
        }
        Ok(())
    }

    pub(super) fn fields(&mut self) -> Parsed<Vec<Field>> {
        let nest = std::mem::take(&mut self.nest);
        let mut fields: Vec<Field> = Vec::new();
        let mut tall = 0;
        loop {
            self.lines();
            if self.eat("}") {
                break;
            }
            let from = self.at;
            let read = self.field(&mut fields);
            tall = tall.max(self.tall);
            if read.is_err() {
                if self.states(from) {
                    self.at = from;
                    return Err(Stop);
                }
                self.nest = 0;
                if !self.named(self.at) {
                    self.skip(from, super::skip::Until::Comma);
                }
                if *self.peek() == TokenKind::End {
                    return Err(Stop);
                }
            }
        }
        self.nest = nest;
        self.tall = tall + 1;
        Ok(fields)
    }

    fn field_into_items(&mut self, items: &mut Vec<RecordItem>) -> Parsed<()> {
        let name = self.name("a field name or `}`")?;
        if self.field_shorthand_ok() {
            let twice = items
                .iter()
                .any(|item| matches!(item, RecordItem::Field(f) if f.name.text == name.text));
            if twice {
                return self.fail(
                    name.span,
                    format!("`{}` is given twice", name.text),
                    "keep one of them",
                );
            }
            items.push(RecordItem::Field(self.make_shorthand_field(name)));
            self.eat(",");
            return Ok(());
        }
        let missing = !self.eat("=");
        if missing {
            let span = self.span();
            let found = self.found();
            self.reports.push(self.reporter.report(
                span,
                format!("expected `=`, found {found}"),
                "write the field as name = value",
            ));
            self.stuck = true;
        }
        let value = if missing {
            Expr {
                kind: ExprKind::Hole,
                span: name.span,
            }
        } else {
            self.value()
        };
        let (origin_val, origin_err) = match self.origin() {
            Ok(origin) => (origin, false),
            Err(Stop) => (None, true),
        };
        let twice = items
            .iter()
            .any(|item| matches!(item, RecordItem::Field(f) if f.name.text == name.text));
        if !twice {
            items.push(RecordItem::Field(Field {
                name,
                value,
                origin: origin_val,
            }));
        } else {
            let err_span = name.span;
            let err_text = name.text;
            if origin_err {
                return Err(Stop);
            }
            if std::mem::take(&mut self.stuck) {
                return Err(Stop);
            }
            return self.fail(
                err_span,
                format!("`{err_text}` is given twice"),
                "keep one of them",
            );
        }
        if origin_err {
            return Err(Stop);
        }
        if std::mem::take(&mut self.stuck) {
            return Err(Stop);
        }
        if !self.eat(",") && !self.is("}") && *self.peek() != TokenKind::Newline {
            let span = self.span();
            let found = self.found();
            return self.fail(
                span,
                format!("expected `,` or `}}`, found {found}"),
                "separate fields with commas or new lines",
            );
        }
        Ok(())
    }

    pub(super) fn record_items(&mut self) -> Parsed<(bool, Vec<RecordItem>)> {
        let nest = std::mem::take(&mut self.nest);
        let mut items: Vec<RecordItem> = Vec::new();
        let mut has_spread = false;
        let mut tall = 0;
        loop {
            self.lines();
            if self.eat("}") {
                break;
            }
            let from = self.at;
            let read = if self.eat("..") {
                has_spread = true;
                match self.expr() {
                    Ok(expr) => {
                        items.push(RecordItem::Spread(expr));
                        if !self.eat(",") && !self.is("}") && *self.peek() != TokenKind::Newline {
                            let span = self.span();
                            let found = self.found();
                            self.fail(
                                span,
                                format!("expected `,` or `}}`, found {found}"),
                                "separate fields with commas or new lines",
                            )
                        } else {
                            Ok(())
                        }
                    }
                    Err(stop) => Err(stop),
                }
            } else {
                self.field_into_items(&mut items)
            };
            tall = tall.max(self.tall);
            if read.is_err() {
                if self.states(from) {
                    self.at = from;
                    return Err(Stop);
                }
                self.nest = 0;
                if !self.named(self.at) {
                    self.skip(from, super::skip::Until::Comma);
                }
                if *self.peek() == TokenKind::End {
                    return Err(Stop);
                }
            }
        }
        self.nest = nest;
        self.tall = tall + 1;
        Ok((has_spread, items))
    }

    pub(super) fn comma_let_into(&mut self, out: &mut Vec<Member>) -> Parsed<()> {
        loop {
            let name = self.name("a name")?;
            if !self.is("=") {
                let text = name.text.clone();
                let fix = nearest(&name.text, MEMBERS).map_or_else(
                    || "write name = value".to_owned(),
                    |word| format!("did you mean `{word}`?"),
                );
                return self.fail(name.span, format!("`{text}` starts no statement"), fix);
            }
            self.bump();
            let value = self.value();
            let origin = self.origin()?;
            out.push(Member::Let(Field {
                name,
                value,
                origin,
            }));
            if !self.eat(",") {
                break;
            }
            self.lines();
        }
        Ok(())
    }

    pub(super) fn record_destruct(&mut self, bind: Bind) -> Parsed<Vec<Member>> {
        let open = self.span();
        self.need("{", "open the destructuring pattern with `{`")?;
        let mut bindings: Vec<(Name, Name)> = Vec::new();
        loop {
            self.lines();
            if self.eat("}") {
                break;
            }
            let key = self.name("a field name")?;
            let local = if self.eat(":") {
                self.name("a binding name after `:`")?
            } else {
                key.clone()
            };
            bindings.push((key, local));
            if !self.eat(",") {
                self.lines();
                self.need("}", "close the destructuring pattern with `}`")?;
                break;
            }
        }
        self.need("=", "write `= expr` after the destructuring pattern")?;
        let rhs = self.expr()?;
        let mut out = Vec::new();
        let base_path = match &rhs.kind {
            ExprKind::Path(path) => path.clone(),
            _ => {
                let tmp = Name {
                    text: format!("__destruct_{}", open.start),
                    span: open,
                };
                out.push(Member::Let(Field {
                    name: tmp.clone(),
                    value: rhs,
                    origin: None,
                }));
                Path {
                    names: vec![tmp],
                    span: open,
                }
            }
        };
        for (key, local) in bindings {
            let mut names = base_path.names.clone();
            names.push(key);
            let span = local.span;
            let value = Expr {
                kind: ExprKind::Path(Path { names, span }),
                span,
            };
            let field = Field {
                name: local,
                value,
                origin: None,
            };
            out.push(bind.wrap(field));
        }
        Ok(out)
    }

    pub(super) fn list_destruct(&mut self, bind: Bind) -> Parsed<Vec<Member>> {
        let open = self.span();
        self.need("[", "open the list pattern with `[`")?;
        let mut slots: Vec<Option<Name>> = Vec::new();
        loop {
            self.lines();
            if self.eat("]") {
                break;
            }
            let name = self.name("a binding name or `_`")?;
            if name.text == "_" {
                slots.push(None);
            } else {
                slots.push(Some(name));
            }
            if !self.eat(",") {
                self.lines();
                self.need("]", "close the list pattern with `]`")?;
                break;
            }
        }
        self.need("=", "write `= expr` after the list pattern")?;
        let rhs = self.expr()?;
        let mut out = Vec::new();
        let list_expr = match &rhs.kind {
            ExprKind::Path(_) => rhs,
            _ => {
                let tmp = Name {
                    text: format!("__destruct_{}", open.start),
                    span: open,
                };
                out.push(Member::Let(Field {
                    name: tmp.clone(),
                    value: rhs,
                    origin: None,
                }));
                Expr {
                    kind: ExprKind::Path(Path {
                        names: vec![tmp],
                        span: open,
                    }),
                    span: open,
                }
            }
        };
        for (idx, slot) in slots.into_iter().enumerate() {
            let Some(local) = slot else { continue };
            let Ok(idx_u32) = u32::try_from(idx) else {
                return self.fail(
                    local.span,
                    "list destructuring pattern has too many elements",
                    "split it into smaller lists",
                );
            };
            let value = Expr {
                kind: ExprKind::Call {
                    name: Name {
                        text: "at".to_owned(),
                        span: local.span,
                    },
                    args: vec![
                        list_expr.clone(),
                        Expr {
                            kind: ExprKind::Number {
                                value: f64::from(idx_u32),
                                unit: None,
                                fit: None,
                            },
                            span: local.span,
                        },
                    ],
                },
                span: local.span,
            };
            let field = Field {
                name: local,
                value,
                origin: None,
            };
            out.push(bind.wrap(field));
        }
        Ok(out)
    }

    pub(super) fn with_block(&mut self) -> Parsed<Vec<Member>> {
        let start = self.last();
        let prev = self.no_struct;
        self.no_struct = true;
        let target = self.expr();
        self.no_struct = prev;
        let target = target?;
        self.lines();
        self.need("{", "open the `with` block with `{`")?;
        let mut out = Vec::new();
        let scope_expr = match &target.kind {
            ExprKind::Path(_) => target,
            _ => {
                let tmp = Name {
                    text: format!("__with_{}", start.start),
                    span: start,
                };
                out.push(Member::Let(Field {
                    name: tmp.clone(),
                    value: target,
                    origin: None,
                }));
                Expr {
                    kind: ExprKind::Path(Path {
                        names: vec![tmp],
                        span: start,
                    }),
                    span: start,
                }
            }
        };
        let wrap = |expr: Expr, scope: &Expr| Expr {
            span: expr.span,
            kind: ExprKind::With {
                scope: Box::new(scope.clone()),
                body: Box::new(expr),
            },
        };
        loop {
            self.lines();
            if self.eat("}") {
                break;
            }
            if *self.peek() == TokenKind::End {
                return self.fail(start, "this `with` block is never closed", "add `}`");
            }
            if self.word("check") {
                let Member::Check { label, test, say } = self.parse_check_member()? else {
                    continue;
                };
                out.push(Member::Check {
                    label,
                    test: wrap(test, &scope_expr),
                    say,
                });
            } else {
                let hidden = self.word("let");
                let name = self.name("a name in `with` block")?;
                self.need("=", "write name = value")?;
                let value = wrap(self.value(), &scope_expr);
                let origin = self.origin()?;
                let field = Field {
                    name,
                    value,
                    origin,
                };
                out.push(if hidden {
                    Member::Let(field)
                } else {
                    Member::Set(field)
                });
            }
            if !self.eat(",") && !self.is("}") && *self.peek() != TokenKind::Newline {
                let span = self.span();
                let found = self.found();
                return self.fail(
                    span,
                    format!("expected `,`, newline or `}}`, found {found}"),
                    "separate bindings with commas or new lines",
                );
            }
        }
        Ok(out)
    }

    #[inline]
    pub(super) fn field_shorthand_ok(&mut self) -> bool {
        matches!(self.peek(), TokenKind::Mark("," | "}") | TokenKind::Newline)
    }

    #[inline]
    pub(super) fn is_destruct_stmt(&self) -> bool {
        matches!(
            self.tokens.get(self.at).map(|t| &t.kind),
            Some(TokenKind::Mark("{" | "["))
        )
    }

    #[inline]
    pub(super) fn make_shorthand_field(&self, name: Name) -> Field {
        let span = name.span;
        Field {
            value: Expr {
                kind: ExprKind::Path(Path {
                    names: vec![name.clone()],
                    span,
                }),
                span,
            },
            name,
            origin: None,
        }
    }
}
