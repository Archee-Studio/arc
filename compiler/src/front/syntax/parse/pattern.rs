use crate::front::syntax::ast::{Pattern, RecordPatternField};
use crate::front::syntax::green::SyntaxKind;
use crate::front::syntax::parser::{Parser, strip_raw_string, unescape_string};
use crate::front::syntax::token::TokenKind;

impl Parser<'_> {
    pub(crate) fn parse_pattern(&mut self) -> Pattern {
        self.start_node(SyntaxKind::Pattern);
        let pat = if matches!(self.peek_kind(), TokenKind::DotDot | TokenKind::DotDotEq) {
            let op = self.bump();
            let inclusive = op.kind == TokenKind::DotDotEq;
            let end_pat = self.parse_scalar_pattern();
            let sp = op.span.join(end_pat.span());
            Pattern::Range {
                start: None,
                end: Some(Box::new(end_pat)),
                inclusive,
                span: sp,
            }
        } else {
            let first = self.parse_pattern_atom();
            if matches!(self.peek_kind(), TokenKind::DotDot | TokenKind::DotDotEq)
                && !self.has_newline_before_next()
            {
                let op = self.bump();
                let inclusive = op.kind == TokenKind::DotDotEq;
                let has_end = !matches!(
                    self.peek_kind(),
                    TokenKind::FatArrow | TokenKind::If | TokenKind::Comma | TokenKind::RBrace
                );
                if has_end {
                    let end_pat = self.parse_scalar_pattern();
                    let sp = first.span().join(end_pat.span());
                    Pattern::Range {
                        start: Some(Box::new(first)),
                        end: Some(Box::new(end_pat)),
                        inclusive,
                        span: sp,
                    }
                } else {
                    let sp = first.span().join(op.span);
                    Pattern::Range {
                        start: Some(Box::new(first)),
                        end: None,
                        inclusive,
                        span: sp,
                    }
                }
            } else {
                first
            }
        };
        self.green.finish_node();
        pat
    }

    fn parse_scalar_pattern(&mut self) -> Pattern {
        if self.at(TokenKind::Minus)
            && matches!(self.peek_nth_kind(1), TokenKind::Int | TokenKind::Float)
        {
            let minus = self.bump();
            let num = self.bump();
            let raw = format!("-{}", self.text(num.span));
            let sp = minus.span.join(num.span);
            if num.kind == TokenKind::Float {
                Pattern::Float { raw, span: sp }
            } else {
                Pattern::Int { raw, span: sp }
            }
        } else if self.at(TokenKind::Int) {
            let tok = self.bump();
            Pattern::Int {
                raw: self.text(tok.span).to_owned(),
                span: tok.span,
            }
        } else if self.at(TokenKind::Float) {
            let tok = self.bump();
            Pattern::Float {
                raw: self.text(tok.span).to_owned(),
                span: tok.span,
            }
        } else if self.at(TokenKind::Ident) {
            let tok = self.bump();
            Pattern::Ident {
                name: self.text(tok.span).to_owned(),
                span: tok.span,
            }
        } else {
            let sp = self.bump_error_node("expected range pattern bound");
            Pattern::Error { span: sp }
        }
    }

    fn parse_pattern_atom(&mut self) -> Pattern {
        match self.peek_kind() {
            TokenKind::Underscore => {
                let tok = self.bump();
                Pattern::Wildcard { span: tok.span }
            }
            TokenKind::Dot if self.peek_nth_kind(1) == TokenKind::Ident => {
                let dot = self.bump();
                let id = self.bump();
                Pattern::DotVariant {
                    name: self.text(id.span).to_owned(),
                    span: dot.span.join(id.span),
                }
            }
            TokenKind::True | TokenKind::False => {
                let tok = self.bump();
                Pattern::Bool {
                    value: tok.kind == TokenKind::True,
                    span: tok.span,
                }
            }
            TokenKind::Minus
                if matches!(self.peek_nth_kind(1), TokenKind::Int | TokenKind::Float) =>
            {
                self.parse_scalar_pattern()
            }
            TokenKind::Int => {
                let tok = self.bump();
                Pattern::Int {
                    raw: self.text(tok.span).to_owned(),
                    span: tok.span,
                }
            }
            TokenKind::Float => {
                let tok = self.bump();
                Pattern::Float {
                    raw: self.text(tok.span).to_owned(),
                    span: tok.span,
                }
            }
            TokenKind::Str => {
                let tok = self.bump();
                Pattern::Str {
                    value: unescape_string(self.text(tok.span)),
                    span: tok.span,
                }
            }
            TokenKind::RawString => {
                let tok = self.bump();
                Pattern::Str {
                    value: strip_raw_string(self.text(tok.span)).to_owned(),
                    span: tok.span,
                }
            }
            TokenKind::Ident => {
                if self.peek_nth_kind(1) == TokenKind::Dot {
                    let path = self.parse_path();
                    let sp = path.span;
                    Pattern::Path { path, span: sp }
                } else {
                    let tok = self.bump();
                    Pattern::Ident {
                        name: self.text(tok.span).to_owned(),
                        span: tok.span,
                    }
                }
            }
            TokenKind::LParen => {
                let lp = self.bump();
                let mut items = Vec::new();
                while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
                    items.push(self.parse_pattern());
                    if !self.eat_list_sep() {
                        break;
                    }
                }
                let end = self
                    .expect(TokenKind::RParen)
                    .map_or(lp.span, |t| t.span);
                Pattern::Tuple {
                    items,
                    span: lp.span.join(end),
                }
            }
            TokenKind::LBrace => self.parse_record_pattern(),
            _ => {
                let sp = self.bump_error_node("expected pattern");
                Pattern::Error { span: sp }
            }
        }
    }

    fn parse_record_pattern(&mut self) -> Pattern {
        let lb = self.bump();
        let mut fields = Vec::new();
        while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
            let (name, start) = self.expect_ident().unwrap_or_default();
            let mut end = start;
            let rename = if self.eat(TokenKind::Colon).is_some() {
                let (r, rsp) = self.expect_ident().unwrap_or_default();
                end = rsp;
                Some(r)
            } else {
                None
            };
            fields.push(RecordPatternField {
                name,
                rename,
                span: start.join(end),
            });
            if !self.eat_list_sep() {
                break;
            }
        }
        let end = self
            .expect(TokenKind::RBrace)
            .map_or(lb.span, |t| t.span);
        Pattern::Record {
            fields,
            span: lb.span.join(end),
        }
    }
}
