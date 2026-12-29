use super::{CLAUSES, DEEDS, MEMBERS, Parser, TOP};
use crate::ast::{Expr, ExprKind, Hole};
use crate::lexer::{Span, TokenKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Until {
    Comma,
    Line,
}

impl Parser<'_> {
    fn kind(&self, at: usize) -> &TokenKind {
        self.tokens
            .get(at)
            .map_or(&TokenKind::End, |token| &token.kind)
    }

    fn fresh(&self, at: usize, words: &[&str]) -> bool {
        let first = at
            .checked_sub(1)
            .is_none_or(|before| *self.kind(before) == TokenKind::Newline);
        first
            && matches!(self.kind(at), TokenKind::Word(word) if words.contains(&word.as_str()))
            && *self.kind(at + 1) != TokenKind::Mark("=")
    }

    pub(super) fn opens(&self, at: usize) -> bool {
        self.fresh(at, &TOP) && matches!(self.kind(at + 1), TokenKind::Word(_))
    }

    pub(super) fn states(&self, at: usize) -> bool {
        self.opens(at)
            || self.fresh(at, &MEMBERS)
            || self.fresh(at, &CLAUSES)
            || (self.fresh(at, &DEEDS) && matches!(self.kind(at + 1), TokenKind::Word(_)))
    }

    pub(super) fn named(&self, at: usize) -> bool {
        matches!(self.kind(at), TokenKind::Word(_)) && *self.kind(at + 1) == TokenKind::Mark("=")
    }

    fn led(&self, at: usize) -> bool {
        at.checked_sub(1)
            .is_some_and(|before| *self.kind(before) == TokenKind::Newline)
            && self.named(at)
    }

    pub(super) fn skip(&mut self, from: usize, until: Until) {
        self.nest = 0;
        let mut open: Vec<&'static str> = Vec::new();
        let mut at = from;
        while *self.kind(at) != TokenKind::End {
            if at > from && at >= self.at {
                let listed = matches!(open.last(), Some(&("[" | "(")));
                if self.states(at) || (listed && self.led(at)) {
                    break;
                }
            }
            let last = at >= self.at && open.is_empty();
            match *self.kind(at) {
                TokenKind::Newline if last => {
                    at += 1;
                    break;
                }
                TokenKind::Mark(",") if last && until == Until::Comma => {
                    at += 1;
                    break;
                }
                TokenKind::Mark("}") if last => break,
                TokenKind::Mark(mark @ ("{" | "[" | "(")) => open.push(mark),
                TokenKind::Mark("}" | "]" | ")") => {
                    open.pop();
                }
                _ => {}
            }
            at += 1;
        }
        self.at = at;
    }

    pub(super) fn hole(&self, from: usize) -> Hole {
        let tokens = self.tokens.get(from..self.at).unwrap_or_default();
        let span = match (tokens.first(), tokens.last()) {
            (Some(first), Some(last)) => first.span.to(last.span),
            _ => Span::default(),
        };
        let names = tokens.iter().filter_map(|token| match &token.kind {
            TokenKind::Word(word) => Some(word.clone()),
            _ => None,
        });
        Hole {
            names: names.collect(),
            span,
        }
    }

    pub(super) fn value(&mut self) -> Expr {
        let span = self.span();
        self.expr()
            .and_then(|expr| self.finish_qualified_record(expr))
            .unwrap_or_else(|_| {
                self.stuck = true;
                Expr {
                    kind: ExprKind::Hole,
                    span: Span {
                        start: span.start,
                        end: span.start,
                    },
                }
            })
    }
}
