use crate::syntax::ast::Contract;
use crate::syntax::parser::Parser;
use crate::syntax::span::Span;
use crate::syntax::token::TokenKind;

pub(crate) fn new_form(word: &str) -> Option<&'static str> {
    Some(match word {
        "arcl" => "the `arcl` line is gone; `edition` in `package.arcl` says it",
        "as" => "`as` is gone; write the full path when names clash, and leave a value in its own unit",
        "unit" => "`unit X = v` is now `type X = v`",
        "requires" => "`requires` is now `require`",
        "ensures" => "`ensures` is now `require`; name `result` to promise something about the output",
        "invariant" => "`invariant` is now `require`",
        "spec" => "`spec X { ... }` is now `part X() { require ... }`",
        "prop" => "`prop x(a: T in r) { ... }` is now `test \"x\" (a: T in r) { ... }`",
        "solve" => "`solve x: T in r` is now `x: T in r`",
        "eq" => "`eq a == b` is now `require a == b`",
        "rel" => "`rel` is now `require`",
        "connect" => "`connect a -> b` is now `join a, b`",
        "where" => "`where` is now `require` after a type and `if` in a `for`",
        "given" => "`given \"s\"` is now `per given(\"s\")`",
        "measured" => "`measured \"s\"` is now `per measured(\"s\")`",
        "assumed" => "`assumed \"s\"` is now `per assumed(\"s\")`",
        "forall" => "`forall x in xs { e }` is now `all(for x in xs { e })`",
        "exists" => "`exists x in xs { e }` is now `any(for x in xs { e })`",
        "case" => "`case` is gone; write one part for each case",
        "sweep" => "`sweep x in r { ... }` is gone; use `for x in r { ... }`",
        "minimize" => "`minimize` is gone; compare the choices in a `for`",
        "maximize" => "`maximize` is gone; compare the choices in a `for`",
        "guess" => "`guess` is gone; an unknown starts from the middle of its range",
        "within" => "`within` is gone; write the tolerance on the value",
        "step" => "`step` is gone; compute the values in a `for`",
        "decreases" => "`decreases` is gone; a guard on the recursion says it",
        "expect_fail" => "`expect_fail` is gone; test that the rule is false",
        "proof" => "`proof let` is now `let`",
        _ => return None,
    })
}

pub(crate) fn ends_a_value(word: &str) -> bool {
    matches!(
        word,
        "on" | "as"
            | "where"
            | "given"
            | "measured"
            | "assumed"
            | "requires"
            | "ensures"
            | "guess"
            | "within"
            | "step"
            | "decreases"
    )
}

impl Parser<'_> {
    fn retired_here(&self) -> Option<&'static str> {
        let tok = self.peek_token();
        (tok.kind == TokenKind::Ident)
            .then(|| new_form(self.text(tok.span)))
            .flatten()
    }

    pub(crate) fn expected(&mut self, what: &str) {
        let found = self.peek_token();
        let say = self.retired_here().map_or_else(
            || format!("expected {what}, found {}", found.kind.describe()),
            str::to_owned,
        );
        self.error(say, found.span);
    }

    pub(crate) fn eat_retired(&mut self) -> Option<(String, Span)> {
        let say = self.retired_here()?;
        if self.has_newline_after_next() {
            return None;
        }
        let word = self.peek_token();
        let next = self.peek_nth_token(1);
        let starts = match next.kind {
            TokenKind::Ident
            | TokenKind::Int
            | TokenKind::Float
            | TokenKind::Str
            | TokenKind::RawString
            | TokenKind::Bang
            | TokenKind::SelfKw
            | TokenKind::True
            | TokenKind::False
            | TokenKind::Let
            | TokenKind::Match
            | TokenKind::If => true,
            TokenKind::LParen | TokenKind::Minus => next.span.start > word.span.end,
            _ => false,
        };
        if !starts {
            return None;
        }
        self.error(say, word.span);
        let name = self.text(word.span).to_owned();
        let _ = self.bump();
        Some((name, word.span))
    }

    pub(crate) fn parse_contracts(&mut self) -> Vec<Contract> {
        let mut contracts = Vec::new();
        loop {
            if self.at(TokenKind::Require) {
                contracts.push(self.parse_contract());
            } else if let Some((word, _)) = self.eat_retired() {
                if matches!(word.as_str(), "requires" | "ensures") {
                    contracts.push(self.parse_contract_after(self.peek_token().span));
                } else {
                    let _ = self.parse_expr(false);
                }
            } else {
                return contracts;
            }
        }
    }
}
