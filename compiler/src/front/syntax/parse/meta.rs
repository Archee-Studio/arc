use crate::front::syntax::ast::{
    AttrArg, Attribute, Origin, OriginKind, OriginMetaField, OriginTarget, TypeParam, Visibility,
};
use crate::front::syntax::green::SyntaxKind;
use crate::front::syntax::parser::Parser;
use crate::front::syntax::token::TokenKind;

impl Parser<'_> {
    pub(crate) fn collect_inner_docs(&self) -> Vec<String> {
        let mut docs = Vec::new();
        let mut i = self.pos;
        while let Some(tok) = self.tokens.get(i).copied() {
            match tok.kind {
                TokenKind::InnerDocComment => {
                    let raw = tok.span.slice(self.source);
                    let body = raw.strip_prefix("//!").unwrap_or(raw);
                    let trimmed = body.strip_prefix(' ').unwrap_or(body);
                    docs.push(trimmed.to_owned());
                }
                TokenKind::Whitespace | TokenKind::Newline | TokenKind::LineComment => {}
                _ => break,
            }
            i = i.saturating_add(1);
        }
        docs
    }

    pub(crate) fn collect_preceding_docs(&self) -> Vec<String> {
        let mut docs = Vec::new();
        let mut i = self.pos;
        let mut blank_after_doc = false;
        while let Some(tok) = self.tokens.get(i).copied() {
            match tok.kind {
                TokenKind::DocComment => {
                    if blank_after_doc {
                        docs.clear();
                        blank_after_doc = false;
                    }
                    let raw = tok.span.slice(self.source);
                    let body = raw.strip_prefix("///").unwrap_or(raw);
                    let trimmed = body.strip_prefix(' ').unwrap_or(body);
                    docs.push(trimmed.to_owned());
                }
                TokenKind::Newline => {
                    if !docs.is_empty()
                        && let Some(prev) = i.checked_sub(1).and_then(|k| self.tokens.get(k))
                        && prev.kind == TokenKind::Newline
                    {
                        blank_after_doc = true;
                    }
                }
                TokenKind::Whitespace | TokenKind::LineComment | TokenKind::InnerDocComment => {}
                _ => break,
            }
            i = i.saturating_add(1);
        }
        docs
    }

    pub(crate) fn parse_attrs(&mut self) -> Vec<Attribute> {
        let mut attrs = Vec::new();
        while self.at(TokenKind::At) {
            self.start_node(SyntaxKind::Attr);
            let at = self.bump();
            let (name, nsp) = self.expect_ident().unwrap_or_else(|| (String::new(), at.span));
            let mut end = nsp;
            let mut args = Vec::new();
            if self.eat(TokenKind::LParen).is_some() {
                while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
                    self.start_node(SyntaxKind::AttrArg);
                    let arg_start = self.peek_token().span;
                    let arg_name = if self.at(TokenKind::Ident)
                        && self.peek_nth_kind(1) == TokenKind::Colon
                    {
                        let (k, _) = self.expect_ident().unwrap_or_default();
                        let _ = self.bump();
                        Some(k)
                    } else {
                        None
                    };
                    let value = self.parse_expr(true);
                    let arg_end = value.span();
                    self.green.finish_node();
                    args.push(AttrArg {
                        name: arg_name,
                        value,
                        span: arg_start.join(arg_end),
                    });
                    if !self.eat_list_sep() {
                        break;
                    }
                }
                if let Some(rp) = self.expect(TokenKind::RParen) {
                    end = rp.span;
                }
            }
            self.green.finish_node();
            attrs.push(Attribute {
                name,
                args,
                span: at.span.join(end),
            });
        }
        attrs
    }

    pub(crate) fn parse_visibility(&mut self) -> (Visibility, crate::front::syntax::span::Span) {
        let start = self.peek_token().span;
        if self.eat(TokenKind::Pub).is_none() {
            return (Visibility::Private, start);
        }
        if self.at(TokenKind::LParen) {
            let t1 = self.peek_nth_token(1);
            let t2 = self.peek_nth_kind(2);
            if t1.kind == TokenKind::Ident && self.text(t1.span) == "pkg" && t2 == TokenKind::RParen
            {
                let _ = self.bump();
                let _ = self.bump();
                let rp = self.bump();
                return (Visibility::Pkg, start.join(rp.span));
            }
        }
        (Visibility::Pub, start)
    }

    pub(crate) fn parse_type_params(&mut self) -> Vec<TypeParam> {
        if !self.at(TokenKind::Lt) {
            return Vec::new();
        }
        let mut params = Vec::new();
        let _ = self.bump();
        while !self.at(TokenKind::Gt) && !self.at(TokenKind::Eof) {
            self.start_node(SyntaxKind::TypeParam);
            let (name, start) = self.expect_ident().unwrap_or_default();
            let mut end = start;
            let mut bounds = Vec::new();
            if self.eat(TokenKind::Colon).is_some() {
                let first = self.parse_path();
                end = first.span;
                bounds.push(first);
                while self.eat(TokenKind::Plus).is_some() {
                    let b = self.parse_path();
                    end = b.span;
                    bounds.push(b);
                }
            }
            self.green.finish_node();
            params.push(TypeParam {
                name,
                bounds,
                span: start.join(end),
            });
            if !self.eat_list_sep() {
                break;
            }
        }
        let _ = self.expect(TokenKind::Gt);
        params
    }

    pub(crate) fn parse_decreases_opt(&mut self) -> Option<crate::front::syntax::ast::Expr> {
        if !self.at_contextual("decreases") {
            return None;
        }
        self.start_node(SyntaxKind::Decreases);
        let _ = self.bump();
        let expr = self.parse_expr(false);
        self.green.finish_node();
        Some(expr)
    }

    pub(crate) fn parse_origin_opt(&mut self) -> Option<Origin> {
        let kind = match self.peek_kind() {
            TokenKind::Given => OriginKind::Given,
            TokenKind::Measured => OriginKind::Measured,
            TokenKind::Assumed => OriginKind::Assumed,
            TokenKind::Per => OriginKind::Per,
            _ => return None,
        };
        self.start_node(SyntaxKind::Origin);
        let kw = self.bump();
        let (target, mut end) = if kind == OriginKind::Per && self.at(TokenKind::LBracket) {
            let _ = self.bump();
            let mut cites = Vec::new();
            while !self.at(TokenKind::RBracket) && !self.at(TokenKind::Eof) {
                let (s, _) = self.expect_string().unwrap_or_default();
                cites.push(s);
                if !self.eat_list_sep() {
                    break;
                }
            }
            let rb = self.expect(TokenKind::RBracket).map_or(kw.span, |t| t.span);
            (OriginTarget::MultiText(cites), rb)
        } else if kind == OriginKind::Per
            && !matches!(self.peek_kind(), TokenKind::Str | TokenKind::RawString)
        {
            let expr = self.parse_expr(false);
            let sp = expr.span();
            (OriginTarget::Expr(Box::new(expr)), sp)
        } else {
            let (source, str_span) = self
                .expect_string()
                .unwrap_or_else(|| (String::new(), kw.span));
            (OriginTarget::Text(source), str_span)
        };
        let digest = if self.at(TokenKind::At) && !self.has_newline_before_next() {
            let _ = self.bump();
            let d = self.parse_expr(false);
            end = d.span();
            Some(Box::new(d))
        } else {
            None
        };
        let mut meta = Vec::new();
        if self.at(TokenKind::LParen) && !self.has_newline_before_next() {
            let _ = self.bump();
            while !self.at(TokenKind::RParen) && !self.at(TokenKind::Eof) {
                self.start_node(SyntaxKind::OriginMeta);
                let (key, k_start) = self.expect_ident().unwrap_or_default();
                if self.eat(TokenKind::Colon).is_none() && self.eat(TokenKind::Assign).is_none() {
                    self.error(
                        "expected `:` or `=` in provenance metadata",
                        self.peek_token().span,
                    );
                }
                let value = self.parse_expr(true);
                let v_end = value.span();
                self.green.finish_node();
                meta.push(OriginMetaField {
                    key,
                    value,
                    span: k_start.join(v_end),
                });
                if !self.eat_list_sep() {
                    break;
                }
            }
            if let Some(rp) = self.expect(TokenKind::RParen) {
                end = rp.span;
            }
        }
        self.green.finish_node();
        Some(Origin {
            kind,
            target,
            digest,
            meta,
            span: kw.span.join(end),
        })
    }
}
