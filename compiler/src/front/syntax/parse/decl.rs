use crate::front::syntax::ast::{
    EnumDecl, File, FnDecl, Header, Item, ItemKind, PortDecl, PortField, SemVer, TypeDecl,
    UnitDecl, UseDecl, UseItem, UseTarget, Visibility,
};
use crate::front::syntax::green::SyntaxKind;
use crate::front::syntax::parser::Parser;
use crate::front::syntax::span::Span;
use crate::front::syntax::token::TokenKind;

impl Parser<'_> {
    pub(crate) fn parse_file(&mut self) -> File {
        let start = self.peek_token().span;
        let mut module_docs = self.collect_inner_docs();
        let header = if self.at(TokenKind::Arcl) {
            Some(self.parse_header())
        } else {
            None
        };
        if header.is_some() {
            module_docs.extend(self.collect_inner_docs());
        }
        let mut items = Vec::new();
        while !self.at(TokenKind::Eof) {
            let before = self.pos;
            if let Some(item) = self.parse_item() {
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
            header,
            module_docs,
            items,
            span: start.join(end),
        }
    }

    fn parse_header(&mut self) -> Header {
        self.start_node(SyntaxKind::Header);
        let kw = self.bump();
        let (major, minor, ver_start) = if self.at(TokenKind::Float) {
            let tok = self.bump();
            let raw = self.text(tok.span).replace('_', "");
            match raw.split_once('.') {
                Some((maj_s, min_s)) => {
                    let maj = maj_s.parse::<u32>().unwrap_or_else(|err| {
                        self.error(format!("invalid semver major: {err}"), tok.span);
                        0
                    });
                    let min = min_s.parse::<u32>().unwrap_or_else(|err| {
                        self.error(format!("invalid semver minor: {err}"), tok.span);
                        0
                    });
                    (maj, min, tok.span)
                }
                None => {
                    self.error("expected semver major.minor.patch", tok.span);
                    (0, 0, tok.span)
                }
            }
        } else {
            let (maj, sp) = self.parse_semver_part();
            let _ = self.expect(TokenKind::Dot);
            let (min, _) = self.parse_semver_part();
            (maj, min, sp)
        };
        let _ = self.expect(TokenKind::Dot);
        let (patch, patch_span) = self.parse_semver_part();
        let ver_span = ver_start.join(patch_span);
        self.green.finish_node();
        Header {
            version: SemVer {
                major,
                minor,
                patch,
                span: ver_span,
            },
            span: kw.span.join(ver_span),
        }
    }

    fn parse_semver_part(&mut self) -> (u32, Span) {
        if self.at(TokenKind::Int) {
            let tok = self.bump();
            let raw = self.text(tok.span).replace('_', "");
            match raw.parse::<u32>() {
                Ok(n) => (n, tok.span),
                Err(_) => {
                    self.error("invalid semver component", tok.span);
                    (0, tok.span)
                }
            }
        } else {
            let sp = self.peek_token().span;
            self.error("expected semver integer", sp);
            (0, sp)
        }
    }

    fn parse_item(&mut self) -> Option<Item> {
        let docs = self.collect_preceding_docs();
        let attrs = self.parse_attrs();
        let attr_start = attrs.first().map(|a| a.span);
        let (visibility, vis_start) = self.parse_visibility();
        let start = attr_start.unwrap_or(vis_start);
        let is_private = visibility == Visibility::Private;
        let kind = match self.peek_kind() {
            TokenKind::Use => ItemKind::Use(self.parse_use_decl(visibility)),
            TokenKind::Package if is_private => {
                ItemKind::Package(self.parse_manifest_decl(SyntaxKind::PackageDecl))
            }
            TokenKind::Workspace if is_private => {
                ItemKind::Workspace(self.parse_manifest_decl(SyntaxKind::WorkspaceDecl))
            }
            TokenKind::Unit => ItemKind::Unit(self.parse_unit_decl()),
            TokenKind::Part => ItemKind::Part(self.parse_part_decl()),
            TokenKind::Port => ItemKind::Port(self.parse_port_decl()),
            TokenKind::Fn => ItemKind::Fn(self.parse_fn_decl()),
            TokenKind::Type => ItemKind::Type(self.parse_type_decl()),
            TokenKind::Enum => ItemKind::Enum(self.parse_enum_decl()),
            TokenKind::Trait => ItemKind::Trait(self.parse_trait_decl()),
            TokenKind::Layer => ItemKind::Layer(self.parse_layer_decl()),
            TokenKind::Invariant => ItemKind::Invariant(self.parse_invariant_decl()),
            TokenKind::Prop => ItemKind::Prop(self.parse_prop_decl()),
            TokenKind::Spec => ItemKind::Spec(self.parse_spec_decl()),
            TokenKind::Test => ItemKind::Test(self.parse_test_decl()),
            _ => {
                if !is_private {
                    self.error("expected declaration after `pub`", vis_start);
                } else {
                    self.error(
                        format!("expected item, found {}", self.peek_kind().describe()),
                        self.peek_token().span,
                    );
                }
                return None;
            }
        };
        let end = match &kind {
            ItemKind::Use(d) => d.span,
            ItemKind::Package(d) | ItemKind::Workspace(d) => d.span,
            ItemKind::Unit(d) => d.span,
            ItemKind::Part(d) => d.span,
            ItemKind::Port(d) => d.span,
            ItemKind::Fn(d) => d.span,
            ItemKind::Type(d) => d.span,
            ItemKind::Enum(d) => d.span,
            ItemKind::Trait(d) => d.span,
            ItemKind::Layer(d) => d.span,
            ItemKind::Invariant(d) => d.span,
            ItemKind::Prop(d) => d.span,
            ItemKind::Spec(d) => d.span,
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

    fn parse_use_decl(&mut self, visibility: Visibility) -> UseDecl {
        self.start_node(SyntaxKind::UseDecl);
        let kw = self.bump();
        let path = self.parse_path();
        let mut end = path.span;
        let target = if self.eat(TokenKind::As).is_some() {
            let (alias, sp) = self.expect_ident().unwrap_or_default();
            end = sp;
            UseTarget::Alias(alias)
        } else if self.at(TokenKind::Dot) && self.peek_nth_kind(1) == TokenKind::LBrace {
            let _ = self.bump();
            let _ = self.bump();
            let mut items = Vec::new();
            while !self.at(TokenKind::RBrace) && !self.at(TokenKind::Eof) {
                self.start_node(SyntaxKind::UseItem);
                let (name, item_start) = self.expect_ident().unwrap_or_default();
                let mut item_end = item_start;
                let alias = if self.eat(TokenKind::As).is_some() {
                    let (a, sp) = self.expect_ident().unwrap_or_default();
                    item_end = sp;
                    Some(a)
                } else {
                    None
                };
                self.green.finish_node();
                items.push(UseItem {
                    name,
                    alias,
                    span: item_start.join(item_end),
                });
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

    fn parse_unit_decl(&mut self) -> UnitDecl {
        self.start_node(SyntaxKind::UnitDecl);
        let kw = self.bump();
        let (name, _) = self.expect_ident().unwrap_or_default();
        let _ = self.expect(TokenKind::Assign);
        let value = self.parse_expr(true);
        let end = value.span();
        let _ = self.eat(TokenKind::Semi);
        self.green.finish_node();
        UnitDecl {
            name,
            value,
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
        let needs = self.parse_needs_opt();
        let (contracts, decreases) = self.parse_contracts_and_decreases();
        let body = self.parse_block_expr();
        let end = body.span();
        self.green.finish_node();
        FnDecl {
            name,
            type_params,
            params,
            ret_ty,
            needs,
            contracts,
            decreases,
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
        let ty = self.parse_type_expr();
        let mut end = ty.span();
        let refinement = if self.eat(TokenKind::Where).is_some() {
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
