use crate::front::syntax::ast::{Expr, LambdaParam, MatchArm, Path, QuantifierKind, StructFieldInit};
use crate::front::syntax::green::SyntaxKind;
use crate::front::syntax::parser::Parser;
use crate::front::syntax::token::TokenKind;

impl Parser<'_> {
    pub(crate) fn parse_struct_lit(&mut self, target: Path) -> Expr {
        self.start_node(SyntaxKind::StructExpr);
        let _ = self.bump();
        let mut fields = Vec::new();
        let mut spread = None;
        let mut end = target.span;
        while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
            if self.eat(TokenKind::DotDot).is_some() {
                let s = self.parse_expr(true);
                end = s.span();
                spread = Some(Box::new(s));
                let _ = self.eat(TokenKind::Comma);
                break;
            }
            self.start_node(SyntaxKind::StructField);
            let (name, f_start) = self.expect_ident().unwrap_or_default();
            let mut f_end = f_start;
            let value = if self.eat(TokenKind::Colon).is_some() {
                let e = self.parse_expr(true);
                f_end = e.span();
                Some(e)
            } else {
                None
            };
            self.green.finish_node();
            fields.push(StructFieldInit {
                name,
                value,
                span: f_start.join(f_end),
            });
            if !self.eat_list_sep() {
                break;
            }
        }
        if let Some(rb) = self.expect(TokenKind::RBrace) {
            end = rb.span;
        }
        self.green.finish_node();
        Expr::StructLit {
            span: target.span.join(end),
            target,
            fields,
            spread,
        }
    }

    pub(crate) fn parse_paren_or_tuple(&mut self) -> Expr {
        let lp = self.bump();
        if let Some(rp) = self.eat(TokenKind::RParen) {
            return Expr::Tuple {
                items: Vec::new(),
                span: lp.span.join(rp.span),
            };
        }
        let first = self.parse_expr(true);
        if self.eat(TokenKind::Comma).is_none() {
            let end = self
                .expect(TokenKind::RParen)
                .map_or(first.span(), |t| t.span);
            return Expr::Paren {
                inner: Box::new(first),
                span: lp.span.join(end),
            };
        }
        let mut items = vec![first];
        while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
            items.push(self.parse_expr(true));
            if !self.eat_list_sep() {
                break;
            }
        }
        let end = self
            .expect(TokenKind::RParen)
            .map_or(lp.span, |t| t.span);
        Expr::Tuple {
            items,
            span: lp.span.join(end),
        }
    }

    pub(crate) fn parse_list_expr(&mut self) -> Expr {
        self.start_node(SyntaxKind::ListExpr);
        let lb = self.bump();
        let mut items = Vec::new();
        while !self.at(TokenKind::RBracket) && !self.at(TokenKind::Eof) {
            items.push(self.parse_expr(true));
            if !self.eat_list_sep() {
                break;
            }
        }
        let end = self
            .expect(TokenKind::RBracket)
            .map_or(lb.span, |t| t.span);
        self.green.finish_node();
        Expr::List {
            items,
            span: lb.span.join(end),
        }
    }

    pub(crate) fn parse_provide_expr(&mut self) -> Expr {
        self.start_node(SyntaxKind::ProvideExpr);
        let kw = self.bump();
        let mut layers = Vec::new();
        if self.expect(TokenKind::LBrace).is_some() {
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                layers.push(self.parse_path());
                let had_sep = self.eat(TokenKind::Plus).is_some() || self.eat_list_sep();
                if !had_sep {
                    break;
                }
            }
            let _ = self.expect(TokenKind::RBrace);
        }
        let body = self.parse_block_expr();
        let end = body.span();
        self.green.finish_node();
        Expr::Provide {
            layers,
            body: Box::new(body),
            span: kw.span.join(end),
        }
    }

    pub(crate) fn parse_if_expr(&mut self) -> Expr {
        self.start_node(SyntaxKind::IfExpr);
        let kw = self.bump();
        let cond = self.parse_expr(false);
        let then_branch = self.parse_block_expr();
        let mut end = then_branch.span();
        let else_branch = if self.eat(TokenKind::Else).is_some() {
            let e = if self.at(TokenKind::If) {
                self.parse_if_expr()
            } else {
                self.parse_block_expr()
            };
            end = e.span();
            Some(Box::new(e))
        } else {
            None
        };
        self.green.finish_node();
        Expr::If {
            cond: Box::new(cond),
            then_branch: Box::new(then_branch),
            else_branch,
            span: kw.span.join(end),
        }
    }

    pub(crate) fn parse_match_expr(&mut self) -> Expr {
        self.start_node(SyntaxKind::MatchExpr);
        let kw = self.bump();
        let scrutinee = self.parse_expr(false);
        let mut arms = Vec::new();
        let mut end = scrutinee.span();
        if self.expect(TokenKind::LBrace).is_some() {
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                self.start_node(SyntaxKind::MatchArm);
                let pattern = self.parse_pattern();
                let p_start = pattern.span();
                let guard = if self.eat(TokenKind::If).is_some() {
                    Some(self.parse_expr(false))
                } else {
                    None
                };
                let _ = self.expect(TokenKind::FatArrow);
                let body = self.parse_expr(true);
                let b_end = body.span();
                self.green.finish_node();
                arms.push(MatchArm {
                    pattern,
                    guard,
                    body,
                    span: p_start.join(b_end),
                });
                if !self.eat_list_sep() {
                    break;
                }
            }
            if let Some(rb) = self.expect(TokenKind::RBrace) {
                end = rb.span;
            }
        }
        self.green.finish_node();
        Expr::Match {
            scrutinee: Box::new(scrutinee),
            arms,
            span: kw.span.join(end),
        }
    }

    pub(crate) fn parse_for_expr(&mut self) -> Expr {
        self.start_node(SyntaxKind::ForExpr);
        let kw = self.bump();
        let (var, pattern) = self.parse_binding_target();
        let _ = self.expect(TokenKind::In);
        let iter = self.parse_expr(false);
        let filter = if self.eat(TokenKind::Where).is_some() {
            Some(Box::new(self.parse_expr(false)))
        } else {
            None
        };
        let body = self.parse_block_expr();
        let end = body.span();
        self.green.finish_node();
        Expr::For {
            var,
            pattern,
            iter: Box::new(iter),
            filter,
            body: Box::new(body),
            span: kw.span.join(end),
        }
    }

    pub(crate) fn parse_quantifier_expr(&mut self) -> Expr {
        self.start_node(SyntaxKind::QuantifierExpr);
        let kw = self.bump();
        let kind = if kw.kind == TokenKind::Forall {
            QuantifierKind::Forall
        } else {
            QuantifierKind::Exists
        };
        let (var, _) = self.expect_ident().unwrap_or_default();
        let _ = self.expect(TokenKind::In);
        let iter = self.parse_expr(false);
        let filter = if self.eat(TokenKind::Where).is_some() {
            Some(Box::new(self.parse_expr(false)))
        } else {
            None
        };
        let body = self.parse_block_expr();
        let end = body.span();
        self.green.finish_node();
        Expr::Quantifier {
            kind,
            var,
            iter: Box::new(iter),
            filter,
            body: Box::new(body),
            span: kw.span.join(end),
        }
    }

    pub(crate) fn parse_lambda_expr(&mut self) -> Expr {
        self.start_node(SyntaxKind::LambdaExpr);
        let start = self.peek_token().span;
        let mut params = Vec::new();
        if self.eat(TokenKind::OrOr).is_none() {
            let _ = self.expect(TokenKind::Pipe);
            while !self.at(TokenKind::Pipe) && !self.at(TokenKind::Eof) {
                let (name, p_start) = self.expect_ident().unwrap_or_default();
                let mut p_end = p_start;
                let ty = if self.eat(TokenKind::Colon).is_some() {
                    let t = self.parse_type_expr();
                    p_end = t.span();
                    Some(t)
                } else {
                    None
                };
                params.push(LambdaParam {
                    name,
                    ty,
                    span: p_start.join(p_end),
                });
                if !self.eat_list_sep() {
                    break;
                }
            }
            let _ = self.expect(TokenKind::Pipe);
        }
        let body = self.parse_expr(true);
        let end = body.span();
        self.green.finish_node();
        Expr::Lambda {
            params,
            body: Box::new(body),
            span: start.join(end),
        }
    }
}
