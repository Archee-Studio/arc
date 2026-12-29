use crate::front::syntax::ast::{Contract, ContractKind, Expr, NeedsClause, Param, PartDecl, PartMember};
use crate::front::syntax::green::SyntaxKind;
use crate::front::syntax::parser::Parser;
use crate::front::syntax::span::Span;
use crate::front::syntax::token::TokenKind;

impl Parser<'_> {
    pub(crate) fn parse_part_decl(&mut self) -> PartDecl {
        self.start_node(SyntaxKind::PartDecl);
        let kw = self.bump();
        let (name, _) = self.expect_ident().unwrap_or_default();
        let type_params = self.parse_type_params();
        let params = self.parse_param_list();
        let needs = self.parse_needs_opt();
        let (contracts, decreases) = self.parse_contracts_and_decreases();
        let (members, end) = self.parse_part_member_block();
        self.green.finish_node();
        PartDecl {
            name,
            type_params,
            params,
            needs,
            contracts,
            decreases,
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

    pub(crate) fn parse_contracts_and_decreases(&mut self) -> (Vec<Contract>, Option<Expr>) {
        let mut contracts = Vec::new();
        let mut decreases = None;
        loop {
            if self.at_contextual("decreases") {
                decreases = self.parse_decreases_opt();
                continue;
            }
            let kind = match self.peek_kind() {
                TokenKind::Requires => ContractKind::Requires,
                TokenKind::Ensures => ContractKind::Ensures,
                _ => break,
            };
            self.start_node(SyntaxKind::Contract);
            let kw = self.bump();
            let expr = self.parse_expr(false);
            let mut end = expr.span();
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
            self.green.finish_node();
            contracts.push(Contract {
                kind,
                expr,
                origin,
                message,
                span: kw.span.join(end),
            });
        }
        (contracts, decreases)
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
            TokenKind::Ident
                if self.at_contextual("proof") && self.peek_nth_kind(1) == TokenKind::Let =>
            {
                let proof_kw = self.bump();
                Some(self.parse_part_let(true, proof_kw.span))
            }
            TokenKind::Let => {
                let start = self.peek_token().span;
                Some(self.parse_part_let(false, start))
            }
            TokenKind::Port => Some(self.parse_part_port()),
            TokenKind::Solve => Some(self.parse_part_solve()),
            TokenKind::Eq => Some(self.parse_part_eq()),
            TokenKind::Rel => {
                let kw = self.bump();
                let expr = self.parse_expr(true);
                let end = expr.span();
                Some(PartMember::Rel {
                    expr,
                    span: kw.span.join(end),
                })
            }
            TokenKind::Minimize => Some(self.parse_objective(true)),
            TokenKind::Maximize => Some(self.parse_objective(false)),
            TokenKind::Connect => {
                let (from, targets, span) = self.parse_connect_clause();
                Some(PartMember::Connect {
                    from,
                    targets,
                    span,
                })
            }
            TokenKind::Join => Some(self.parse_part_join()),
            TokenKind::Invariant => Some(self.parse_part_invariant()),
            TokenKind::Case => {
                let kw = self.bump();
                let (name, _) = self.expect_ident().unwrap_or_default();
                let (members, end) = self.parse_part_member_block();
                Some(PartMember::Case {
                    name,
                    members,
                    span: kw.span.join(end),
                })
            }
            TokenKind::Ident
                if self.at_contextual("sweep") && self.peek_nth_kind(1) == TokenKind::Ident =>
            {
                Some(self.parse_part_sweep())
            }
            TokenKind::If => Some(self.parse_part_if_member()),
            TokenKind::Ident
                if matches!(self.peek_nth_kind(1), TokenKind::Colon | TokenKind::Assign) =>
            {
                let (name, start) = self.expect_ident().unwrap_or_default();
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
                Some(PartMember::Assign {
                    name,
                    ty,
                    value,
                    origin,
                    span: start.join(end),
                })
            }
            TokenKind::RBrace | TokenKind::Eof => None,
            _ => {
                let expr = self.parse_expr(true);
                let span = expr.span();
                Some(PartMember::Expr { expr, span })
            }
        };
        self.green.finish_node();
        member
    }

    fn parse_part_let(&mut self, is_proof: bool, start: Span) -> PartMember {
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
            is_proof,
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

    fn parse_part_solve(&mut self) -> PartMember {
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
        PartMember::Solve {
            name,
            ty,
            domain,
            guess,
            span: kw.span.join(end),
        }
    }

    fn parse_part_eq(&mut self) -> PartMember {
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
        PartMember::Eq {
            lhs,
            rhs,
            within,
            span: kw.span.join(end),
        }
    }

    fn parse_objective(&mut self, is_min: bool) -> PartMember {
        let kw = self.bump();
        let expr = self.parse_expr(true);
        let mut end = expr.span();
        let condition = if self.eat(TokenKind::Where).is_some() {
            let c = self.parse_expr(true);
            end = c.span();
            Some(c)
        } else {
            None
        };
        let span = kw.span.join(end);
        if is_min {
            PartMember::Minimize {
                expr,
                condition,
                span,
            }
        } else {
            PartMember::Maximize {
                expr,
                condition,
                span,
            }
        }
    }

    fn parse_part_invariant(&mut self) -> PartMember {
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
        PartMember::Invariant {
            expr,
            origin,
            message,
            span: kw.span.join(end),
        }
    }

    fn parse_part_sweep(&mut self) -> PartMember {
        let kw = self.bump();
        let (var, _) = self.expect_ident().unwrap_or_default();
        let _ = self.expect(TokenKind::In);
        let range = self.parse_expr(false);
        let step = if self.at_contextual("step") && !self.has_newline_before_next() {
            let _ = self.bump();
            Some(self.parse_expr(false))
        } else {
            None
        };
        let (members, end) = self.parse_part_member_block();
        PartMember::Sweep {
            var,
            range,
            step,
            members,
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
        | PartMember::Solve { span, .. }
        | PartMember::Eq { span, .. }
        | PartMember::Rel { span, .. }
        | PartMember::Minimize { span, .. }
        | PartMember::Maximize { span, .. }
        | PartMember::Connect { span, .. }
        | PartMember::Join { span, .. }
        | PartMember::Invariant { span, .. }
        | PartMember::Case { span, .. }
        | PartMember::Sweep { span, .. }
        | PartMember::If { span, .. }
        | PartMember::Assign { span, .. }
        | PartMember::Expr { span, .. } => *span,
    }
}
