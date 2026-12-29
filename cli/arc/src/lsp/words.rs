use arc_compiler::syntax::{Span, Token, TokenKind, lex};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Frame {
    pub(crate) call: Option<String>,
    pub(crate) join: bool,
    pub(crate) joining: bool,
    pub(crate) given: Vec<String>,
    pub(crate) label: Option<String>,
    declares: bool,
    lines: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Role {
    Plain,
    Declared,
    Field,
    Input(String),
    JoinOption,
}

#[derive(Debug)]
pub(crate) struct Word {
    pub(crate) kind: TokenKind,
    pub(crate) span: Span,
    pub(crate) role: Role,
    fresh: bool,
}

#[derive(Debug)]
pub(crate) struct Words<'a> {
    text: &'a str,
    pub(crate) all: Vec<Word>,
    pub(crate) around: Vec<Frame>,
}

const fn declares(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Part | TokenKind::Fn | TokenKind::Enum | TokenKind::Trait | TokenKind::Layer | TokenKind::Port | TokenKind::Type
    )
}

impl<'a> Words<'a> {
    pub(crate) fn read(text: &'a str) -> Self {
        let mut fresh = true;
        let mut all = Vec::new();
        for Token { kind, span } in lex(text) {
            if kind == TokenKind::Newline {
                fresh = true;
            } else if !kind.is_trivia() && kind != TokenKind::Eof {
                all.push(Word { kind, span, role: Role::Plain, fresh });
                fresh = false;
            }
        }
        let mut out = Self { text, all, around: vec![Frame { lines: true, ..Frame::default() }] };
        out.place();
        let after_comma = out.all.last().is_some_and(|word| word.kind == TokenKind::Comma);
        if let Some(frame) = out.around.last_mut().filter(|frame| fresh && frame.lines && !after_comma) {
            frame.joining = false;
            frame.label = None;
        }
        out
    }

    pub(crate) fn text(&self, word: &Word) -> &'a str {
        word.span.slice(self.text)
    }

    fn kind(&self, at: Option<usize>) -> Option<TokenKind> {
        Some(self.all.get(at?)?.kind)
    }

    fn opened(&self, at: usize, kind: TokenKind, outer: &Frame) -> Frame {
        let before = at.checked_sub(1).and_then(|one| self.all.get(one)).filter(|word| word.kind == TokenKind::Ident);
        let declares = self.kind(at.checked_sub(2)).is_some_and(declares);
        let join = kind == TokenKind::LBrace && outer.joining;
        let calls = kind != TokenKind::LBracket && !declares && !join;
        Frame {
            call: before.filter(|_| calls).map(|word| self.text(word).to_owned()),
            join,
            declares: declares && before.is_some(),
            lines: kind == TokenKind::LBrace,
            ..Frame::default()
        }
    }

    fn role(&self, at: usize, frame: &Frame) -> Role {
        let (before, after) = (self.kind(at.checked_sub(1)), self.kind(at.checked_add(1)));
        let named = !matches!(before, Some(TokenKind::Dot));
        match (after, &frame.call) {
            _ if !named => Role::Field,
            (Some(TokenKind::Assign | TokenKind::Colon), _) if frame.join => Role::JoinOption,
            (Some(TokenKind::Assign), _) => Role::Declared,
            (Some(TokenKind::Colon), Some(call)) => Role::Input(call.clone()),
            (Some(TokenKind::Colon), None) => Role::Declared,
            _ if matches!(before, Some(TokenKind::Let | TokenKind::For)) => Role::Declared,
            _ => Role::Plain,
        }
    }

    fn place(&mut self) {
        let mut stack = std::mem::take(&mut self.around);
        for at in 0..self.all.len() {
            let Some((kind, fresh)) = self.all.get(at).map(|word| (word.kind, word.fresh)) else {
                break;
            };
            let after_comma = self.kind(at.checked_sub(1)) == Some(TokenKind::Comma);
            let Some(frame) = stack.last_mut() else {
                break;
            };
            if fresh && frame.lines && !after_comma {
                frame.joining = false;
                frame.label = None;
            }
            match kind {
                TokenKind::Comma => frame.label = None,
                TokenKind::Join => frame.joining = true,
                TokenKind::LParen | TokenKind::LBrace | TokenKind::LBracket => {
                    let inner = self.opened(at, kind, frame);
                    stack.push(inner);
                }
                TokenKind::RParen | TokenKind::RBrace | TokenKind::RBracket => {
                    if stack.len() > 1 {
                        let _ = stack.pop();
                    }
                }
                TokenKind::Ident => {
                    let role = self.role(at, frame);
                    let name = self.all.get(at).map(|word| self.text(word).to_owned());
                    if matches!(role, Role::Input(_) | Role::JoinOption) {
                        frame.given.extend(name.clone());
                        frame.label = name;
                    }
                    if let Some(word) = self.all.get_mut(at) {
                        word.role = role;
                    }
                }
                _ => {}
            }
        }
        self.around = stack;
    }

    pub(crate) fn at(&self, offset: usize) -> Option<usize> {
        let near = u32::try_from(offset).ok()?;
        self.all.iter().position(|word| word.span.start <= near && near <= word.span.end && word.kind == TokenKind::Ident)
    }

    pub(crate) fn given_to(&self, owner: &str, within: Span) -> Option<&'a str> {
        let inside = |word: &&Word| within.start <= word.span.start && word.span.end <= within.end;
        let at = self.all.iter().position(|word| inside(&word) && word.role == Role::Declared && self.text(word) == owner)?;
        let rest = self.all.get(at.saturating_add(2)..)?;
        let mut names = rest.iter().take_while(|word| matches!(word.kind, TokenKind::Ident | TokenKind::LParen));
        let first = self.text(names.next()?);
        if first == "cut" { names.find(|word| word.kind == TokenKind::Ident).map(|word| self.text(word)) } else { Some(first) }
    }
}
