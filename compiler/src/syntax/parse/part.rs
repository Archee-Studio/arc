use crate::syntax::ast::{Contract, ContractKind, NeedsClause, Origin, Param, PartDecl, PartMember};
use crate::syntax::green::SyntaxKind;
use crate::syntax::parser::Parser;
use crate::syntax::span::Span;
use crate::syntax::token::TokenKind;

impl Parser<'_> {
    pub(crate) fn parse_part_decl(&mut self) -> PartDecl {
        self.start_node(SyntaxKind::PartDecl);
        let kw = self.bump();
        let (name, _) = self.expect_ident().unwrap_or_default();
        let type_params = self.parse_type_params();
        let params = self.parse_param_list();
        let origin = self.parse_origin_opt();
        let needs = self.parse_needs_opt();
        let contracts = self.parse_contracts();
        let (members, end) = self.parse_part_member_block();
        self.green.finish_node();
        PartDecl {
            name,
            type_params,
            params,
            origin,
            needs,
            contracts,
            members,
            span: kw.span.join(end),
        }
    }

    pub(crate) fn parse_param_list(&mut self) -> Vec<Param> {
        self.start_node(SyntaxKind::ParamList);
        let mut params = Vec::new();
        if self.expect(TokenKind::LParen).is_some() {
            while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
                self.start_node(SyntaxKind::Param);
                let (name, p_start) = self.expect_ident().unwrap_or_default();
                let _ = self.expect(TokenKind::Colon);
                let ty = self.parse_type_expr();
                let mut p_end = ty.span();
                let default = if self.eat(TokenKind::Assign).is_some() {
                    let e = self.parse_expr(true);
                    p_end = e.span();
                    Some(e)
                } else {
                    None
                };
                let origin = self.parse_origin_opt();
                if let Some(ref o) = origin {
                    p_end = o.span;
                }
                self.green.finish_node();
                params.push(Param {
                    name,
                    ty,
                    default,
                    origin,
                    span: p_start.join(p_end),
                });
                if !self.eat_list_sep() {
                    break;
                }
            }
            let _ = self.expect(TokenKind::RParen);
        }
        self.green.finish_node();
        params
    }

    pub(crate) fn parse_needs_opt(&mut self) -> Option<NeedsClause> {
        if !self.at(TokenKind::Needs) {
            return None;
        }
        self.start_node(SyntaxKind::NeedsClause);
        let kw = self.bump();
        let mut items = Vec::new();
        let mut end = kw.span;
        if self.expect(TokenKind::LBrace).is_some() {
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                items.push(self.parse_path());
                if !self.eat_list_sep() {
                    break;
                }
            }
            if let Some(rb) = self.expect(TokenKind::RBrace) {
                end = rb.span;
            }
        }
        self.green.finish_node();
        Some(NeedsClause {
            items,
            span: kw.span.join(end),
        })
    }

    pub(crate) fn parse_contract(&mut self) -> Contract {
        let kw = self.bump();
        self.parse_contract_after(kw.span)
    }

    pub(crate) fn parse_contract_after(&mut self, start: Span) -> Contract {
        self.start_node(SyntaxKind::Contract);
        let from = self.pos;
        let expr = self.parse_expr(false);
        let promise = self.names_result(from);
        let (origin, message, end) = self.parse_rule_tail(expr.span());
        self.green.finish_node();
        Contract {
            kind: if promise {
                ContractKind::Ensures
            } else {
                ContractKind::Requires
            },
            expr,
            origin,
            message,
            span: start.join(end),
        }
    }

    fn names_result(&self, from: usize) -> bool {
        let used = self.tokens.get(from..self.pos).unwrap_or_default();
        let mut before = None;
        used.iter().filter(|tok| !tok.kind.is_trivia()).any(|tok| {
            let field = before.replace(tok.kind) == Some(TokenKind::Dot);
            !field && tok.kind == TokenKind::Ident && self.text(tok.span) == "result"
        })
    }

    pub(crate) fn parse_rule_tail(
        &mut self,
        mut end: Span,
    ) -> (Option<Origin>, Option<String>, Span) {
        let origin = self.parse_origin_opt();
        if let Some(ref o) = origin {
            end = o.span;
        }
        let message = if self.eat(TokenKind::Comma).is_some() {
            let (m, sp) = self.expect_string().unwrap_or_else(|| (String::new(), end));
            end = sp;
            Some(m)
        } else {
            None
        };
        (origin, message, end)
    }

    fn parse_part_member(&mut self) -> Option<PartMember> {
        if self.at(TokenKind::At) {
            let attrs = self.parse_attrs();
            let attr_start = attrs.first().map_or(self.peek_token().span, |a| a.span);
            let inner = self.parse_part_member()?;
            let inner_span = part_member_span(&inner);
            return Some(PartMember::Attributed {
                attrs,
                member: Box::new(inner),
                span: attr_start.join(inner_span),
            });
        }
        self.start_node(SyntaxKind::PartMember);
        let member = match self.peek_kind() {
            TokenKind::Let => {
                let start = self.peek_token().span;
                Some(self.parse_part_let(start))
            }
            TokenKind::Port => Some(self.parse_part_port()),
            TokenKind::Join => Some(self.parse_part_join()),
            TokenKind::Require => {
                let kw = self.bump();
                Some(self.parse_part_require(kw.span))
            }
            TokenKind::If => Some(self.parse_part_if_member()),
            TokenKind::Ident
                if matches!(self.peek_nth_kind(1), TokenKind::Colon | TokenKind::Assign) =>
            {
                Some(self.parse_part_field())
            }
            TokenKind::RBrace | TokenKind::Eof => None,
            _ => {
                if let Some((word, span)) = self.eat_retired() {
                    self.green.finish_node();
                    return match word.as_str() {
                        "invariant" | "eq" | "rel" => Some(self.parse_part_require(span)),
                        _ => self.parse_part_member(),
                    };
                }
                let expr = self.parse_expr(true);
                let span = expr.span();
                Some(PartMember::Expr { expr, span })
            }
        };
        self.green.finish_node();
        member
    }

    fn parse_part_require(&mut self, start: Span) -> PartMember {
        let expr = self.parse_expr(true);
        let (origin, message, end) = self.parse_rule_tail(expr.span());
        PartMember::Require {
            expr,
            origin,
            message,
            span: start.join(end),
        }
    }

    fn parse_part_field(&mut self) -> PartMember {
        let (name, start) = self.expect_ident().unwrap_or_default();
        let ty = if self.eat(TokenKind::Colon).is_some() {
            Some(self.parse_type_expr())
        } else {
            None
        };
        if let Some(ref known) = ty
            && !self.at(TokenKind::Assign)
        {
            let mut end = known.span();
            let domain = if self.eat(TokenKind::In).is_some() {
                let range = self.parse_expr(true);
                end = range.span();
                Some(range)
            } else {
                None
            };
            let origin = self.parse_origin_opt();
            if let Some(ref o) = origin {
                end = o.span;
            }
            return PartMember::Unknown {
                name,
                ty: known.clone(),
                domain,
                origin,
                span: start.join(end),
            };
        }
        let _ = self.expect(TokenKind::Assign);
        let value = self.parse_expr(true);
        let mut end = value.span();
        let origin = self.parse_origin_opt();
        if let Some(ref o) = origin {
            end = o.span;
        }
        PartMember::Assign {
            name,
            ty,
            value,
            origin,
            span: start.join(end),
        }
    }

    fn parse_part_let(&mut self, start: Span) -> PartMember {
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
        PartMember::Let {
            name,
            pattern,
            ty,
            value,
            origin,
            span: start.join(end),
        }
    }

    fn parse_part_port(&mut self) -> PartMember {
        let kw = self.bump();
        let (name, _) = self.expect_ident().unwrap_or_default();
        let _ = self.expect(TokenKind::Colon);
        let path = self.parse_path();
        let mut end = path.span;
        let mut args = Vec::new();
        if self.eat(TokenKind::LParen).is_some() {
            while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
                args.push(self.parse_expr(true));
                if !self.eat_list_sep() {
                    break;
                }
            }
            if let Some(rp) = self.expect(TokenKind::RParen) {
                end = rp.span;
            }
        }
        PartMember::Port {
            name,
            path,
            args,
            span: kw.span.join(end),
        }
    }

    fn parse_part_if_member(&mut self) -> PartMember {
        let kw = self.bump();
        let cond = self.parse_expr(false);
        let (then_members, mut end) = self.parse_part_member_block();
        let else_members = if self.eat(TokenKind::Else).is_some() {
            if self.at(TokenKind::If) {
                self.start_node(SyntaxKind::PartMember);
                let nested = self.parse_part_if_member();
                self.green.finish_node();
                end = part_member_span(&nested);
                vec![nested]
            } else {
                let (ems, e_end) = self.parse_part_member_block();
                end = e_end;
                ems
            }
        } else {
            Vec::new()
        };
        PartMember::If {
            cond,
            then_members,
            else_members,
            span: kw.span.join(end),
        }
    }

    fn parse_part_member_block(&mut self) -> (Vec<PartMember>, Span) {
        let start = self.peek_token().span;
        let mut end = start;
        let mut members = Vec::new();
        if self.expect(TokenKind::LBrace).is_some() {
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                let before = self.pos;
                if let Some(m) = self.parse_part_member() {
                    members.push(m);
                } else {
                    self.sync_to_member_or_rbrace();
                    if self.pos == before
                        && !self.at(TokenKind::RBrace)
                        && !self.at(TokenKind::Eof)
                    {
                        let _ = self.bump_error_node("expected member in block");
                    }
                }
                let _ = self.eat(TokenKind::Semi);
            }
            if let Some(rb) = self.expect(TokenKind::RBrace) {
                end = rb.span;
            }
        }
        (members, end)
    }
}

const fn part_member_span(m: &PartMember) -> Span {
    match m {
        PartMember::Attributed { span, .. }
        | PartMember::Let { span, .. }
        | PartMember::Port { span, .. }
        | PartMember::Unknown { span, .. }
        | PartMember::Join { span, .. }
        | PartMember::Require { span, .. }
        | PartMember::If { span, .. }
        | PartMember::Assign { span, .. }
        | PartMember::Expr { span, .. } => *span,
    }
}
