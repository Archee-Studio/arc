use crate::front::syntax::ast::{ConnectEndpoint, Pattern, Stmt};
use crate::front::syntax::green::SyntaxKind;
use crate::front::syntax::parser::Parser;
use crate::front::syntax::span::Span;
use crate::front::syntax::token::TokenKind;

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

    pub(crate) fn parse_connect_clause(&mut self) -> (ConnectEndpoint, Vec<ConnectEndpoint>, Span) {
        let kw = self.bump();
        let from = self.parse_connect_endpoint();
        let _ = self.expect(TokenKind::Arrow);
        let mut targets = Vec::new();
        let end = if self.eat(TokenKind::LBracket).is_some() {
            while !self.at(TokenKind::RBracket) && !self.at(TokenKind::Eof) {
                targets.push(self.parse_connect_endpoint());
                if !self.eat_list_sep() {
                    break;
                }
            }
            self.expect(TokenKind::RBracket)
                .map_or(from.span, |t| t.span)
        } else {
            let target = self.parse_connect_endpoint();
            let sp = target.span;
            targets.push(target);
            sp
        };
        (from, targets, kw.span.join(end))
    }

    fn parse_connect_endpoint(&mut self) -> ConnectEndpoint {
        self.start_node(SyntaxKind::ConnectEndpoint);
        let path = self.parse_path();
        let mut end = path.span;
        let anchor = if self.eat(TokenKind::Hash).is_some() {
            let (a, asp) = self.expect_ident().unwrap_or_default();
            end = asp;
            Some(a)
        } else {
            None
        };
        let index = if self.eat(TokenKind::LBracket).is_some() {
            let idx = self.parse_expr(true);
            end = self
                .expect(TokenKind::RBracket)
                .map_or(idx.span(), |t| t.span);
            Some(idx)
        } else {
            None
        };
        self.green.finish_node();
        ConnectEndpoint {
            span: path.span.join(end),
            path,
            index,
            anchor,
        }
    }

    pub(crate) fn parse_stmt(&mut self) -> Stmt {
        match self.peek_kind() {
            TokenKind::Ident
                if self.at_contextual("proof") && self.peek_nth_kind(1) == TokenKind::Let =>
            {
                let proof_kw = self.bump();
                self.parse_stmt_let(true, proof_kw.span)
            }
            TokenKind::Let => {
                let start = self.peek_token().span;
                self.parse_stmt_let(false, start)
            }
            TokenKind::Eq => {
                let kw = self.bump();
                let lhs = self.parse_expr_no_eq();
                let _ = self.expect(TokenKind::EqEq);
                let rhs = self.parse_expr(true);
                let mut end = rhs.span();
                let within = if self.at_contextual("within") && !self.has_newline_before_next() {
                    let _ = self.bump();
                    let w = self.parse_expr(true);
                    end = w.span();
                    Some(w)
                } else {
                    None
                };
                Stmt::Eq {
                    lhs,
                    rhs,
                    within,
                    span: kw.span.join(end),
                }
            }
            TokenKind::Rel => {
                let kw = self.bump();
                let expr = self.parse_expr(true);
                let end = expr.span();
                Stmt::Rel {
                    expr,
                    span: kw.span.join(end),
                }
            }
            TokenKind::Connect => {
                let (from, targets, span) = self.parse_connect_clause();
                Stmt::Connect {
                    from,
                    targets,
                    span,
                }
            }
            TokenKind::Invariant => {
                let kw = self.bump();
                let expr = self.parse_expr(true);
                let mut end = expr.span();
                let origin = self.parse_origin_opt();
                if let Some(ref o) = origin {
                    end = o.span;
                }
                let message = if self.eat(TokenKind::Comma).is_some() {
                    let (m, sp) = self.expect_string().unwrap_or_default();
                    end = sp;
                    Some(m)
                } else {
                    None
                };
                Stmt::Invariant {
                    expr,
                    origin,
                    message,
                    span: kw.span.join(end),
                }
            }
            TokenKind::Solve => {
                let kw = self.bump();
                let (name, _) = self.expect_ident().unwrap_or_default();
                let _ = self.expect(TokenKind::Colon);
                let ty = self.parse_type_expr();
                let mut end = ty.span();
                let domain = if self.eat(TokenKind::In).is_some() {
                    let e = self.parse_expr(true);
                    end = e.span();
                    Some(e)
                } else {
                    None
                };
                let guess = if self.at_contextual("guess") && !self.has_newline_before_next() {
                    let _ = self.bump();
                    let g = self.parse_expr(true);
                    end = g.span();
                    Some(g)
                } else {
                    None
                };
                Stmt::Solve {
                    name,
                    ty,
                    domain,
                    guess,
                    span: kw.span.join(end),
                }
            }
            _ => {
                let expr = self.parse_expr(true);
                let span = expr.span();
                Stmt::Expr { expr, span }
            }
        }
    }

    fn parse_stmt_let(&mut self, is_proof: bool, start: Span) -> Stmt {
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
            is_proof,
            name,
            pattern,
            ty,
            value,
            origin,
            span: start.join(end),
        }
    }
}
