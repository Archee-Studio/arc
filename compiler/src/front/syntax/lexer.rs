use crate::front::syntax::span::Span;
use crate::front::syntax::token::{Token, TokenKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StringSegment {
    Literal(String),
    Var(String),
    Expr(String),
}

pub fn parse_interpolated_segments(content: &str) -> Vec<StringSegment> {
    let mut segments = Vec::new();
    let mut lit = String::new();
    let mut chars = content.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if ch != '$' {
            lit.push(ch);
            continue;
        }
        match chars.peek().copied() {
            Some((_, '$')) => {
                let _ = chars.next();
                lit.push('$');
            }
            Some((_, '{')) => {
                let _ = chars.next();
                if !lit.is_empty() {
                    segments.push(StringSegment::Literal(std::mem::take(&mut lit)));
                }
                let start = idx.saturating_add(2);
                let mut depth: usize = 1;
                let mut end = start;
                let mut in_string = false;
                let mut in_raw_string = false;
                let mut escaped = false;
                let mut prev_ch: Option<char> = None;
                let mut prev_was_ident = false;
                for (j, inner_ch) in chars.by_ref() {
                    if in_string {
                        if escaped {
                            escaped = false;
                        } else if inner_ch == '\\' {
                            escaped = true;
                        } else if inner_ch == '"' {
                            in_string = false;
                        }
                        prev_ch = Some(inner_ch);
                        prev_was_ident = false;
                        continue;
                    }
                    if in_raw_string {
                        if inner_ch == '"' {
                            in_raw_string = false;
                        }
                        prev_ch = Some(inner_ch);
                        prev_was_ident = false;
                        continue;
                    }
                    if inner_ch == '"' {
                        if prev_ch == Some('r') && !prev_was_ident {
                            in_raw_string = true;
                        } else {
                            in_string = true;
                        }
                        prev_ch = Some(inner_ch);
                        prev_was_ident = false;
                        continue;
                    }
                    if inner_ch == '{' {
                        depth = depth.saturating_add(1);
                    } else if inner_ch == '}' {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            end = j;
                            break;
                        }
                    }
                    let cur_is_ident = inner_ch.is_ascii_alphanumeric() || inner_ch == '_';
                    prev_was_ident = if inner_ch == 'r' {
                        prev_ch.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
                    } else {
                        cur_is_ident
                    };
                    prev_ch = Some(inner_ch);
                }
                if depth == 0 {
                    let expr = content.get(start..end).unwrap_or("");
                    segments.push(StringSegment::Expr(expr.to_owned()));
                } else {
                    let tail = content.get(idx..).unwrap_or("");
                    lit.push_str(tail);
                }
            }
            Some((start, next_ch)) if next_ch.is_ascii_alphabetic() || next_ch == '_' => {
                if !lit.is_empty() {
                    segments.push(StringSegment::Literal(std::mem::take(&mut lit)));
                }
                let _ = chars.next();
                let mut end = start.saturating_add(next_ch.len_utf8());
                while let Some(&(j, c)) = chars.peek() {
                    if c.is_ascii_alphanumeric() || c == '_' {
                        let _ = chars.next();
                        end = j.saturating_add(c.len_utf8());
                    } else {
                        break;
                    }
                }
                let name = content.get(start..end).unwrap_or("");
                segments.push(StringSegment::Var(name.to_owned()));
            }
            _ => lit.push('$'),
        }
    }
    if !lit.is_empty() {
        segments.push(StringSegment::Literal(lit));
    }
    segments
}

pub fn lex(source: &str) -> Vec<Token> {
    let mut cursor = Lexer::new(source);
    let mut tokens = Vec::with_capacity(source.len().saturating_div(4).saturating_add(4));
    loop {
        let tok = cursor.next_token();
        let done = tok.kind == TokenKind::Eof;
        tokens.push(tok);
        if done {
            break;
        }
    }
    tokens
}

pub fn structural_token_hash(source: &str, tokens: &[Token]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for tok in tokens {
        if tok.kind == TokenKind::Eof || tok.kind.is_trivia() {
            continue;
        }
        h = crate::front::syntax::green::mix_u64(h, u64::from(tok.kind.as_u16()));
        h = crate::front::syntax::green::mix_bytes(h, tok.span.slice(source).as_bytes());
    }
    h
}

pub struct Lexer<'a> {
    source: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl std::fmt::Debug for Lexer<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lexer")
            .field("pos", &self.pos)
            .field("len", &self.bytes.len())
            .finish()
    }
}

impl<'a> Lexer<'a> {
    pub fn new(source: &'a str) -> Self {
        Self {
            source,
            bytes: source.as_bytes(),
            pos: 0,
        }
    }

    fn peek(&self, offset: usize) -> Option<u8> {
        self.pos
            .checked_add(offset)
            .and_then(|idx| self.bytes.get(idx).copied())
    }

