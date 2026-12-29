use crate::syntax::ast::{Pattern, Stmt};
use crate::syntax::parser::Parser;
use crate::syntax::span::Span;
use crate::syntax::token::TokenKind;

impl Parser<'_> {
    pub(crate) fn parse_binding_target(&mut self) -> (String, Option<Pattern>) {
        if matches!(self.peek_kind(), TokenKind::LParen | TokenKind::LBrace) {
            let pat = self.parse_pattern();
            (String::new(), Some(pat))
        } else {
            let (name, _) = self.expect_ident().unwrap_or_default();
            (name, None)
        }
    }

    pub(crate) fn parse_stmt(&mut self) -> Stmt {
        match self.peek_kind() {
            TokenKind::Let => {
                let start = self.peek_token().span;
                self.parse_stmt_let(start)
            }
            TokenKind::Require => {
                let kw = self.bump();
                self.parse_stmt_require(kw.span)
            }
            _ => {
                if let Some((word, span)) = self.eat_retired() {
                    return match word.as_str() {
                        "invariant" | "eq" | "rel" => self.parse_stmt_require(span),
                        _ => self.parse_stmt(),
                    };
                }
                let expr = self.parse_sourced_expr();
                let span = expr.span();
                Stmt::Expr { expr, span }
            }
        }
    }

    fn parse_stmt_require(&mut self, start: Span) -> Stmt {
        let expr = self.parse_expr(true);
        let (origin, message, end) = self.parse_rule_tail(expr.span());
        Stmt::Require {
            expr,
            origin,
            message,
            span: start.join(end),
        }
    }

    fn parse_stmt_let(&mut self, start: Span) -> Stmt {
        let _ = self.bump();
        let (name, pattern) = self.parse_binding_target();
        let ty = if self.eat(TokenKind::Colon).is_some() {
            Some(self.parse_type_expr())
        } else {
            None
        };
        let _ = self.expect(TokenKind::Assign);
        let value = self.parse_expr(true);
        let mut end = value.span();
        let origin = self.parse_origin_opt();
        if let Some(ref o) = origin {
            end = o.span;
        }
        Stmt::Let {
            name,
            pattern,
            ty,
            value,
            origin,
            span: start.join(end),
        }
    }
}
