use super::{Parsed, Parser, diagnostic::Header};
use crate::ast::{Expr, ExprKind, Name, RecordItem, Use};
use crate::lexer::{Span, TokenKind};
use crate::version::{ArcVersion, SUPPORTED_MAX};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PartVisibility {
    Private,
    Exported,
}

impl Parser<'_> {
    pub(super) fn header(&mut self) -> Parsed<ArcVersion> {
        self.lines();
        let span = self.span();
        if !self.word("arc") {
            return self.reject_header(span, Header::Missing);
        }
        let start = self.span().start;
        while !matches!(self.peek(), TokenKind::Newline | TokenKind::End) {
            self.step();
        }
        let span = Span {
            start,
            end: self.last().end.max(start),
        };
        let text = self
            .source
            .text
            .get(span.start..span.end)
            .unwrap_or("")
            .trim();
        let Some(version) = ArcVersion::parse(text) else {
            return self.reject_header(span, Header::Invalid(text));
        };
        if version.is_supported() {
            self.version_span = Some(span);
            return Ok(version);
        }
        if version > SUPPORTED_MAX {
            return self.reject_header(span, Header::Newer(version));
        }
        self.reject_header(span, Header::Older(version))
    }

    pub(super) fn parse_use(&mut self) -> Parsed<Use> {
        let start = self.span();
        while self.eat("..") || self.eat(".") {
            self.need("/", "write `use ./name` for a file beside this one")?;
        }
        self.name("a file to use")?;
        while self.eat("/") {
            self.name("a file name after `/`")?;
        }
        let span = start.to(self.last());
        let text = self
            .source
            .text
            .get(span.start..span.end)
            .unwrap_or("")
            .to_owned();
        let mut items = None;
        let mut alias = None;
        if self.eat("{") {
            let mut list = Vec::new();
            let prev_nest = self.nest;
            self.nest += 1;
            loop {
                self.lines();
                if self.eat("}") {
                    break;
                }
                let item = self.name("a part name to import")?;
                list.push(item);
                self.lines();
                if !self.eat(",") {
                    self.need(
                        "}",
                        "separate imported parts with commas and close with `}`",
                    )?;
                    break;
                }
            }
            self.nest = prev_nest;
            if list.is_empty() {
                let err_span = span.to(self.last());
                return self.fail(
                    err_span,
                    "empty import list `{}`",
                    "name at least one part to import, or omit `{}`",
                );
            }
            items = Some(list);
            if self.word("as") {
                let bad = self.span();
                return self.fail(
                    bad,
                    "cannot combine selective `{ ... }` with `as` alias",
                    "use either `use path { a, b }` or `use path as alias`",
                );
            }
        } else if self.word("as") {
            let name = self.name("an alias name after `as`")?;
            if self.eat("{") {
                let bad = self.span();
                return self.fail(
                    bad,
                    "cannot combine `as` alias with selective `{ ... }`",
                    "use either `use path { a, b }` or `use path as alias`",
                );
            }
            alias = Some(name);
        }
        self.end()?;
        Ok(Use {
            text,
            span,
            items,
            alias,
        })
    }

    pub(super) fn finish_qualified_record(&mut self, expr: Expr) -> Parsed<Expr> {
        let ExprKind::Path(path) = expr.kind else {
            return Ok(expr);
        };
        if path.names.len() < 2 || self.no_struct || !self.eat("{") {
            return Ok(Expr {
                kind: ExprKind::Path(path),
                span: expr.span,
            });
        }
        let (_, items) = self.record_items()?;
        let of = Name {
            text: path.text(),
            span: path.span,
        };
        let span = path.span.to(self.last());
        let kind = if items
            .iter()
            .any(|item| matches!(item, RecordItem::Spread(_)))
        {
            ExprKind::Spread {
                of: Some(of),
                items,
            }
        } else {
            let fields = items
                .into_iter()
                .filter_map(|item| match item {
                    RecordItem::Field(field) => Some(field),
                    RecordItem::Spread(_) => None,
                })
                .collect();
            ExprKind::Record {
                of: Some(of),
                fields,
            }
        };
        Ok(Expr { kind, span })
    }
}

#[cfg(test)]
#[path = "header.test.rs"]
mod tests;
