use super::{Parsed, Parser};
use crate::ast::{Expr, ExprKind, Field, InlineTest, Join, Member, Name, Path, Place, RecordItem};
use crate::lexer::{Span, TokenKind};

impl Parser<'_> {
    fn path_or_list(&mut self) -> Parsed<Vec<Path>> {
        if self.eat("[") {
            let mut out = Vec::new();
            while !self.is("]") {
                self.lines();
                out.push(self.path()?);
                if !self.eat(",") {
                    self.lines();
                    break;
                }
                self.lines();
            }
            self.need("]", "close the list of join targets with `]`")?;
            if out.is_empty() {
                let span = self.span();
                return self.fail(
                    span,
                    "join list cannot be empty",
                    "name at least one part or face",
                );
            }
            return Ok(out);
        }
        let mut chain = vec![self.path()?];
        while self.eat(",") {
            self.lines();
            chain.push(self.path()?);
        }
        Ok(chain)
    }

    pub(super) fn join_list(&mut self, when: Option<Expr>) -> Parsed<Vec<Member>> {
        let start = self.span();
        let batch_targets = self.is("[");
        let targets = self.path_or_list()?;
        let place = if self.word("on") {
            Some(Place::On)
        } else if self.word("in") {
            Some(Place::In)
        } else if self.word("through") {
            Some(Place::Through)
        } else {
            None
        };
        let mut pair_hosts = false;
        let (hosts, mut also) = match place {
            Some(Place::Through) => {
                let list = self.path_or_list()?;
                let (first, rest) = list.split_first().ok_or(super::Stop)?;
                (vec![(Place::Through, first.clone())], rest.to_vec())
            }
            Some(p) => {
                if self.is("[") {
                    pair_hosts = true;
                    let list = self.path_or_list()?;
                    let hosts = list.into_iter().map(|path| (p, path)).collect();
                    (hosts, Vec::new())
                } else {
                    let first = self.path()?;
                    let mut rest = Vec::new();
                    while self.eat(",") {
                        self.lines();
                        rest.push(self.path()?);
                    }
                    (vec![(p, first)], rest)
                }
            }
            None => (Vec::new(), Vec::new()),
        };
        let span = start.to(self.last());
        let fields = if self.eat("{") {
            self.fields()?
        } else {
            Vec::new()
        };
        self.bare(&fields);
        if hosts.is_empty() && targets.len() < 2 {
            return self.fail(
                span,
                "a join needs two things",
                "write `join a, b` to stack them or `join a on b` to place one",
            );
        }
        let mut out = Vec::new();
        if batch_targets && !hosts.is_empty() {
            for target in targets {
                for host in &hosts {
                    out.push(Member::Join(Join {
                        chain: vec![target.clone()],
                        host: Some(host.clone()),
                        also: std::mem::take(&mut also),
                        fields: fields.clone(),
                        when: when.clone(),
                        span,
                    }));
                }
            }
            return Ok(out);
        }
        if pair_hosts {
            for host in hosts {
                out.push(Member::Join(Join {
                    chain: targets.clone(),
                    host: Some(host),
                    also: Vec::new(),
                    fields: fields.clone(),
                    when: when.clone(),
                    span,
                }));
            }
            return Ok(out);
        }
        out.push(Member::Join(Join {
            chain: targets,
            host: hosts.into_iter().next(),
            also,
            fields,
            when,
            span,
        }));
        Ok(out)
    }

    pub(super) fn stack_stmt(&mut self, when: Option<Expr>) -> Parsed<Vec<Member>> {
        let start = self.last();
        let mut axis: Option<Path> = None;
        let mut anchor: Option<Path> = None;
        loop {
            if self.word("along") {
                axis = Some(self.path()?);
            } else if self.word("from") {
                anchor = Some(self.path()?);
            } else {
                break;
            }
        }
        self.lines();
        self.need("{", "open the `stack` block with `{`")?;
        let mut chain = Vec::new();
        let mut fields = Vec::new();
        loop {
            self.lines();
            if self.eat("}") {
                break;
            }
            if *self.peek() == TokenKind::End {
                return self.fail(start, "this `stack` block is never closed", "add `}`");
            }
            let first = self.path()?;
            if self.is("=") {
                self.step();
                let value = self.value();
                let origin = self.origin()?;
                let Some(name) = first.names.into_iter().next() else {
                    return Err(super::Stop);
                };
                fields.push(Field {
                    name,
                    value,
                    origin,
                });
                self.eat(",");
                continue;
            }
            chain.push(first);
            while self.eat("->") {
                self.lines();
                chain.push(self.path()?);
            }
            self.eat(",");
        }
        if self.eat("{") {
            let mut extra = self.fields()?;
            fields.append(&mut extra);
        }
        if chain.len() < 2 {
            return self.fail(
                start,
                "a `stack` needs at least two parts separated by `->`",
                "write `stack along shaft.axis from shaft.shoulder { spacer -> bearing }`",
            );
        }
        let span = start.to(self.last());
        let mut out = Vec::new();
        if let Some(from) = anchor {
            let mut first_fields = fields.clone();
            if let Some(ax) = axis {
                first_fields.push(Field {
                    name: Name {
                        text: "axis".to_owned(),
                        span: ax.span,
                    },
                    value: Expr {
                        kind: ExprKind::Text(ax.text()),
                        span: ax.span,
                    },
                    origin: None,
                });
            }
            let first = chain.first().cloned().ok_or(super::Stop)?;
            out.push(Member::Join(Join {
                chain: vec![first],
                host: Some((Place::On, from)),
                also: Vec::new(),
                fields: first_fields,
                when: when.clone(),
                span,
            }));
        }
        out.push(Member::Join(Join {
            chain,
            host: None,
            also: Vec::new(),
            fields,
            when,
            span,
        }));
        Ok(out)
    }

    pub(super) fn export_stmt(&mut self) -> Parsed<((Name, Path), Member)> {
        let path = self.path()?;
        let (alias, target) = if self.eat("=") {
            let Some(name) = path.names.into_iter().next() else {
                return Err(super::Stop);
            };
            (name, self.path()?)
        } else {
            let Some(last) = path.names.last().cloned() else {
                return Err(super::Stop);
            };
            (last, path)
        };
        let span = alias.span.to(target.span);
        let member = Member::Set(Field {
            name: alias.clone(),
            value: Expr {
                kind: ExprKind::Path(target.clone()),
                span,
            },
            origin: None,
        });
        Ok(((alias, target), member))
    }

    pub(super) fn default_stmt(&mut self) -> Parsed<Field> {
        let name = self.name("a default attribute name")?;
        self.need("=", "write `default name = value`")?;
        let value = self.value();
        let origin = self.origin()?;
        Ok(Field {
            name,
            value,
            origin,
        })
    }

    pub(super) fn merge_cad_stmt(&mut self, members: &mut Vec<Member>) -> Parsed<()> {
        let name = self.name("a record name before `+=`")?;
        self.need("+=", "write `cad += { ... }`")?;
        let overlay = self.value();
        let origin = self.origin()?;
        if let Some(Member::Set(existing)) = members
            .iter_mut()
            .find(|m| matches!(m, Member::Set(f) if f.name.text == name.text))
        {
            deep_merge_expr(&mut existing.value, overlay);
            return Ok(());
        }
        members.push(Member::Set(Field {
            name,
            value: overlay,
            origin,
        }));
        Ok(())
    }

    pub(super) fn part_extra(
        &mut self,
        part_name: &Name,
        defaults: &mut Vec<Field>,
        exports: &mut Vec<(Name, Path)>,
        tests: &mut Vec<InlineTest>,
        members: &mut Vec<Member>,
    ) -> Parsed<bool> {
        if self.is_kw_stmt("default") {
            self.step();
            defaults.push(self.default_stmt()?);
            return Ok(true);
        }
        if self.is_kw_stmt("export") {
            self.step();
            let (pair, member) = self.export_stmt()?;
            exports.push(pair);
            members.push(member);
            return Ok(true);
        }
        if self.is_kw_stmt("test") {
            self.step();
            tests.push(self.inline_test(Some(part_name.clone()))?);
            return Ok(true);
        }
        if self.is_plus_assign() {
            self.merge_cad_stmt(members)?;
            return Ok(true);
        }
        Ok(false)
    }

    pub(super) fn is_stack_stmt(&self) -> bool {
        matches!(
            (
                self.tokens.get(self.at).map(|t| &t.kind),
                self.tokens.get(self.at + 1).map(|t| &t.kind),
            ),
            (
                Some(TokenKind::Word(w)),
                Some(TokenKind::Mark("{")) | Some(TokenKind::Word(_))
            ) if w == "stack"
        )
    }

    pub(super) fn is_kw_stmt(&self, kw: &str) -> bool {
        matches!(
            (
                self.tokens.get(self.at).map(|t| &t.kind),
                self.tokens.get(self.at + 1).map(|t| &t.kind),
            ),
            (Some(TokenKind::Word(w)), Some(TokenKind::Word(_))) if w == kw
        )
    }

    pub(super) fn is_plus_assign(&self) -> bool {
        matches!(
            (
                self.tokens.get(self.at).map(|t| &t.kind),
                self.tokens.get(self.at + 1).map(|t| &t.kind),
            ),
            (Some(TokenKind::Word(_)), Some(TokenKind::Mark("+=")))
        )
    }

    pub(super) fn inline_test(&mut self, part: Option<Name>) -> Parsed<InlineTest> {
        let start = self.last();
        let name = self.name("a test name")?;
        self.lines();
        self.need("{", "open the `test` block with `{`")?;
        let mut checks = Vec::new();
        loop {
            self.lines();
            if self.eat("}") {
                break;
            }
            if *self.peek() == TokenKind::End {
                return self.fail(start, "this `test` block is never closed", "add `}`");
            }
            if self.word("check") {
                let test = self.compared()?;
                let say = if self.eat(",") {
                    Some(self.text("the message")?)
                } else {
                    None
                };
                checks.push((test, say));
            } else {
                let test = self.compared()?;
                checks.push((test, None));
            }
            self.eat(",");
        }
        let span = Span {
            start: start.start,
            end: self.last().end,
        };
        Ok(InlineTest {
            name,
            part,
            checks,
            span,
        })
    }
}

fn deep_merge_expr(base: &mut Expr, overlay: Expr) {
    match (&mut base.kind, overlay.kind) {
        (
            ExprKind::Record {
                of: None,
                fields: base_fields,
            },
            ExprKind::Record {
                of: None,
                fields: over_fields,
            },
        ) => {
            for field in over_fields {
                if let Some(slot) = base_fields
                    .iter_mut()
                    .find(|existing| existing.name.text == field.name.text)
                {
                    deep_merge_expr(&mut slot.value, field.value);
                } else {
                    base_fields.push(field);
                }
            }
        }
        (
            ExprKind::Spread {
                items: base_items, ..
            },
            ExprKind::Record { fields, .. },
        ) => {
            for field in fields {
                base_items.push(RecordItem::Field(field));
            }
        }
        (_, other) => {
            let prev = base.clone();
            let span = prev.span.to(overlay.span);
            let mut items = vec![RecordItem::Spread(prev)];
            if let ExprKind::Record { of: None, fields } = other {
                for field in fields {
                    items.push(RecordItem::Field(field));
                }
            } else {
                items.push(RecordItem::Spread(Expr { kind: other, span }));
            }
            base.kind = ExprKind::Spread { of: None, items };
            base.span = span;
        }
    }
}
