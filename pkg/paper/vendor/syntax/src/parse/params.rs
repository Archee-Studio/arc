use super::{Parsed, Parser};
use crate::ast::{Const, Field, Input, Member};
use crate::lexer::TokenKind;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ConstVis {
    Private,
    Exported,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ConstKind {
    Let,
    Seal,
}

impl Parser<'_> {
    pub(super) fn part_params(&mut self) -> Parsed<Vec<Member>> {
        if !self.eat("(") {
            return Ok(Vec::new());
        }
        let prev_nest = self.nest;
        self.nest += 1;
        let open = self.last();
        let mut params = Vec::new();
        loop {
            self.lines();
            if self.eat(")") {
                break;
            }
            if *self.peek() == TokenKind::End {
                self.nest = prev_nest;
                return self.fail(
                    open,
                    "this `(` in the part header is never closed",
                    "add the missing `)` before `{`",
                );
            }
            let input = match self.read_param() {
                Ok(input) => input,
                Err(stop) => {
                    self.nest = prev_nest;
                    return Err(stop);
                }
            };
            params.push(Member::In(input));
            self.lines();
            if !self.eat(",") {
                if !self.eat(")") {
                    let span = self.span();
                    let found = self.found();
                    self.nest = prev_nest;
                    return self.fail(
                        span,
                        format!("expected `,` or `)`, found {found}"),
                        "separate part parameters with commas",
                    );
                }
                break;
            }
        }
        self.nest = prev_nest;
        Ok(params)
    }

    fn read_param(&mut self) -> Parsed<Input> {
        let name = self.name("a parameter name")?;
        let kind = if self.eat(":") {
            Some(self.name("a kind such as length, angle or text")?)
        } else {
            None
        };
        let value = if self.eat("=") {
            Some(self.value())
        } else {
            None
        };
        if kind.is_none() && value.is_none() {
            let text = name.text.clone();
            return self.fail(
                name.span,
                format!("parameter `{text}` has no kind and no default"),
                format!("write `{text}: length` or `{text} = 10 mm`"),
            );
        }
        let origin = self.origin()?;
        if let (Some(origin), None) = (&origin, &value) {
            let (text, word) = (&name.text, origin.basis.text());
            return self.fail(
                origin.span,
                format!("parameter `{text}` has no value that is {word}"),
                format!("write `{text} = ... {word} \"...\"`"),
            );
        }
        Ok(Input {
            name,
            kind,
            value,
            origin,
        })
    }

    pub(super) fn is_seal_member(&mut self) -> bool {
        matches!(self.peek(), TokenKind::Word(word) if word == "seal")
            && matches!(
                self.tokens.get(self.at + 1).map(|t| &t.kind),
                Some(TokenKind::Word(_))
            )
    }

    pub(super) fn parse_seal_member(&mut self) -> Parsed<Member> {
        self.step();
        let name = self.name("a name after `seal`")?;
        if !self.eat("=") {
            let span = self.span();
            let found = self.found();
            return self.fail(
                span,
                format!("expected `=`, found {found}"),
                format!("write `seal {} = ...`", name.text),
            );
        }
        let value = self.value();
        let origin = self.origin()?;
        Ok(Member::Seal(Field {
            name,
            value,
            origin,
        }))
    }

    pub(super) fn parse_top_consts(
        &mut self,
        vis: ConstVis,
        kind: ConstKind,
    ) -> Parsed<Vec<Const>> {
        let mut out = Vec::new();
        loop {
            let name = self.name("a constant name")?;
            if !self.eat("=") {
                let span = self.span();
                let found = self.found();
                let kw = match kind {
                    ConstKind::Seal => "seal",
                    ConstKind::Let => "let",
                };
                return self.fail(
                    span,
                    format!("expected `=`, found {found}"),
                    format!("write `{kw} {} = ...`", name.text),
                );
            }
            let value = self.value();
            let origin = self.origin()?;
            out.push(Const {
                field: Field {
                    name,
                    value,
                    origin,
                },
                exported: vis == ConstVis::Exported,
                sealed: kind == ConstKind::Seal,
            });
            if !self.eat(",") {
                break;
            }
            self.lines();
        }
        self.end()?;
        Ok(out)
    }

    pub(super) fn parse_export(&mut self, file: &mut crate::ast::File) -> Parsed<()> {
        if self.word("part") {
            let part = self.part(super::header::PartVisibility::Exported)?;
            file.parts.push(part);
            return Ok(());
        }
        if self.word("let") {
            let consts = self.parse_top_consts(ConstVis::Exported, ConstKind::Let)?;
            file.consts.extend(consts);
            return Ok(());
        }
        if self.word("seal") {
            let consts = self.parse_top_consts(ConstVis::Exported, ConstKind::Seal)?;
            file.consts.extend(consts);
            return Ok(());
        }
        let span = self.span();
        let found = self.found();
        self.fail(
            span,
            format!("expected `part`, `let`, or `seal` after `export`, found {found}"),
            "write `export part NAME { ... }`, `export let NAME = ...`, or `export seal NAME = ...`",
        )
    }
}
