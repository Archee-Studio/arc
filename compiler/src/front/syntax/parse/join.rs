use crate::front::syntax::ast::{JoinGroupEntry, JoinKind, JoinOption, PartMember};
use crate::front::syntax::green::SyntaxKind;
use crate::front::syntax::parser::Parser;
use crate::front::syntax::span::Span;
use crate::front::syntax::token::TokenKind;

impl Parser<'_> {
    pub(crate) fn parse_part_join(&mut self) -> PartMember {
        let kw = self.bump();
        let grouped_kind = if self.is_grouped_join_on() {
            Some(JoinKind::On)
        } else if self.at(TokenKind::In) && !self.has_newline_before_next() {
            Some(JoinKind::In)
        } else {
            None
        };
        if let Some(kind) = grouped_kind {
            return self.parse_grouped_join(kw.span, kind);
        }
        let mut targets = Vec::new();
        let first = self.parse_join_expr();
        let mut end = first.span();
        targets.push(first);
        while self.eat(TokenKind::Comma).is_some() {
            let t = self.parse_join_expr();
            end = t.span();
            targets.push(t);
        }
        let mut hosts = Vec::new();
        let kind = if self.at_contextual("on") && !self.has_newline_before_next() {
            let _ = self.bump();
            end = self.parse_join_hosts(&mut hosts);
            JoinKind::On
        } else if self.at(TokenKind::In) && !self.has_newline_before_next() {
            let _ = self.bump();
            end = self.parse_join_hosts(&mut hosts);
            JoinKind::In
        } else {
            JoinKind::Chain
        };
        let (options, opt_end) = self.parse_join_options_opt(end);
        PartMember::Join {
            targets,
            kind,
            hosts,
            options,
            entries: Vec::new(),
            span: kw.span.join(opt_end),
        }
    }

    fn is_grouped_join_on(&self) -> bool {
        self.at_contextual("on")
            && !self.has_newline_before_next()
            && !self.has_newline_after_next()
            && !matches!(
                self.peek_nth_kind(1),
                TokenKind::Comma
                    | TokenKind::RBrace
                    | TokenKind::LBrace
                    | TokenKind::Semi
                    | TokenKind::Eof
            )
    }

    fn parse_grouped_join(&mut self, kw_span: Span, kind: JoinKind) -> PartMember {
        let _ = self.bump();
        let mut hosts = Vec::new();
        let mut end = self.parse_join_hosts(&mut hosts);
        let mut entries = Vec::new();
        if self.at(TokenKind::LBrace) && !self.has_newline_before_next() {
            let _ = self.bump();
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                self.start_node(SyntaxKind::JoinGroupEntry);
                let target = self.parse_join_expr();
                let t_start = target.span();
                let (options, e_end) = self.parse_join_options_opt(t_start);
                self.green.finish_node();
                entries.push(JoinGroupEntry {
                    target,
                    options,
                    span: t_start.join(e_end),
                });
                let _ = self.eat(TokenKind::Semi);
                if !self.eat_list_sep() {
                    break;
                }
            }
            if let Some(rb) = self.expect(TokenKind::RBrace) {
                end = rb.span;
            }
        }
        PartMember::Join {
            targets: Vec::new(),
            kind,
            hosts,
            options: Vec::new(),
            entries,
            span: kw_span.join(end),
        }
    }

    fn parse_join_hosts(&mut self, hosts: &mut Vec<crate::front::syntax::ast::Expr>) -> Span {
        let h = self.parse_join_expr();
        let mut end = h.span();
        hosts.push(h);
        while self.eat(TokenKind::Comma).is_some() {
            let next_h = self.parse_join_expr();
            end = next_h.span();
            hosts.push(next_h);
        }
        end
    }

    pub(crate) fn parse_join_options_opt(&mut self, fallback_end: Span) -> (Vec<JoinOption>, Span) {
        let mut options = Vec::new();
        let mut end = fallback_end;
        if self.at(TokenKind::LBrace) && !self.has_newline_before_next() {
            let _ = self.bump();
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                self.start_node(SyntaxKind::JoinOption);
                let (name, o_start) = self.expect_ident().unwrap_or_default();
                if self.eat(TokenKind::Assign).is_none() && self.eat(TokenKind::Colon).is_none() {
                    self.error("expected `=` or `:` in join option", self.peek_token().span);
                }
                let value = self.parse_expr(true);
                let o_end = value.span();
                self.green.finish_node();
                options.push(JoinOption {
                    name,
                    value,
                    span: o_start.join(o_end),
                });
                let _ = self.eat(TokenKind::Semi);
                if !self.eat_list_sep() {
                    break;
                }
            }
            if let Some(rb) = self.expect(TokenKind::RBrace) {
                end = rb.span;
            }
        }
        (options, end)
    }
}
