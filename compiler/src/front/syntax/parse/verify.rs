use crate::front::syntax::ast::{
    InvariantDecl, LayerBinding, LayerDecl, PropDecl, PropParam, SpecDecl, SpecInvariant, TestDecl,
    TraitDecl, TraitField,
};
use crate::front::syntax::green::SyntaxKind;
use crate::front::syntax::parser::Parser;
use crate::front::syntax::token::TokenKind;

impl Parser<'_> {
    pub(crate) fn parse_trait_decl(&mut self) -> TraitDecl {
        self.start_node(SyntaxKind::TraitDecl);
        let kw = self.bump();
        let (name, _) = self.expect_ident().unwrap_or_default();
        let type_params = self.parse_type_params();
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
                    let value = self.parse_expr(true);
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
            bindings,
            span: kw.span.join(end),
        }
    }

    pub(crate) fn parse_invariant_decl(&mut self) -> InvariantDecl {
        self.start_node(SyntaxKind::InvariantDecl);
        let kw = self.bump();
        let (name, _) = self.expect_ident().unwrap_or_default();
        let params = self.parse_param_list();
        let origin = self.parse_origin_opt();
        let body = self.parse_block_expr();
        let end = body.span();
        self.green.finish_node();
        InvariantDecl {
            name,
            params,
            origin,
            body,
            span: kw.span.join(end),
        }
    }

    pub(crate) fn parse_prop_decl(&mut self) -> PropDecl {
        self.start_node(SyntaxKind::PropDecl);
        let kw = self.bump();
        let (name, _) = self.expect_ident().unwrap_or_default();
        let mut params = Vec::new();
        self.start_node(SyntaxKind::ParamList);
        if self.expect(TokenKind::LParen).is_some() {
            while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
                self.start_node(SyntaxKind::PropParam);
                let (pname, p_start) = self.expect_ident().unwrap_or_default();
                let _ = self.expect(TokenKind::Colon);
                let ty = self.parse_type_expr();
                let mut p_end = ty.span();
                let domain = if self.eat(TokenKind::In).is_some() {
                    let e = self.parse_expr(true);
                    p_end = e.span();
                    Some(e)
                } else {
                    None
                };
                self.green.finish_node();
                params.push(PropParam {
                    name: pname,
                    ty,
                    domain,
                    span: p_start.join(p_end),
                });
                if !self.eat_list_sep() {
                    break;
                }
            }
            let _ = self.expect(TokenKind::RParen);
        }
        self.green.finish_node();
        let origin = self.parse_origin_opt();
        let body = self.parse_block_expr();
        let end = body.span();
        self.green.finish_node();
        PropDecl {
            name,
            params,
            origin,
            body,
            span: kw.span.join(end),
        }
    }

    pub(crate) fn parse_spec_decl(&mut self) -> SpecDecl {
        self.start_node(SyntaxKind::SpecDecl);
        let kw = self.bump();
        let (name, _) = self.expect_ident().unwrap_or_default();
        let header_origin = self.parse_origin_opt();
        let mut origin = None;
        let mut invariants = Vec::new();
        let mut end = kw.span;
        if self.expect(TokenKind::LBrace).is_some() {
            origin = self.parse_origin_opt();
            let _ = self.eat(TokenKind::Semi);
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                if self.at(TokenKind::Invariant) {
                    self.start_node(SyntaxKind::SpecInvariant);
                    let ikw = self.bump();
                    let expr = self.parse_expr(true);
                    let mut i_end = expr.span();
                    let inv_origin = self.parse_origin_opt();
                    if let Some(ref o) = inv_origin {
                        i_end = o.span;
                    }
                    let message = if self.eat(TokenKind::Comma).is_some() {
                        let (m, sp) = self.expect_string().unwrap_or_default();
                        i_end = sp;
                        Some(m)
                    } else {
                        None
                    };
                    self.green.finish_node();
                    invariants.push(SpecInvariant {
                        expr,
                        origin: inv_origin,
                        message,
                        span: ikw.span.join(i_end),
                    });
                    let _ = self.eat(TokenKind::Semi);
                } else {
                    let _ = self.bump_error_node("expected `invariant` inside `spec`");
                }
            }
            if let Some(rb) = self.expect(TokenKind::RBrace) {
                end = rb.span;
            }
        }
        self.green.finish_node();
        SpecDecl {
            name,
            header_origin,
            origin,
            invariants,
            span: kw.span.join(end),
        }
    }

    pub(crate) fn parse_test_decl(&mut self) -> TestDecl {
        self.start_node(SyntaxKind::TestDecl);
        let kw = self.bump();
        let (name, _) = self.expect_string().unwrap_or_default();
        let params = if self.at(TokenKind::LParen) {
            self.parse_param_list()
        } else {
            Vec::new()
        };
        let expect_fail = if self.at_contextual("expect_fail") {
            let _ = self.bump();
            true
        } else {
            false
        };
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
            expect_fail,
            body,
            span: kw.span.join(end),
        }
    }
}