    fn bump(&mut self) -> Option<u8> {
        let b = self.bytes.get(self.pos).copied()?;
        self.pos = self.pos.saturating_add(1);
        Some(b)
    }

    fn bump_char(&mut self) -> Option<char> {
        let rest = self.source.get(self.pos..)?;
        let ch = rest.chars().next()?;
        self.pos = self.pos.saturating_add(ch.len_utf8());
        Some(ch)
    }

    pub fn next_token(&mut self) -> Token {
        let start = self.pos;
        let Some(first) = self.peek(0) else {
            return Token::new(TokenKind::Eof, Span::from_usize(start, start));
        };

        let kind = match first {
            b'\n' => {
                let _ = self.bump();
                TokenKind::Newline
            }
            b'\r' => {
                let _ = self.bump();
                if self.peek(0) == Some(b'\n') {
                    let _ = self.bump();
                }
                TokenKind::Newline
            }
            b' ' | b'\t' | 0x0C => self.scan_whitespace(),
            b'/' if self.peek(1) == Some(b'/') => {
                if self.peek(2) == Some(b'/') && self.peek(3) != Some(b'/') {
                    self.scan_doc_comment()
                } else if self.peek(2) == Some(b'!') {
                    self.scan_inner_doc_comment()
                } else {
                    self.scan_line_comment()
                }
            }
            b'r' if self.peek(1) == Some(b'"') => self.scan_raw_string(),
            b'"' => self.scan_string(),
            b'0' if matches!(self.peek(1), Some(b'x' | b'X')) => self.scan_hex_number(),
            b'0'..=b'9' => self.scan_number(),
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.scan_ident(start),
            b'&' if self.peek(1) == Some(b'&') => {
                self.pos = self.pos.saturating_add(2);
                TokenKind::AndAnd
            }
            b'|' if self.peek(1) == Some(b'|') => {
                self.pos = self.pos.saturating_add(2);
                TokenKind::OrOr
            }
            b'|' if self.peek(1) == Some(b'>') => {
                self.pos = self.pos.saturating_add(2);
                TokenKind::PipeArrow
            }
            b'|' => {
                let _ = self.bump();
                TokenKind::Pipe
            }
            b'=' if self.peek(1) == Some(b'=') => {
                self.pos = self.pos.saturating_add(2);
                TokenKind::EqEq
            }
            b'=' if self.peek(1) == Some(b'>') => {
                self.pos = self.pos.saturating_add(2);
                TokenKind::FatArrow
            }
            b'=' => {
                let _ = self.bump();
                TokenKind::Assign
            }
            b'!' if self.peek(1) == Some(b'=') => {
                self.pos = self.pos.saturating_add(2);
                TokenKind::BangEq
            }
            b'!' => {
                let _ = self.bump();
                TokenKind::Bang
            }
            b'<' if self.peek(1) == Some(b'=') => {
                self.pos = self.pos.saturating_add(2);
                TokenKind::LtEq
            }
            b'<' => {
                let _ = self.bump();
                TokenKind::Lt
            }
            b'>' if self.peek(1) == Some(b'=') => {
                self.pos = self.pos.saturating_add(2);
                TokenKind::GtEq
            }
            b'>' => {
                let _ = self.bump();
                TokenKind::Gt
            }
            b'.' if self.peek(1) == Some(b'.') && self.peek(2) == Some(b'=') => {
                self.pos = self.pos.saturating_add(3);
                TokenKind::DotDotEq
            }
            b'.' if self.peek(1) == Some(b'.') => {
                self.pos = self.pos.saturating_add(2);
                TokenKind::DotDot
            }
            b'.' => {
                let _ = self.bump();
                TokenKind::Dot
            }
            b'-' if self.peek(1) == Some(b'>') => {
                self.pos = self.pos.saturating_add(2);
                TokenKind::Arrow
            }
            b'-' => {
                let _ = self.bump();
                TokenKind::Minus
            }
            b'+' if self.peek(1) == Some(b'-') => {
                self.pos = self.pos.saturating_add(2);
                TokenKind::PlusMinus
            }
            b'+' => {
                let _ = self.bump();
                TokenKind::Plus
            }
            b'*' => {
                let _ = self.bump();
                TokenKind::Star
            }
            b'/' => {
                let _ = self.bump();
                TokenKind::Slash
            }
            b'^' => {
                let _ = self.bump();
                TokenKind::Caret
            }
            b'%' => {
                let _ = self.bump();
                TokenKind::Percent
            }
            b'@' => {
                let _ = self.bump();
                TokenKind::At
            }
            b'#' => {
                let _ = self.bump();
                TokenKind::Hash
            }
            b'(' => {
                let _ = self.bump();
                TokenKind::LParen
            }
            b')' => {
                let _ = self.bump();
                TokenKind::RParen
            }
            b'{' => {
                let _ = self.bump();
                TokenKind::LBrace
            }
            b'}' => {
                let _ = self.bump();
                TokenKind::RBrace
            }
            b'[' => {
                let _ = self.bump();
                TokenKind::LBracket
            }
            b']' => {
                let _ = self.bump();
                TokenKind::RBracket
            }
            b',' => {
                let _ = self.bump();
                TokenKind::Comma
            }
            b':' => {
                let _ = self.bump();
                TokenKind::Colon
            }
            b';' => {
                let _ = self.bump();
                TokenKind::Semi
            }
            _ => {
                let _ = self.bump_char();
                TokenKind::Error
            }
        };

        Token::new(kind, Span::from_usize(start, self.pos))
    }

