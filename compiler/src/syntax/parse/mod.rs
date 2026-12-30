pub(crate) mod decl;
pub(crate) mod expr;
pub(crate) mod expr_forms;
pub(crate) mod expr_ops;
pub(crate) mod join;
pub(crate) mod manifest;
pub(crate) mod meta;
pub(crate) mod part;
pub(crate) mod pattern;
pub(crate) mod stmt;
pub(crate) mod ty;
pub(crate) mod layer;

use crate::syntax::ast::{Contract, Expr, Path};
use crate::syntax::error::{ParseError, ParseOutput};
use crate::syntax::green::{GreenBuilder, SyntaxKind};
use crate::syntax::lexer::lex;
use crate::syntax::span::Span;
use crate::syntax::token::{Token, TokenKind};

pub fn parse(source: &str) -> ParseOutput {
    let mut parser = Parser::new(source);
    let file = parser.parse_file();
    parser.flush_trivia();
    let green = parser.green.finish();
    ParseOutput {
        file,
        green,
        errors: parser.errors,
    }
}

pub fn parse_expr_str(source: &str) -> (Expr, Vec<ParseError>) {
    let mut parser = Parser::new(source);
    let expr = parser.parse_expr(true);
    if !parser.at(TokenKind::Eof) {
        let tok = parser.peek_token();
        parser.error(
            format!("unexpected trailing token {}", tok.kind.describe()),
            tok.span,
        );
    }
    (expr, parser.errors)
}

pub(crate) struct Parser<'a> {
    pub(crate) source: &'a str,
    pub(crate) tokens: Vec<Token>,
    pub(crate) pos: usize,
    pub(crate) green: GreenBuilder,
    pub(crate) errors: Vec<ParseError>,
}

