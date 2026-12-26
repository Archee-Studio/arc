use super::{Parsed, Parser};
use crate::ast::{Name, Path};
use crate::lexer::{Span, TokenKind};
use crate::unit::Unit;

pub(super) type AsymTolBound = (f64, Option<Unit>, Span);
pub(super) type AsymTolParts = (AsymTolBound, AsymTolBound, Span);

impl Parser<'_> {
    #[inline]
    pub(super) fn settle(&mut self) {
        if self.nest > 0 {
            while self
                .tokens
                .get(self.at)
                .is_some_and(|token| token.kind == TokenKind::Newline)
            {
                self.at += 1;
            }
        }
    }

    #[inline]
    pub(super) fn bump(&mut self) {
        if self.at + 1 < self.tokens.len() {
            self.at += 1;
        }
    }

    #[inline]
    pub(super) fn peek(&mut self) -> &TokenKind {
        self.settle();
        self.tokens
            .get(self.at)
            .map_or(&TokenKind::End, |token| &token.kind)
    }

    #[inline]
    pub(super) fn word_str(&self, at: usize) -> &str {
        match self.tokens.get(at) {
            Some(token) => match &token.kind {
                TokenKind::Word(text) if !text.is_empty() => text.as_str(),
                TokenKind::Word(_) => self
                    .source
                    .text
                    .get(token.span.start..token.span.end)
                    .unwrap_or(""),
                _ => "",
            },
            None => "",
        }
    }

    #[inline]
    pub(super) fn peek_word(&mut self) -> Option<&str> {
        self.settle();
        let token = self.tokens.get(self.at)?;
        match &token.kind {
            TokenKind::Word(text) if !text.is_empty() => Some(text.as_str()),
            TokenKind::Word(_) => Some(
                self.source
                    .text
                    .get(token.span.start..token.span.end)
                    .unwrap_or(""),
            ),
            _ => None,
        }
    }

    #[inline]
    pub(super) fn take_word(&mut self) -> Option<(String, Span)> {
        self.settle();
        let at = self.at;
        let len = self.tokens.len();
        let token = self.tokens.get_mut(at)?;
        let span = token.span;
        let text = match &mut token.kind {
            TokenKind::Word(raw) => {
                if raw.is_empty() {
                    self.source
                        .text
                        .get(span.start..span.end)
                        .unwrap_or("")
                        .to_owned()
                } else {
                    std::mem::take(raw)
                }
            }
            _ => return None,
        };
        if at + 1 < len {
            self.at = at + 1;
        }
        Some((text, span))
    }

    #[inline]
    pub(super) fn take_text(&mut self) -> Option<(String, Span)> {
        self.settle();
        let at = self.at;
        let len = self.tokens.len();
        let token = self.tokens.get_mut(at)?;
        let span = token.span;
        let text = match &mut token.kind {
            TokenKind::Text(raw) => std::mem::take(raw),
            _ => return None,
        };
        if at + 1 < len {
            self.at = at + 1;
        }
        Some((text, span))
    }

    #[inline]
    pub(super) fn take_number(&mut self) -> Option<(f64, Option<Unit>, Option<String>, Span)> {
        self.settle();
        let at = self.at;
        let len = self.tokens.len();
        let token = self.tokens.get_mut(at)?;
        let span = token.span;
        let out = match &mut token.kind {
            TokenKind::Number { value, unit, fit } => {
                (*value, std::mem::take(unit), std::mem::take(fit))
            }
            _ => return None,
        };
        if at + 1 < len {
            self.at = at + 1;
        }
        Some((out.0, out.1, out.2, span))
    }

    #[inline]
    pub(super) fn take_fit_pair(&mut self) -> Option<(String, Span)> {
        self.settle();
        let at = self.at;
        let len = self.tokens.len();
        let token = self.tokens.get_mut(at)?;
        let span = token.span;
        let text = match &mut token.kind {
            TokenKind::FitPair(raw) => std::mem::take(raw),
            _ => return None,
        };
        if at + 1 < len {
            self.at = at + 1;
        }
        Some((text, span))
    }

    #[inline]
    pub(super) fn take_asym_tol(&mut self) -> Option<AsymTolParts> {
        self.settle();
        let at = self.at;
        let len = self.tokens.len();
        let token = self.tokens.get_mut(at)?;
        let span = token.span;
        let (up, lo) = match &mut token.kind {
            TokenKind::AsymTol { upper, lower } => (
                (upper.0, std::mem::take(&mut upper.1), upper.2),
                (lower.0, std::mem::take(&mut lower.1), lower.2),
            ),
            _ => return None,
        };
        if at + 1 < len {
            self.at = at + 1;
        }
        Some((up, lo, span))
    }

    #[inline]
    pub(super) fn span(&mut self) -> Span {
        self.settle();
        self.tokens
            .get(self.at)
            .map_or(Span::default(), |token| token.span)
    }

    #[inline]
    pub(super) fn last(&self) -> Span {
        self.at
            .checked_sub(1)
            .and_then(|at| self.tokens.get(at))
            .map_or(Span::default(), |token| token.span)
    }

    #[inline]
    pub(super) fn step(&mut self) {
        self.settle();
        self.bump();
    }

    #[inline]
    pub(super) fn is(&mut self, mark: &str) -> bool {
        matches!(self.peek(), TokenKind::Mark(found) if *found == mark)
    }

    #[inline]
    pub(super) fn eat(&mut self, mark: &str) -> bool {
        if self.is(mark) {
            self.bump();
            true
        } else {
            false
        }
    }

    #[inline]
    pub(super) fn word(&mut self, word: &str) -> bool {
        if self.peek_word() == Some(word) {
            self.bump();
            true
        } else {
            false
        }
    }

    #[inline]
    pub(super) fn lines(&mut self) {
        while self
            .tokens
            .get(self.at)
            .is_some_and(|token| token.kind == TokenKind::Newline)
        {
            self.at += 1;
        }
    }

    pub(super) fn found(&mut self) -> String {
        match self.peek() {
            TokenKind::Newline => "the end of the line".to_owned(),
            TokenKind::End => "the end of the file".to_owned(),
            _ => {
                let span = self.span();
                let text = self.source.text.get(span.start..span.end).unwrap_or("");
                format!("`{text}`")
            }
        }
    }

    #[inline]
    pub(super) fn need(&mut self, mark: &str, fix: &str) -> Parsed<()> {
        if self.eat(mark) {
            return Ok(());
        }
        let span = self.span();
        let found = self.found();
        self.fail(span, format!("expected `{mark}`, found {found}"), fix)
    }

    #[inline]
    pub(super) fn name(&mut self, what: &str) -> Parsed<Name> {
        if let Some((text, span)) = self.take_word() {
            return Ok(Name { text, span });
        }
        let span = self.span();
        let found = self.found();
        self.fail(
            span,
            format!("expected {what}, found {found}"),
            "names start with a letter and use letters, digits and _",
        )
    }

    pub(super) fn path(&mut self) -> Parsed<Path> {
        let first = self.name("a name")?;
        let start = first.span;
        let mut names = vec![first];
        while self.eat(".") {
            names.push(self.name("a name after the dot")?);
        }
        Ok(Path {
            names,
            span: start.to(self.last()),
        })
    }

    #[inline]
    pub(super) fn end(&mut self) -> Parsed<()> {
        match self.peek() {
            TokenKind::Newline => {
                self.bump();
                Ok(())
            }
            TokenKind::End | TokenKind::Mark("}") => Ok(()),
            _ => {
                let span = self.span();
                let found = self.found();
                let fix = if self.is(".") {
                    "name the part on a line of its own, `one = PART { ... }`, then read `one.NAME`"
                } else {
                    "start the next statement on a new line"
                };
                self.fail(span, format!("{found} does not belong here"), fix)
            }
        }
    }
}
