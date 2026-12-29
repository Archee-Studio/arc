use crate::syntax::ast::{
    EnumDecl, File, FnDecl, Item, ItemKind, PortDecl, PortField, TypeDecl,
    TypeExpr, UseDecl, UseItem, UseTarget, Visibility,
};
use crate::syntax::green::SyntaxKind;
use crate::syntax::parser::Parser;
use crate::syntax::token::TokenKind;

impl Parser<'_> {
    pub(crate) fn parse_file(&mut self) -> File {
        let start = self.peek_token().span;
        let module_docs = self.collect_inner_docs();
        let mut items = Vec::new();
        while !self.at(TokenKind::Eof) {
            let before = self.pos;
            if let Some(item) = self.parse_item(items.is_empty()) {
                items.push(item);
            } else {
                self.sync_to_item();
                if self.pos == before && !self.at(TokenKind::Eof) {
                    let _ = self.bump_error_node("unexpected token at top level");
                }
            }
        }
        let end = self.eof_token().span;
        File {
            module_docs,
            items,
            span: start.join(end),
        }
    }

    fn parse_item(&mut self, first: bool) -> Option<Item> {
        let docs = self.collect_preceding_docs();
        let attrs = self.parse_attrs();
        let attr_start = attrs.first().map(|a| a.span);
        let (visibility, vis_start) = self.parse_visibility();
        let start = attr_start.unwrap_or(vis_start);
        let is_private = visibility == Visibility::Private;
        let kind = match self.peek_kind() {
            TokenKind::Use => ItemKind::Use(self.parse_use_decl(visibility)),
            TokenKind::Ident if first && is_private && self.at_manifest("package") => {
                ItemKind::Package(self.parse_manifest_decl(SyntaxKind::PackageDecl))
            }
            TokenKind::Ident if first && is_private && self.at_manifest("workspace") => {
                ItemKind::Workspace(self.parse_manifest_decl(SyntaxKind::WorkspaceDecl))
            }
            TokenKind::Part => ItemKind::Part(self.parse_part_decl()),
            TokenKind::Port => ItemKind::Port(self.parse_port_decl()),
            TokenKind::Fn => ItemKind::Fn(self.parse_fn_decl()),
            TokenKind::Type => ItemKind::Type(self.parse_type_decl()),
            TokenKind::Enum => ItemKind::Enum(self.parse_enum_decl()),
            TokenKind::Trait => ItemKind::Trait(self.parse_trait_decl()),
            TokenKind::Layer => ItemKind::Layer(self.parse_layer_decl()),
            TokenKind::Test => ItemKind::Test(self.parse_test_decl()),
            _ => {
                if self.eat_retired().is_some() {
                    return None;
                }
                if !is_private {
                    self.error("expected declaration after `pub`", vis_start);
                } else {
                    self.expected("item");
                }
                return None;
            }
        };
        let end = match &kind {
            ItemKind::Use(d) => d.span,
            ItemKind::Package(d) | ItemKind::Workspace(d) => d.span,
            ItemKind::Part(d) => d.span,
            ItemKind::Port(d) => d.span,
            ItemKind::Fn(d) => d.span,
            ItemKind::Type(d) => d.span,
            ItemKind::Enum(d) => d.span,
            ItemKind::Trait(d) => d.span,
            ItemKind::Layer(d) => d.span,
            ItemKind::Test(d) => d.span,
        };
        Some(Item {
            docs,
            attrs,
            visibility,
            kind,
            span: start.join(end),
        })
    }

    fn at_manifest(&self, word: &str) -> bool {
        self.at_contextual(word)
            && (self.peek_nth_kind(1) == TokenKind::LBrace
                || (self.peek_nth_kind(1) == TokenKind::Ident
                    && self.peek_nth_kind(2) == TokenKind::LBrace))
    }

    fn parse_use_decl(&mut self, visibility: Visibility) -> UseDecl {
        self.start_node(SyntaxKind::UseDecl);
        let kw = self.bump();
        let path = self.parse_path();
        let mut end = path.span;
        let target = if self.at(TokenKind::Dot) && self.peek_nth_kind(1) == TokenKind::LBrace {
            let _ = self.bump();
            let _ = self.bump();
            let mut items = Vec::new();
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                self.start_node(SyntaxKind::UseItem);
                let (name, span) = self.expect_ident().unwrap_or_default();
                self.green.finish_node();
                items.push(UseItem { name, span });
                if !self.eat_list_sep() {
                    break;
                }
            }
            if let Some(rb) = self.expect(TokenKind::RBrace) {
                end = rb.span;
            }
            UseTarget::Group(items)
        } else {
            UseTarget::Plain
        };
        let _ = self.eat(TokenKind::Semi);
        self.green.finish_node();
        UseDecl {
            visibility,
            path,
            target,
            span: kw.span.join(end),
        }
    }

    fn parse_port_decl(&mut self) -> PortDecl {
        self.start_node(SyntaxKind::PortDecl);
        let kw = self.bump();
        let (name, _) = self.expect_ident().unwrap_or_default();
        let mut fields = Vec::new();
        let mut end = kw.span;
        if self.expect(TokenKind::LBrace).is_some() {
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                self.start_node(SyntaxKind::PortField);
                let (fname, f_start) = self.expect_ident().unwrap_or_default();
                let _ = self.expect(TokenKind::Colon);
                let ty = self.parse_type_expr();
                let mut f_end = ty.span();
                let default = if self.eat(TokenKind::Assign).is_some() {
                    let e = self.parse_expr(true);
                    f_end = e.span();
                    Some(e)
                } else {
                    None
                };
                self.green.finish_node();
                fields.push(PortField {
                    name: fname,
                    ty,
                    default,
                    span: f_start.join(f_end),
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
        self.green.finish_node();
        PortDecl {
            name,
            fields,
            span: kw.span.join(end),
        }
    }

    pub(crate) fn parse_fn_decl(&mut self) -> FnDecl {
        self.start_node(SyntaxKind::FnDecl);
        let kw = self.bump();
        let (name, _) = self.expect_ident().unwrap_or_default();
        let type_params = self.parse_type_params();
        let params = self.parse_param_list();
        let ret_ty = if self.eat(TokenKind::Arrow).is_some() {
            Some(self.parse_type_expr())
        } else {
            None
        };
        let origin = self.parse_origin_opt();
        let needs = self.parse_needs_opt();
        let contracts = self.parse_contracts();
        let body = self.parse_block_expr();
        let end = body.span();
        self.green.finish_node();
        FnDecl {
            name,
            type_params,
            params,
            ret_ty,
            origin,
            needs,
            contracts,
            body,
            span: kw.span.join(end),
        }
    }

    fn parse_type_decl(&mut self) -> TypeDecl {
        self.start_node(SyntaxKind::TypeDecl);
        let kw = self.bump();
        let (name, _) = self.expect_ident().unwrap_or_default();
        let type_params = self.parse_type_params();
        let _ = self.expect(TokenKind::Assign);
        let first = if self.at(TokenKind::LParen) {
            self.peek_nth_token(1).kind
        } else {
            self.peek_kind()
        };
        let ty = if matches!(first, TokenKind::Int | TokenKind::Float) {
            let value = self.parse_expr(true);
            let span = value.span();
            TypeExpr::Measure {
                value: Box::new(value),
                span,
            }
        } else {
            self.parse_type_expr()
        };
        let mut end = ty.span();
        let refinement = if self.eat(TokenKind::Require).is_some() {
            let e = self.parse_expr(true);
            end = e.span();
            Some(e)
        } else {
            None
        };
        let _ = self.eat(TokenKind::Semi);
        self.green.finish_node();
        TypeDecl {
            name,
            type_params,
            ty,
            refinement,
            span: kw.span.join(end),
        }
    }

    fn parse_enum_decl(&mut self) -> EnumDecl {
        self.start_node(SyntaxKind::EnumDecl);
        let kw = self.bump();
        let (name, _) = self.expect_ident().unwrap_or_default();
        let mut variants = Vec::new();
        let mut end = kw.span;
        if self.expect(TokenKind::LBrace).is_some() {
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                if let Some((v, _)) = self.expect_ident() {
                    variants.push(v);
                } else {
                    break;
                }
                if !self.eat_list_sep() {
                    break;
                }
            }
            if let Some(rb) = self.expect(TokenKind::RBrace) {
                end = rb.span;
            }
        }
        self.green.finish_node();
        EnumDecl {
            name,
            variants,
            span: kw.span.join(end),
        }
    }
}
