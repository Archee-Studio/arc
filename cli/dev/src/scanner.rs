use crate::ArcDevError;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Scanner<'a> {
    src: &'a str,
    pub(crate) pos: usize,
    pub(crate) line: usize,
}

impl<'a> Scanner<'a> {
    pub(crate) fn new(src: &'a str) -> Self {
        Self {
            src,
            pos: 0,
            line: 1,
        }
    }

    pub(crate) fn rest(&self) -> &'a str {
        self.src.get(self.pos..).unwrap_or("")
    }

    pub(crate) fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn peek_second(&self) -> Option<char> {
        let mut chars = self.rest().chars();
        let _ = chars.next()?;
        chars.next()
    }

    pub(crate) fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos = self.pos.saturating_add(ch.len_utf8());
        if ch == '\n' {
            self.line = self.line.saturating_add(1);
        }
        Some(ch)
    }

    pub(crate) fn slice(&self, start: usize, end: usize) -> &'a str {
        self.src.get(start..end).unwrap_or("")
    }

    pub(crate) fn skip_ws_and_comments(&mut self) {
        loop {
            while let Some(ch) = self.peek() {
                if ch.is_whitespace() {
                    let _ = self.bump();
                } else {
                    break;
                }
            }
            if self.peek() == Some('/') && self.peek_second() == Some('/') {
                while let Some(ch) = self.bump() {
                    if ch == '\n' {
                        break;
                    }
                }
                continue;
            }
            break;
        }
    }

    pub(crate) fn skip_string(&mut self, path: &str) -> Result<(), ArcDevError> {
        let start_line = self.line;
        let _ = self.bump();
        while let Some(ch) = self.bump() {
            if ch == '\\' {
                if self.bump().is_none() {
                    return Err(ArcDevError::MalformedPubDecl {
                        path: path.to_owned(),
                        line: start_line,
                        detail: "unterminated string escape".to_owned(),
                    });
                }
                continue;
            }
            if ch == '"' {
                return Ok(());
            }
        }
        Err(ArcDevError::MalformedPubDecl {
            path: path.to_owned(),
            line: start_line,
            detail: "unterminated string literal".to_owned(),
        })
    }

    pub(crate) fn skip_raw_string_from_quote(&mut self, path: &str) -> Result<(), ArcDevError> {
        let start_line = self.line;
        if self.bump() != Some('"') {
            return Err(ArcDevError::MalformedPubDecl {
                path: path.to_owned(),
                line: start_line,
                detail: "expected '\"' to start raw string literal".to_owned(),
            });
        }
        while let Some(ch) = self.bump() {
            if ch == '"' {
                return Ok(());
            }
        }
        Err(ArcDevError::MalformedPubDecl {
            path: path.to_owned(),
            line: start_line,
            detail: "unterminated raw string literal".to_owned(),
        })
    }

    pub(crate) fn skip_braced_block(&mut self, path: &str) -> Result<usize, ArcDevError> {
        let start_line = self.line;
        let start_pos = self.pos;
        if self.bump() != Some('{') {
            return Err(ArcDevError::MalformedPubDecl {
                path: path.to_owned(),
                line: start_line,
                detail: "expected '{'".to_owned(),
            });
        }
        let mut depth: usize = 1;
        let mut prev_ident = false;
        while let Some(ch) = self.peek() {
            if ch == '/' && self.peek_second() == Some('/') {
                while let Some(c) = self.bump() {
                    if c == '\n' {
                        break;
                    }
                }
                prev_ident = false;
                continue;
            }
            if !prev_ident && ch == 'r' && self.peek_second() == Some('"') {
                let _ = self.bump();
                self.skip_raw_string_from_quote(path)?;
                prev_ident = false;
                continue;
            }
            if ch == '"' {
                self.skip_string(path)?;
                prev_ident = false;
                continue;
            }
            let _ = self.bump();
            prev_ident = ch.is_ascii_alphanumeric() || ch == '_';
            if ch == '{' {
                depth = depth.saturating_add(1);
            } else if ch == '}' {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Ok(start_pos);
                }
            }
        }
        Err(ArcDevError::MalformedPubDecl {
            path: path.to_owned(),
            line: start_line,
            detail: "unterminated braced block".to_owned(),
        })
    }

    pub(crate) fn read_ident(&mut self) -> Option<&'a str> {
        let start = self.pos;
        let first = self.peek()?;
        if !(first.is_ascii_alphabetic() || first == '_') {
            return None;
        }
        let _ = self.bump();
        while let Some(ch) = self.peek() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                let _ = self.bump();
            } else {
                break;
            }
        }
        Some(self.slice(start, self.pos))
    }

    pub(crate) fn read_header(
        &mut self,
        path: &str,
        stop_at_newline: bool,
    ) -> Result<bool, ArcDevError> {
        let start_line = self.line;
        let mut paren_depth: usize = 0;
        let mut bracket_depth: usize = 0;
        let mut prev_ident = false;

        while let Some(ch) = self.peek() {
            if ch == '/' && self.peek_second() == Some('/') {
                while let Some(c) = self.bump() {
                    if c == '\n' {
                        break;
                    }
                }
                prev_ident = false;
                continue;
            }
            if !prev_ident && ch == 'r' && self.peek_second() == Some('"') {
                let _ = self.bump();
                self.skip_raw_string_from_quote(path)?;
                prev_ident = false;
                continue;
            }
            if ch == '"' {
                self.skip_string(path)?;
                prev_ident = false;
                continue;
            }
            match ch {
                '(' => paren_depth = paren_depth.saturating_add(1),
                ')' if paren_depth == 0 => {
                    return Err(ArcDevError::MalformedPubDecl {
                        path: path.to_owned(),
                        line: self.line,
                        detail: "unexpected ')' in declaration header".to_owned(),
                    });
                }
                ')' => paren_depth = paren_depth.saturating_sub(1),
                '[' => bracket_depth = bracket_depth.saturating_add(1),
                ']' if bracket_depth == 0 => {
                    return Err(ArcDevError::MalformedPubDecl {
                        path: path.to_owned(),
                        line: self.line,
                        detail: "unexpected ']' in declaration header".to_owned(),
                    });
                }
                ']' => bracket_depth = bracket_depth.saturating_sub(1),
                '{' if paren_depth == 0 && bracket_depth == 0 => return Ok(true),
                '\n' if stop_at_newline && paren_depth == 0 && bracket_depth == 0 => {
                    return Ok(false);
                }
                _ => {}
            }
            let _ = self.bump();
            prev_ident = ch.is_ascii_alphanumeric() || ch == '_';
        }

        if paren_depth != 0 || bracket_depth != 0 {
            return Err(ArcDevError::MalformedPubDecl {
                path: path.to_owned(),
                line: start_line,
                detail: "unclosed delimiter in declaration header".to_owned(),
            });
        }
        if stop_at_newline {
            Ok(false)
        } else {
            Err(ArcDevError::MalformedPubDecl {
                path: path.to_owned(),
                line: start_line,
                detail: "expected '{' to begin declaration body".to_owned(),
            })
        }
    }
}
