use super::{Parsed, Parser};
use crate::ast::{Basis, Field, Origin, RecordItem};
use crate::lexer::TokenKind;

impl Parser<'_> {
    fn basis(&mut self) -> Option<Basis> {
        if self.named(self.at) {
            return None;
        }
        let found = match self.peek_word() {
            Some("given") => Basis::Given,
            Some("measured") => Basis::Measured,
            Some("assumed") => Basis::Assumed,
            _ => return None,
        };
        self.bump();
        Some(found)
    }

    pub(super) fn origin(&mut self) -> Parsed<Option<Origin>> {
        if self.stuck {
            return Ok(None);
        }
        let Some(basis) = self.basis() else {
            return Ok(None);
        };
        let word = self.last();
        let reason = match self.peek() {
            TokenKind::Text(text) => text.trim().to_owned(),
            _ => String::new(),
        };
        if reason.is_empty() {
            let text = basis.text();
            return self.fail(
                word,
                format!("`{text}` needs a reason"),
                format!("say it in quotes: {text} \"{}\"", basis.example()),
            );
        }
        self.bump();
        let span = word.to(self.last());
        if self.basis().is_some() {
            return self.fail(
                self.last(),
                "a value has one origin",
                "keep one of given, measured and assumed",
            );
        }
        Ok(Some(Origin {
            basis,
            reason,
            span,
        }))
    }

    pub(super) fn bare(&mut self, fields: &[Field]) {
        for field in fields {
            if let Some(origin) = &field.origin {
                let word = origin.basis.text();
                self.reports.push(self.reporter.report(
                    origin.span,
                    format!("`{word}` cannot stand here"),
                    format!("give the value a name on its own line, `x = ... {word} \"...\"`, and use that name here"),
                ));
            }
        }
    }

    pub(super) fn bare_items(&mut self, items: &[RecordItem]) {
        for item in items {
            if let RecordItem::Field(field) = item
                && let Some(origin) = &field.origin
            {
                let word = origin.basis.text();
                self.reports.push(self.reporter.report(
                    origin.span,
                    format!("`{word}` cannot stand here"),
                    format!("give the value a name on its own line, `x = ... {word} \"...\"`, and use that name here"),
                ));
            }
        }
    }
}
