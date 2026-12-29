use crate::syntax::ast::{
    LayerBinding, LayerDecl, TestDecl, TestParam, TraitDecl, TraitField,
};
use crate::syntax::green::SyntaxKind;
use crate::syntax::parser::Parser;
use crate::syntax::token::TokenKind;

impl Parser<'_> {
    pub(crate) fn parse_trait_decl(&mut self) -> TraitDecl {
        self.start_node(SyntaxKind::TraitDecl);
        let kw = self.bump();
        let (name, _) = self.expect_ident().unwrap_or_default();
        let type_params = self.parse_type_params();
        let origin = self.parse_origin_opt();
        let mut fields = Vec::new();
        let mut end = kw.span;
        if self.expect(TokenKind::LBrace).is_some() {
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                self.start_node(SyntaxKind::TraitField);
                if let Some(type_kw) = self.eat(TokenKind::Type) {
                    let (tname, t_start) = self.expect_ident().unwrap_or_default();
                    let mut t_end = t_start;
                    let mut bounds = Vec::new();
                    if self.eat(TokenKind::Colon).is_some() {
                        let first = self.parse_path();
                        t_end = first.span;
                        bounds.push(first);
                        while self.eat(TokenKind::Plus).is_some() {
                            let b = self.parse_path();
                            t_end = b.span;
                            bounds.push(b);
                        }
                    }
                    fields.push(TraitField::AssocType {
                        name: tname,
                        bounds,
                        span: type_kw.span.join(t_end),
                    });
                } else if let Some(fn_kw) = self.eat(TokenKind::Fn) {
                    let (mname, _) = self.expect_ident().unwrap_or_default();
                    let params = self.parse_param_list();
                    let mut m_end = fn_kw.span;
                    let ret_ty = if self.eat(TokenKind::Arrow).is_some() {
                        let r = self.parse_type_expr();
                        m_end = r.span();
                        Some(r)
                    } else {
                        None
                    };
                    let default_body = if self.at(TokenKind::LBrace) {
                        let b = self.parse_block_expr();
                        m_end = b.span();
                        Some(b)
                    } else {
                        None
                    };
                    fields.push(TraitField::Method {
                        name: mname,
                        params,
                        ret_ty,
                        default_body,
                        span: fn_kw.span.join(m_end),
                    });
                } else {
                    let (fname, f_start) = self.expect_ident().unwrap_or_default();
                    let _ = self.expect(TokenKind::Colon);
                    let ty = self.parse_type_expr();
                    let f_end = ty.span();
                    fields.push(TraitField::Field {
                        name: fname,
                        ty,
                        span: f_start.join(f_end),
                    });
                }
                self.green.finish_node();
                let _ = self.eat(TokenKind::Semi);
                if !self.eat_list_sep() {
                    break;
                }
            }
            if let Some(rb) = self.expect(TokenKind::RBrace) {
                end = rb.span;
            }
        }
        self.green.finish_node();
        TraitDecl {
            name,
            type_params,
            origin,
            fields,
            span: kw.span.join(end),
        }
    }

    pub(crate) fn parse_layer_decl(&mut self) -> LayerDecl {
        self.start_node(SyntaxKind::LayerDecl);
        let kw = self.bump();
        let (name, _) = self.expect_ident().unwrap_or_default();
        let _ = self.expect(TokenKind::Colon);
        let trait_path = self.parse_path();
        let origin = self.parse_origin_opt();
        let mut bindings = Vec::new();
        let mut end = trait_path.span;
        if self.expect(TokenKind::LBrace).is_some() {
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                self.start_node(SyntaxKind::LayerBinding);
                if self.at(TokenKind::Fn) {
                    let decl = self.parse_fn_decl();
                    let sp = decl.span;
                    bindings.push(LayerBinding::Method {
                        decl: Box::new(decl),
                        span: sp,
                    });
                } else {
                    let _ = self.eat(TokenKind::Let);
                    let (bname, b_start) = self.expect_ident().unwrap_or_default();
                    if self.eat(TokenKind::Assign).is_none()
                        && self.eat(TokenKind::Colon).is_none()
                    {
                        self.error(
                            "expected `=` or `:` in layer binding",
                            self.peek_token().span,
                        );
                    }
                    let value = self.parse_sourced_expr();
                    let b_end = value.span();
                    bindings.push(LayerBinding::Value {
                        name: bname,
                        value,
                        span: b_start.join(b_end),
                    });
                }
                self.green.finish_node();
                let _ = self.eat(TokenKind::Semi);
                if !self.eat_list_sep() {
                    break;
                }
            }
            if let Some(rb) = self.expect(TokenKind::RBrace) {
                end = rb.span;
            }
        }
        self.green.finish_node();
        LayerDecl {
            name,
            trait_path,
            origin,
            bindings,
            span: kw.span.join(end),
        }
    }

    fn parse_test_params(&mut self) -> Vec<TestParam> {
        let mut params = Vec::new();
        if !self.at(TokenKind::LParen) {
            return params;
        }
        self.start_node(SyntaxKind::ParamList);
        let _ = self.bump();
        while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
            self.start_node(SyntaxKind::TestParam);
            let (name, start) = self.expect_ident().unwrap_or_default();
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
            self.green.finish_node();
            params.push(TestParam {
                name,
                ty,
                domain,
                span: start.join(end),
            });
            if !self.eat_list_sep() {
                break;
            }
        }
        let _ = self.expect(TokenKind::RParen);
        self.green.finish_node();
        params
    }

    pub(crate) fn parse_test_decl(&mut self) -> TestDecl {
        self.start_node(SyntaxKind::TestDecl);
        let kw = self.bump();
        let (name, _) = self.expect_string().unwrap_or_default();
        let params = self.parse_test_params();
        let origin = self.parse_origin_opt();
        let _ = self.eat_retired();
        let mut body = Vec::new();
        let mut end = kw.span;
        if self.expect(TokenKind::LBrace).is_some() {
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                let before = self.pos;
                body.push(self.parse_stmt());
                let _ = self.eat(TokenKind::Semi);
                if self.pos == before {
                    let _ = self.bump_error_node("expected statement in test");
                }
            }
            if let Some(rb) = self.expect(TokenKind::RBrace) {
                end = rb.span;
            }
        }
        self.green.finish_node();
        TestDecl {
            name,
            params,
            origin,
            body,
            span: kw.span.join(end),
        }
    }
}