    fn scan_whitespace(&mut self) -> TokenKind {
        while let Some(b) = self.peek(0) {
            if b == b' ' || b == b'\t' || b == 0x0C {
                let _ = self.bump();
            } else {
                break;
            }
        }
        TokenKind::Whitespace
    }

    fn scan_line_comment(&mut self) -> TokenKind {
        self.pos = self.pos.saturating_add(2);
        while let Some(b) = self.peek(0) {
            if b == b'\n' || b == b'\r' {
                break;
            }
            let _ = self.bump_char();
        }
        TokenKind::LineComment
    }

    fn scan_doc_comment(&mut self) -> TokenKind {
        self.pos = self.pos.saturating_add(3);
        while let Some(b) = self.peek(0) {
            if b == b'\n' || b == b'\r' {
                break;
            }
            let _ = self.bump_char();
        }
        TokenKind::DocComment
    }

    fn scan_inner_doc_comment(&mut self) -> TokenKind {
        self.pos = self.pos.saturating_add(3);
        while let Some(b) = self.peek(0) {
            if b == b'\n' || b == b'\r' {
                break;
            }
            let _ = self.bump_char();
        }
        TokenKind::InnerDocComment
    }

    fn scan_raw_string(&mut self) -> TokenKind {
        self.pos = self.pos.saturating_add(2);
        let mut terminated = false;
        while let Some(b) = self.peek(0) {
            if b == b'"' {
                let _ = self.bump();
                terminated = true;
                break;
            }
            let _ = self.bump_char();
        }
        if terminated {
            TokenKind::RawString
        } else {
            TokenKind::Error
        }
    }

    fn scan_string(&mut self) -> TokenKind {
        let _ = self.bump();
        let mut terminated = false;
        while let Some(b) = self.peek(0) {
            match b {
                b'"' => {
                    let _ = self.bump();
                    terminated = true;
                    break;
                }
                b'\\' => {
                    let _ = self.bump();
                    if self.peek(0).is_some() {
                        let _ = self.bump_char();
                    }
                }
                _ => {
                    let _ = self.bump_char();
                }
            }
        }
        if terminated {
            TokenKind::Str
        } else {
            TokenKind::Error
        }
    }

    fn scan_hex_number(&mut self) -> TokenKind {
        self.pos = self.pos.saturating_add(2);
        let mut saw_digit = false;
        while let Some(b) = self.peek(0) {
            if b.is_ascii_hexdigit() {
                saw_digit = true;
                let _ = self.bump();
            } else if b == b'_' {
                let _ = self.bump();
            } else {
                break;
            }
        }
        if saw_digit {
            TokenKind::Int
        } else {
            TokenKind::Error
        }
    }

    fn scan_number(&mut self) -> TokenKind {
        self.scan_digits();
        let mut is_float = false;

        if self.peek(0) == Some(b'.') && self.peek(1).is_some_and(|b| b.is_ascii_digit()) {
            is_float = true;
            let _ = self.bump();
            self.scan_digits();
        }

        if matches!(self.peek(0), Some(b'e' | b'E')) {
            let next1 = self.peek(1);
            let has_exp = next1.is_some_and(|b| b.is_ascii_digit())
                || (matches!(next1, Some(b'+' | b'-'))
                    && self.peek(2).is_some_and(|b| b.is_ascii_digit()));
            if has_exp {
                is_float = true;
                let _ = self.bump();
                if matches!(self.peek(0), Some(b'+' | b'-')) {
                    let _ = self.bump();
                }
                self.scan_digits();
            }
        }

        if is_float {
            TokenKind::Float
        } else {
            TokenKind::Int
        }
    }

    fn scan_digits(&mut self) {
        while let Some(b) = self.peek(0) {
            if b.is_ascii_digit() || b == b'_' {
                let _ = self.bump();
            } else {
                break;
            }
        }
    }

    fn scan_ident(&mut self, start: usize) -> TokenKind {
        while let Some(b) = self.peek(0) {
            if b.is_ascii_alphanumeric() || b == b'_' {
                let _ = self.bump();
            } else {
                break;
            }
        }
        let text = self.source.get(start..self.pos).unwrap_or("");
        if text == "_" {
            return TokenKind::Underscore;
        }
        TokenKind::lookup_keyword(text).unwrap_or(TokenKind::Ident)
    }
}
