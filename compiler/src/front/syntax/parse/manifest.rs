use crate::front::syntax::ast::{ManifestDecl, ManifestField, StandardPin, ViewRecipe};
use crate::front::syntax::green::SyntaxKind;
use crate::front::syntax::parser::Parser;
use crate::front::syntax::token::TokenKind;

impl Parser<'_> {
    pub(crate) fn parse_manifest_decl(&mut self, node_kind: SyntaxKind) -> ManifestDecl {
        self.start_node(node_kind);
        let kw = self.bump();
        let name = if self.at(TokenKind::Ident) {
            Some(self.expect_ident().unwrap_or_default().0)
        } else {
            None
        };
        let mut fields = Vec::new();
        let mut standards = Vec::new();
        let mut views = Vec::new();
        let mut end = kw.span;
        if self.expect(TokenKind::LBrace).is_some() {
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                let before = self.pos;
                if self.at_contextual("standards") && self.peek_nth_kind(1) == TokenKind::LBrace {
                    standards.extend(self.parse_standards_block());
                } else if self.at_contextual("views") && self.peek_nth_kind(1) == TokenKind::LBrace
                {
                    views.extend(self.parse_views_block());
                } else {
                    fields.push(self.parse_manifest_field());
                }
                let _ = self.eat(TokenKind::Comma);
                let _ = self.eat(TokenKind::Semi);
                if self.pos == before {
                    let _ = self.bump_error_node("expected manifest field");
                }
            }
            if let Some(rb) = self.expect(TokenKind::RBrace) {
                end = rb.span;
            }
        }
        self.green.finish_node();
        ManifestDecl {
            name,
            fields,
            standards,
            views,
            span: kw.span.join(end),
        }
    }

    fn parse_manifest_field(&mut self) -> ManifestField {
        self.start_node(SyntaxKind::ManifestField);
        let _ = self.eat(TokenKind::Let);
        let (key, f_start) = self.expect_ident().unwrap_or_default();
        if self.eat(TokenKind::Colon).is_none() && self.eat(TokenKind::Assign).is_none() {
            self.error(
                "expected `:` or `=` in manifest field",
                self.peek_token().span,
            );
        }
        let value = self.parse_expr(true);
        let f_end = value.span();
        self.green.finish_node();
        ManifestField {
            key,
            value,
            span: f_start.join(f_end),
        }
    }

    fn parse_standards_block(&mut self) -> Vec<StandardPin> {
        let mut pins = Vec::new();
        let _ = self.bump();
        if self.expect(TokenKind::LBrace).is_none() {
            return pins;
        }
        while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
            let before = self.pos;
            self.start_node(SyntaxKind::StandardPin);
            let (authority, p_start) = match self.peek_kind() {
                TokenKind::Str | TokenKind::RawString => {
                    self.expect_string().unwrap_or_default()
                }
                _ => self.expect_ident().unwrap_or_default(),
            };
            let code = if matches!(self.peek_kind(), TokenKind::Int | TokenKind::Ident)
                && !self.has_newline_before_next()
            {
                let tok = self.bump();
                Some(self.text(tok.span).to_owned())
            } else {
                None
            };
            if self.eat(TokenKind::Assign).is_none() && self.eat(TokenKind::Colon).is_none() {
                self.error(
                    "expected `=` or `:` in standards entry",
                    self.peek_token().span,
                );
            }
            let edition = self.parse_expr(true);
            let p_end = edition.span();
            self.green.finish_node();
            pins.push(StandardPin {
                authority,
                code,
                edition,
                span: p_start.join(p_end),
            });
            let _ = self.eat(TokenKind::Comma);
            let _ = self.eat(TokenKind::Semi);
            if self.pos == before {
                let _ = self.bump_error_node("expected standard pin");
            }
        }
        let _ = self.expect(TokenKind::RBrace);
        pins
    }

    fn parse_views_block(&mut self) -> Vec<ViewRecipe> {
        let mut recipes = Vec::new();
        let _ = self.bump();
        if self.expect(TokenKind::LBrace).is_none() {
            return recipes;
        }
        while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
            let before = self.pos;
            self.start_node(SyntaxKind::ViewRecipe);
            let (name, v_start) = self.expect_ident().unwrap_or_default();
            let mut fields = Vec::new();
            let mut v_end = v_start;
            if self.expect(TokenKind::LBrace).is_some() {
                while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                    let inner_before = self.pos;
                    fields.push(self.parse_manifest_field());
                    let _ = self.eat(TokenKind::Comma);
                    let _ = self.eat(TokenKind::Semi);
                    if self.pos == inner_before {
                        let _ = self.bump_error_node("expected view field");
                    }
                }
                if let Some(rb) = self.expect(TokenKind::RBrace) {
                    v_end = rb.span;
                }
            }
            self.green.finish_node();
            recipes.push(ViewRecipe {
                name,
                fields,
                span: v_start.join(v_end),
            });
            let _ = self.eat(TokenKind::Comma);
            let _ = self.eat(TokenKind::Semi);
            if self.pos == before {
                let _ = self.bump_error_node("expected view recipe");
            }
        }
        let _ = self.expect(TokenKind::RBrace);
        recipes
    }
}
