use arc_syntax::{Basis, Source, Span, Token, TokenKind, lex};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Frame {
    Part(String),
    Rule(String),
    Join,
    Record {
        of: Option<String>,
        name: Option<String>,
    },
    List {
        name: Option<String>,
    },
    Call,
}

#[derive(Debug)]
pub(crate) struct Here {
    pub(crate) frames: Vec<Frame>,
    pub(crate) line: Vec<TokenKind>,
    pub(crate) typed: Span,
    pub(crate) quoted: Option<String>,
    pub(crate) counted: bool,
    pub(crate) given: Vec<String>,
}

fn word(token: Option<&Token>) -> Option<&str> {
    match token.map(|token| &token.kind) {
        Some(TokenKind::Word(word)) => Some(word),
        _ => None,
    }
}

fn mark(token: Option<&Token>, wanted: &str) -> bool {
    matches!(token.map(|token| &token.kind), Some(TokenKind::Mark(mark)) if *mark == wanted)
}

fn back(tokens: &[Token], at: usize, steps: usize) -> Option<&Token> {
    tokens.get(at.checked_sub(steps)?)
}

fn named(tokens: &[Token], at: usize, steps: usize) -> Option<String> {
    mark(back(tokens, at, steps), "=")
        .then(|| word(back(tokens, at, steps + 1)).map(str::to_owned))
        .flatten()
}

fn frame(tokens: &[Token], at: usize, stmt_start: usize) -> Frame {
    if mark(tokens.get(at), "[") {
        return Frame::List {
            name: named(tokens, at, 1),
        };
    }
    if mark(tokens.get(at), "(") {
        return Frame::Call;
    }
    let Some(of) = word(back(tokens, at, 1)) else {
        return Frame::Record {
            of: None,
            name: named(tokens, at, 1),
        };
    };
    match word(back(tokens, at, 2)) {
        Some("part") => return Frame::Part(of.to_owned()),
        Some("rule") => return Frame::Rule(of.to_owned()),
        _ => {}
    }
    if word(tokens.get(stmt_start)) == Some("join") {
        return Frame::Join;
    }
    Frame::Record {
        of: Some(of.to_owned()),
        name: named(tokens, at, 2),
    }
}

impl Here {
    pub(crate) fn new(text: &str, offset: usize) -> Self {
        let before = text.get(..offset).unwrap_or(text);
        let (mut tokens, _) = lex(&Source::new("", before));
        tokens.pop();
        let mut typed = Span {
            start: before.len(),
            end: before.len(),
        };
        let mut quoted = None;
        let mut counted = false;
        match tokens.last() {
            Some(last) if last.span.end == before.len() => match &last.kind {
                TokenKind::Word(_) => {
                    typed = last.span;
                    tokens.pop();
                }
                TokenKind::Text(text) if last.span.end - last.span.start == text.len() + 1 => {
                    typed.start = last.span.start + 1;
                    quoted = Some(text.clone());
                    tokens.pop();
                }
                TokenKind::Number {
                    unit: Some(unit),
                    fit: None,
                    ..
                } => {
                    let raw = before.get(last.span.start..last.span.end).unwrap_or("");
                    typed.start = if raw.ends_with(unit.name.as_str()) {
                        last.span.end - unit.name.len()
                    } else {
                        let digits =
                            raw.trim_end_matches(|ch: char| !ch.is_ascii_digit() && ch != '.');
                        last.span.start + digits.len()
                    };
                    counted = true;
                }
                _ => {}
            },
            _ => {}
        }
        let bare = matches!(
            tokens.last().map(|token| &token.kind),
            Some(TokenKind::Number { unit: None, .. })
        );
        counted |= bare && quoted.is_none();
        tokens.retain(|token| token.kind != TokenKind::Comment);
        let mut open: Vec<(usize, usize)> = Vec::new();
        let mut stmt_start = 0_usize;
        for (at, token) in tokens.iter().enumerate() {
            match token.kind {
                TokenKind::Mark("{" | "[" | "(") => {
                    open.push((at, stmt_start));
                    if matches!(token.kind, TokenKind::Mark("{")) {
                        stmt_start = at + 1;
                    }
                }
                TokenKind::Mark("}" | "]" | ")") => {
                    open.pop();
                    if matches!(token.kind, TokenKind::Mark("}")) {
                        stmt_start = at + 1;
                    }
                }
                TokenKind::Newline => stmt_start = at + 1,
                _ => {}
            }
        }
        let frames: Vec<Frame> = open
            .iter()
            .map(|(at, line_start)| frame(&tokens, *at, *line_start))
            .collect();
        let inner = open.last().map_or(0, |(at, _)| at + 1);
        let mut from = inner;
        let mut given = Vec::new();
        let mut depth = 0_usize;
        for (at, token) in tokens.iter().enumerate().skip(inner) {
            match token.kind {
                TokenKind::Mark("{" | "[" | "(") => depth += 1,
                TokenKind::Mark("}" | "]" | ")") => depth = depth.saturating_sub(1),
                TokenKind::Mark("=") if depth == 0 => {
                    given.extend(word(back(&tokens, at, 1)).map(str::to_owned));
                }
                TokenKind::Newline if depth == 0 => from = at + 1,
                TokenKind::Mark(",")
                    if depth == 0
                        && matches!(frames.last(), Some(Frame::Record { .. } | Frame::Join)) =>
                {
                    from = at + 1;
                }
                _ => {}
            }
        }
        let line = tokens.iter().skip(from).map(|token| token.kind.clone());
        Self {
            line: line.collect(),
            frames,
            typed,
            quoted,
            counted,
            given,
        }
    }

    pub(crate) fn lead(&self) -> Option<&str> {
        match self.line.first() {
            Some(TokenKind::Word(word)) => Some(word),
            _ => None,
        }
    }

    pub(crate) fn last(&self) -> Option<&str> {
        match self.line.last() {
            Some(TokenKind::Word(word)) => Some(word),
            Some(TokenKind::Mark(mark)) => Some(mark),
            _ => None,
        }
    }

    pub(crate) fn valued(&self) -> bool {
        let held = matches!(
            self.frames.last(),
            Some(Frame::Part(_) | Frame::Record { of: Some(_), .. })
        );
        let ends = matches!(
            self.line.last(),
            Some(
                TokenKind::Number { .. }
                    | TokenKind::Word(_)
                    | TokenKind::Text(_)
                    | TokenKind::Mark(")" | "]")
            )
        );
        let joins = matches!(self.last(), Some("and" | "or" | "not"));
        let basis = |token: &TokenKind| matches!(token, TokenKind::Word(word) if Basis::ALL.iter().any(|basis| basis.text() == word));
        let told = self
            .line
            .windows(2)
            .any(|pair| matches!(pair, [word, TokenKind::Text(_)] if basis(word)));
        let stated = !matches!(self.lead(), Some("check" | "join"));
        held && stated && ends && !joins && !told && self.line.contains(&TokenKind::Mark("="))
    }

    pub(crate) fn chain(&self) -> Option<Vec<String>> {
        let mut steps = self.line.iter().rev();
        let mut names = Vec::new();
        while let Some(TokenKind::Mark(".")) = steps.next() {
            let Some(TokenKind::Word(word)) = steps.next() else {
                return None;
            };
            names.push(word.clone());
        }
        names.reverse();
        (!names.is_empty()).then_some(names)
    }

    pub(crate) fn part(&self) -> Option<&str> {
        self.frames.iter().find_map(|frame| match frame {
            Frame::Part(name) => Some(name.as_str()),
            _ => None,
        })
    }
}

#[cfg(test)]
#[path = "spot.test.rs"]
mod tests;