impl<'a> Parser<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        let tokens = lex(source);
        Self {
            source,
            tokens,
            pos: 0,
            green: GreenBuilder::new(SyntaxKind::SourceFile),
            errors: Vec::new(),
        }
    }

    pub(crate) fn eof_token(&self) -> Token {
        Token::new(
            TokenKind::Eof,
            Span::from_usize(self.source.len(), self.source.len()),
        )
    }

    pub(crate) fn text(&self, span: Span) -> &str {
        span.slice(self.source)
    }

    pub(crate) fn flush_trivia(&mut self) {
        while let Some(tok) = self.tokens.get(self.pos).copied() {
            if tok.kind.is_trivia() {
                self.green.token(tok.kind, tok.span.slice(self.source));
                self.pos = self.pos.saturating_add(1);
            } else {
                break;
            }
        }
    }

    pub(crate) fn has_newline_before_next(&self) -> bool {
        let mut i = self.pos;
        while let Some(tok) = self.tokens.get(i).copied() {
            if tok.kind == TokenKind::Newline {
                return true;
            }
            if !tok.kind.is_trivia() {
                return false;
            }
            i = i.saturating_add(1);
        }
        false
    }

    pub(crate) fn has_newline_after_next(&self) -> bool {
        let mut i = self.pos;
        while let Some(tok) = self.tokens.get(i).copied() {
            if !tok.kind.is_trivia() {
                i = i.saturating_add(1);
                break;
            }
            i = i.saturating_add(1);
        }
        while let Some(tok) = self.tokens.get(i).copied() {
            if tok.kind == TokenKind::Newline {
                return true;
            }
            if !tok.kind.is_trivia() {
                return false;
            }
            i = i.saturating_add(1);
        }
        false
    }

    pub(crate) fn peek_nth_token(&self, n: usize) -> Token {
        let mut i = self.pos;
        let mut seen = 0;
        while let Some(tok) = self.tokens.get(i).copied() {
            if !tok.kind.is_trivia() {
                if seen == n {
                    return tok;
                }
                seen += 1;
            }
            i = i.saturating_add(1);
        }
        self.eof_token()
    }

    pub(crate) fn peek_token(&self) -> Token {
        self.peek_nth_token(0)
    }

    pub(crate) fn peek_kind(&self) -> TokenKind {
        self.peek_token().kind
    }

    pub(crate) fn peek_nth_kind(&self, n: usize) -> TokenKind {
        self.peek_nth_token(n).kind
    }

    pub(crate) fn at(&self, kind: TokenKind) -> bool {
        self.peek_kind() == kind
    }

    pub(crate) fn at_contextual(&self, kw: &str) -> bool {
        let tok = self.peek_token();
        tok.kind == TokenKind::Ident && self.text(tok.span) == kw
    }

    pub(crate) fn eat_list_sep(&mut self) -> bool {
        if self.eat(TokenKind::Comma).is_some() {
            true
        } else {
            self.has_newline_before_next()
        }
    }

    pub(crate) fn checkpoint(&mut self) -> usize {
        self.flush_trivia();
        self.green.checkpoint()
    }

    pub(crate) fn start_node(&mut self, kind: SyntaxKind) {
        self.flush_trivia();
        self.green.start_node(kind);
    }

    pub(crate) fn bump(&mut self) -> Token {
        self.flush_trivia();
        let Some(tok) = self.tokens.get(self.pos).copied() else {
            return self.eof_token();
        };
        if tok.kind != TokenKind::Eof {
            self.green.token(tok.kind, tok.span.slice(self.source));
            self.pos = self.pos.saturating_add(1);
        }
        tok
    }

    pub(crate) fn eat(&mut self, kind: TokenKind) -> Option<Token> {
        if self.at(kind) {
            Some(self.bump())
        } else {
            None
        }
    }

    pub(crate) fn expect(&mut self, kind: TokenKind) -> Option<Token> {
        if self.at(kind) {
            Some(self.bump())
        } else {
            self.expected(kind.describe());
            None
        }
    }

    pub(crate) fn expected(&mut self, what: &str) {
        let found = self.peek_token();
        self.error(format!("expected {what}, found {}", found.kind.describe()), found.span);
    }

    pub(crate) fn parse_contracts(&mut self) -> Vec<Contract> {
        let mut contracts = Vec::new();
        while self.at(TokenKind::Require) {
            contracts.push(self.parse_contract());
        }
        contracts
    }

    pub(crate) fn expect_ident(&mut self) -> Option<(String, Span)> {
        if self.at(TokenKind::Ident) {
            let tok = self.bump();
            Some((self.text(tok.span).to_owned(), tok.span))
        } else {
            let found = self.peek_token();
            self.error(
                format!("expected identifier, found {}", found.kind.describe()),
                found.span,
            );
            None
        }
    }

    pub(crate) fn expect_string(&mut self) -> Option<(String, Span)> {
        match self.peek_kind() {
            TokenKind::Str => {
                let tok = self.bump();
                Some((unescape_string(self.text(tok.span)), tok.span))
            }
            TokenKind::RawString => {
                let tok = self.bump();
                Some((strip_raw_string(self.text(tok.span)).to_owned(), tok.span))
            }
            _ => {
                let found = self.peek_token();
                self.error(
                    format!("expected string literal, found {}", found.kind.describe()),
                    found.span,
                );
                None
            }
        }
    }

    pub(crate) fn error(&mut self, message: impl Into<String>, span: Span) {
        self.errors.push(ParseError::new(message, span));
    }

    pub(crate) fn bump_error_node(&mut self, message: impl Into<String>) -> Span {
        let tok = self.peek_token();
        self.error(message, tok.span);
        if tok.kind != TokenKind::Eof {
            self.start_node(SyntaxKind::ErrorNode);
            let _ = self.bump();
            self.green.finish_node();
        }
        tok.span
    }

    pub(crate) fn parse_path(&mut self) -> Path {
        self.start_node(SyntaxKind::Path);
        let mut segments = Vec::new();
        let start = self.peek_token().span;
        let mut end = start;
        if let Some((first, sp)) = self.expect_ident() {
            segments.push(first);
            end = sp;
            while self.at(TokenKind::Dot) && self.peek_nth_kind(1) == TokenKind::Ident {
                let _ = self.bump();
                if let Some((seg, seg_sp)) = self.expect_ident() {
                    segments.push(seg);
                    end = seg_sp;
                }
            }
        }
        self.green.finish_node();
        Path {
            segments,
            span: start.join(end),
        }
    }

    pub(crate) fn sync_to_item(&mut self) {
        while !self.at(TokenKind::Eof) && !self.peek_kind().is_item_start() {
            self.start_node(SyntaxKind::ErrorNode);
            let _ = self.bump();
            self.green.finish_node();
        }
    }

    pub(crate) fn sync_to_member_or_rbrace(&mut self) {
        while !self.at(TokenKind::Eof)
            && !self.at(TokenKind::RBrace)
            && !self.peek_kind().is_part_member_start()
        {
            self.start_node(SyntaxKind::ErrorNode);
            let _ = self.bump();
            self.green.finish_node();
        }
    }
}

pub(crate) fn strip_raw_string(raw: &str) -> &str {
    raw.strip_prefix("r\"")
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(raw)
}

pub(crate) fn unescape_string(raw: &str) -> String {
    let inner = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(raw);
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}
