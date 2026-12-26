use super::{Parsed, Parser};
use crate::ast::{EnumDecl, Name, SpecDecl, SpecField};
use crate::lexer::TokenKind;

impl Parser<'_> {
    pub(super) fn parse_enum_decl(&mut self) -> Parsed<EnumDecl> {
        let start = self.last();
        let name = self.name("an enum name")?;
        self.lines();
        let open = self.span();
        self.need("{", "open the enum variants with `{`")?;
        let mut variants: Vec<Name> = Vec::new();
        loop {
            self.lines();
            if self.eat("}") {
                break;
            }
            if *self.peek() == TokenKind::End {
                return self.fail(open, "this `{` is never closed", "add the missing `}`");
            }
            let variant = self.name("a variant name")?;
            if variants
                .iter()
                .any(|existing| existing.text == variant.text)
            {
                return self.fail(
                    variant.span,
                    format!(
                        "variant `{}` is listed twice in enum `{}`",
                        variant.text, name.text
                    ),
                    "keep one copy of each variant",
                );
            }
            variants.push(variant);
            if !self.eat(",") && !self.is("}") && *self.peek() != TokenKind::Newline {
                let span = self.span();
                let found = self.found();
                return self.fail(
                    span,
                    format!("expected `,` or `}}`, found {found}"),
                    "separate enum variants with commas or new lines",
                );
            }
        }
        if variants.is_empty() {
            return self.fail(
                name.span,
                format!("enum `{}` has no variants", name.text),
                "list at least one variant inside `{ ... }`",
            );
        }
        let span = start.to(self.last());
        self.end()?;
        Ok(EnumDecl {
            name,
            variants,
            span,
        })
    }

    pub(super) fn parse_spec_decl(&mut self) -> Parsed<SpecDecl> {
        let start = self.last();
        let name = self.name("a spec name")?;
        self.lines();
        let open = self.span();
        self.need("{", "open the spec fields with `{`")?;
        let mut fields: Vec<SpecField> = Vec::new();
        loop {
            self.lines();
            if self.eat("}") {
                break;
            }
            if *self.peek() == TokenKind::End {
                return self.fail(open, "this `{` is never closed", "add the missing `}`");
            }
            let field_name = self.name("a field name")?;
            if fields
                .iter()
                .any(|existing| existing.name.text == field_name.text)
            {
                return self.fail(
                    field_name.span,
                    format!(
                        "field `{}` is listed twice in spec `{}`",
                        field_name.text, name.text
                    ),
                    "keep one copy of each field",
                );
            }
            self.need(":", "write spec fields as `name: kind`")?;
            let kind = self.name("a kind such as length, angle, number or text")?;
            let field_span = field_name.span.to(kind.span);
            fields.push(SpecField {
                name: field_name,
                kind,
                span: field_span,
            });
            if !self.eat(",") && !self.is("}") && *self.peek() != TokenKind::Newline {
                let span = self.span();
                let found = self.found();
                return self.fail(
                    span,
                    format!("expected `,` or `}}`, found {found}"),
                    "separate spec fields with commas or new lines",
                );
            }
        }
        let span = start.to(self.last());
        self.end()?;
        Ok(SpecDecl { name, fields, span })
    }

    pub(super) fn parse_implements(&mut self) -> Parsed<Vec<Name>> {
        if !self.word("implements") {
            return Ok(Vec::new());
        }
        let mut specs = Vec::new();
        loop {
            let spec = self.name("a spec name after `implements`")?;
            specs.push(spec);
            if !self.eat(",") {
                break;
            }
        }
        Ok(specs)
    }
}
