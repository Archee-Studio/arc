mod change;
mod diagnostic;
mod expr;
mod form;
mod header;
mod interp;
mod join;
mod more;
mod need;
mod origin;
mod params;
mod skip;
mod sugar;

use crate::ast::{Expr, ExprKind, Field, File, Hole, Input, Member, Name, Part, Path};
use crate::lexer::{Span, Token, TokenKind, scan};
use crate::report::{Report, Reporter, Source, nearest};
use change::{CLAUSES, DEEDS};
use skip::Until;

const TOP: [&str; 10] = [
    "use", "type", "let", "seal", "part", "export", "rule", "change", "need", "test",
];
const MEMBERS: [&str; 10] = [
    "in", "let", "seal", "join", "stack", "check", "when", "cut", "export", "default",
];

pub(crate) struct Stop;

pub(crate) type Parsed<T> = Result<T, Stop>;

pub(crate) struct Parser<'a> {
    source: &'a Source,
    reporter: Reporter<'a>,
    tokens: Vec<Token>,
    at: usize,
    nest: usize,
    deep: usize,
    tall: usize,
    stuck: bool,
    no_struct: bool,
    version_span: Option<Span>,
    reports: Vec<Report>,
}

impl<'a> Parser<'a> {
    fn new(source: &'a Source) -> Self {
        let mut reporter = Reporter::new(source);
        let (tokens, reports) = scan::<false>(&mut reporter);
        Self {
            source,
            reporter,
            tokens,
            at: 0,
            nest: 0,
            deep: 0,
            tall: 0,
            stuck: false,
            no_struct: false,
            version_span: None,
            reports,
        }
    }

    fn settle(&mut self) {
        while self.nest > 0
            && self
                .tokens
                .get(self.at)
                .is_some_and(|token| token.kind == TokenKind::Newline)
        {
            self.at += 1;
        }
    }

    fn peek(&mut self) -> &TokenKind {
        self.settle();
        self.tokens
            .get(self.at)
            .map_or(&TokenKind::End, |token| &token.kind)
    }

    fn span(&mut self) -> Span {
        self.settle();
        self.tokens
            .get(self.at)
            .map_or(Span::default(), |token| token.span)
    }

    fn last(&self) -> Span {
        self.at
            .checked_sub(1)
            .and_then(|at| self.tokens.get(at))
            .map_or(Span::default(), |token| token.span)
    }

    fn step(&mut self) {
        self.settle();
        if self.at + 1 < self.tokens.len() {
            self.at += 1;
        }
    }

    fn is(&mut self, mark: &str) -> bool {
        matches!(self.peek(), TokenKind::Mark(found) if *found == mark)
    }

    fn eat(&mut self, mark: &str) -> bool {
        let found = self.is(mark);
        if found {
            self.step();
        }
        found
    }

    fn word(&mut self, word: &str) -> bool {
        let found = matches!(self.peek(), TokenKind::Word(text) if text == word);
        if found {
            self.step();
        }
        found
    }

    fn lines(&mut self) {
        while *self.peek() == TokenKind::Newline {
            self.step();
        }
    }

    fn fail<T>(
        &mut self,
        span: Span,
        message: impl Into<String>,
        fix: impl Into<String>,
    ) -> Parsed<T> {
        self.reports.push(self.reporter.report(span, message, fix));
        Err(Stop)
    }

    fn found(&mut self) -> String {
        match self.peek() {
            TokenKind::Newline => "the end of the line".to_owned(),
            TokenKind::End => "the end of the file".to_owned(),
            _ => {
                let span = self.span();
                let text = self.source.text.get(span.start..span.end).unwrap_or("");
                format!("`{text}`")
            }
        }
    }

    fn need(&mut self, mark: &str, fix: &str) -> Parsed<()> {
        if self.eat(mark) {
            return Ok(());
        }
        let span = self.span();
        let found = self.found();
        self.fail(span, format!("expected `{mark}`, found {found}"), fix)
    }

    fn name(&mut self, what: &str) -> Parsed<Name> {
        let span = self.span();
        if let TokenKind::Word(text) = self.peek() {
            let text = text.clone();
            self.step();
            return Ok(Name { text, span });
        }
        let found = self.found();
        self.fail(
            span,
            format!("expected {what}, found {found}"),
            "names start with a letter and use letters, digits and _",
        )
    }

    fn path(&mut self) -> Parsed<Path> {
        let first = self.name("a name")?;
        let start = first.span;
        let mut names = vec![first];
        while self.eat(".") {
            names.push(self.name("a name after the dot")?);
        }
        Ok(Path {
            names,
            span: start.to(self.last()),
        })
    }

    fn end(&mut self) -> Parsed<()> {
        match self.peek() {
            TokenKind::Newline => {
                self.step();
                Ok(())
            }
            TokenKind::End | TokenKind::Mark("}") => Ok(()),
            _ => {
                let span = self.span();
                let found = self.found();
                let fix = if self.is(".") {
                    "name the part on a line of its own, `one = PART { ... }`, then read `one.NAME`"
                } else {
                    "start the next statement on a new line"
                };
                self.fail(span, format!("{found} does not belong here"), fix)
            }
        }
    }

    fn field(&mut self, fields: &mut Vec<Field>) -> Parsed<()> {
        let name = self.name("a field name or `}`")?;
        let shorthand = self.field_shorthand_ok();
        let (value, origin) = if shorthand {
            let field = self.make_shorthand_field(name.clone());
            let twice = fields
                .iter()
                .any(|existing| existing.name.text == name.text);
            if !twice {
                fields.push(field);
            } else {
                return self.fail(
                    name.span,
                    format!("`{}` is given twice", name.text),
                    "keep one of them",
                );
            }
            self.eat(",");
            return Ok(());
        } else {
            let missing = !self.is("=");
            if self.need("=", "write the field as name = value").is_err() {
                self.stuck = true;
            }
            let value = if missing {
                Expr {
                    kind: ExprKind::Hole,
                    span: name.span,
                }
            } else {
                self.value()
            };
            (value, self.origin())
        };
        let twice = fields.iter().any(|field| field.name.text == name.text);
        if !twice {
            fields.push(Field {
                name: name.clone(),
                value,
                origin: origin.as_ref().ok().cloned().flatten(),
            });
        }
        origin?;
        if std::mem::take(&mut self.stuck) {
            return Err(Stop);
        }
        if twice {
            return self.fail(
                name.span,
                format!("`{}` is given twice", name.text),
                "keep one of them",
            );
        }
        if !self.eat(",") && !self.is("}") && *self.peek() != TokenKind::Newline {
            let span = self.span();
            let found = self.found();
            return self.fail(
                span,
                format!("expected `,` or `}}`, found {found}"),
                "separate fields with commas or new lines",
            );
        }
        Ok(())
    }

    fn fields(&mut self) -> Parsed<Vec<Field>> {
        let nest = std::mem::take(&mut self.nest);
        let mut fields: Vec<Field> = Vec::new();
        let mut tall = 0;
        loop {
            self.lines();
            if self.eat("}") {
                break;
            }
            let from = self.at;
            let read = self.field(&mut fields);
            tall = tall.max(self.tall);
            if read.is_err() {
                if self.states(from) {
                    self.at = from;
                    return Err(Stop);
                }
                self.nest = 0;
                if !self.named(self.at) {
                    self.skip(from, Until::Comma);
                }
                if *self.peek() == TokenKind::End {
                    return Err(Stop);
                }
            }
        }
        self.nest = nest;
        self.tall = tall + 1;
        Ok(fields)
    }

    fn dotted_cad(&self) -> Option<String> {
        let mut idx = self.at;
        let mut tail = Vec::new();
        while matches!(
            self.tokens.get(idx).map(|t| &t.kind),
            Some(TokenKind::Mark("."))
        ) {
            idx += 1;
            match self.tokens.get(idx).map(|t| &t.kind) {
                Some(TokenKind::Word(word)) => {
                    tail.push(word.as_str());
                    idx += 1;
                }
                _ => return None,
            }
        }
        if tail.last() == Some(&"cad")
            && matches!(
                self.tokens.get(idx).map(|t| &t.kind),
                Some(TokenKind::Mark("="))
            )
        {
            tail.pop();
            Some(tail.join("."))
        } else {
            None
        }
    }

    fn member_list(&mut self) -> Parsed<Vec<Member>> {
        if self.is_with_stmt() {
            self.step();
            return self.with_block();
        }
        if self.word("join") {
            return self.join_list(None);
        }
        if self.is_stack_stmt() {
            self.step();
            return self.stack_stmt(None);
        }
        if self.is_seal_member() {
            return self.parse_seal_member().map(|member| vec![member]);
        }
        if self.word("let") {
            if self.is("{") {
                return self.record_destruct(sugar::Bind::Let);
            }
            if self.is("[") {
                return self.list_destruct(sugar::Bind::Let);
            }
            return self.comma_let();
        }
        if self.is_destruct_stmt() {
            if self.is("{") {
                return self.record_destruct(sugar::Bind::Set);
            }
            return self.list_destruct(sugar::Bind::Set);
        }
        self.member().map(|member| vec![member])
    }

    fn member(&mut self) -> Parsed<Member> {
        if self.word("in") {
            let name = self.name("an input name")?;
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
                    format!("input `{text}` has no kind and no default"),
                    format!("write `in {text}: length` or `in {text} = 10 mm`"),
                );
            }
            let origin = self.origin()?;
            if let (Some(origin), None) = (&origin, &value) {
                let (text, word) = (&name.text, origin.basis.text());
                return self.fail(
                    origin.span,
                    format!("input `{text}` has no value that is {word}"),
                    format!("write `in {text} = ... {word} \"...\"`, or put it where the value is passed"),
                );
            }
            return Ok(Member::In(Input {
                name,
                kind,
                value,
                origin,
            }));
        }
        if self.word("check") {
            return self.parse_check_member();
        }
        if self.word("when") {
            return self.parse_when_member();
        }
        if self.is_cut_member() {
            return self.parse_cut_member();
        }
        let hidden = self.word("let");
        let name = self.name("a name")?;
        if !self.is("=") {
            let text = name.text.clone();
            let fix = if let Some(tail) = self.dotted_cad() {
                let dotted;
                let target = if tail.is_empty() {
                    text.as_str()
                } else {
                    dotted = format!("{text}.{tail}");
                    dotted.as_str()
                };
                format!(
                    "write `cad = {{ sheets = [{{ of = \"{target}\", ... }}] }}` instead of mutating `{target}.cad`"
                )
            } else {
                nearest(&name.text, MEMBERS).map_or_else(
                    || "write name = value".to_owned(),
                    |word| format!("did you mean `{word}`?"),
                )
            };
            return self.fail(name.span, format!("`{text}` starts no statement"), fix);
        }
        self.step();
        let value = self.value();
        let origin = self.origin()?;
        let field = Field {
            name,
            value,
            origin,
        };
        Ok(if hidden {
            Member::Let(field)
        } else {
            Member::Set(field)
        })
    }

    pub(super) fn compared(&mut self) -> Parsed<Expr> {
        let test = self.expr()?;
        if self.is("=") {
            let span = self.span();
            return self.fail(
                span,
                "`=` does not compare",
                "a check compares with `==`, as in `check a == 2 mm`",
            );
        }
        Ok(test)
    }

    pub(super) fn text(&mut self, what: &str) -> Parsed<String> {
        if let TokenKind::Text(text) = self.peek() {
            let text = text.clone();
            self.step();
            return Ok(text);
        }
        let span = self.span();
        let found = self.found();
        self.fail(
            span,
            format!("expected {what} in quotes, found {found}"),
            "write it as \"...\"",
        )
    }

    fn block(
        &mut self,
        mut read: impl FnMut(&mut Self) -> Parsed<()>,
        mut hole: impl FnMut(Hole),
    ) -> Parsed<()> {
        self.lines();
        let open = self.span();
        self.need("{", "open the body with `{`")?;
        loop {
            self.lines();
            if self.eat("}") {
                return Ok(());
            }
            if *self.peek() == TokenKind::End {
                return self.fail(open, "this `{` is never closed", "add the missing `}`");
            }
            let from = self.at;
            let read = read(self);
            let stuck = std::mem::take(&mut self.stuck);
            if !stuck && read.and_then(|()| self.end()).is_ok() {
                continue;
            }
            if self.opens(from) {
                self.at = from;
                return Err(Stop);
            }
            self.nest = 0;
            if self.at == from || !self.states(self.at) {
                self.skip(from, Until::Line);
            }
            hole(self.hole(from));
        }
    }

    fn part(&mut self, visibility: header::PartVisibility) -> Parsed<Part> {
        let name = self.name("a part name")?;
        let mut members = self.part_params()?;
        let mut defaults = Vec::new();
        let mut exports = Vec::new();
        let mut tests = Vec::new();
        let mut holes = Vec::new();
        let open = self.at;
        let closed = self.block(
            |parser| {
                if parser.part_extra(
                    &name,
                    &mut defaults,
                    &mut exports,
                    &mut tests,
                    &mut members,
                )? {
                    return Ok(());
                }
                parser.member_list().map(|batch| members.extend(batch))
            },
            |hole| holes.push(hole),
        );
        if closed.is_err() && self.at == open {
            return Err(Stop);
        }
        let mut seen =
            (members.len() > 12).then(|| std::collections::HashSet::with_capacity(members.len()));
        for (i, member) in members.iter().enumerate() {
            let Some(name) = member.name() else { continue };
            let duplicate = if let Some(index) = &mut seen {
                !index.insert(name.text.as_str())
            } else {
                members
                    .iter()
                    .take(i)
                    .filter_map(Member::name)
                    .any(|prior| prior.text == name.text)
            };
            if duplicate {
                self.reports.push(self.reporter.report(
                    name.span,
                    format!("`{}` is given twice in this part", name.text),
                    "rename or remove one of them",
                ));
            }
        }
        Ok(Part {
            name,
            exported: visibility == header::PartVisibility::Exported,
            members,
            defaults,
            exports,
            tests,
            holes,
        })
    }

    fn file(&mut self) -> File {
        let mut file = File::default();
        match self.header() {
            Ok(version) => file.version = Some(version),
            Err(_) if !self.opens(self.at) => self.skip(self.at, Until::Line),
            Err(_) => {}
        }
        loop {
            self.lines();
            if *self.peek() == TokenKind::End {
                file.parts.shrink_to_fit();
                return file;
            }
            let from = self.at;
            let span = self.span();
            let result = if self.word("use") {
                self.parse_use().map(|used| file.uses.push(used))
            } else if self.word("type") {
                self.parse_refinement().map(|ty| file.types.push(ty))
            } else if self.word("let") {
                self.parse_top_consts(params::ConstVis::Private, params::ConstKind::Let)
                    .map(|consts| file.consts.extend(consts))
            } else if self.word("seal") {
                self.parse_top_consts(params::ConstVis::Private, params::ConstKind::Seal)
                    .map(|consts| file.consts.extend(consts))
            } else if self.word("export") {
                self.parse_export(&mut file)
            } else if self.word("part") {
                self.part(header::PartVisibility::Private)
                    .map(|part| file.parts.push(part))
            } else if self.word("rule") {
                self.rule().map(|rule| file.rules.push(rule))
            } else if self.word("change") {
                self.change().map(|change| file.changes.push(change))
            } else if self.word("need") {
                self.need_block().map(|need| file.needs.push(need))
            } else if self.word("test") {
                self.inline_test(None).map(|test| file.tests.push(test))
            } else {
                let found = self.found();
                self.fail(
                    span,
                    format!("{found} starts nothing"),
                    format!("a file holds {}", TOP.join(", ")),
                )
            };
            if result.is_err() && (self.at == from || !self.opens(self.at)) {
                self.skip(from, Until::Line);
                file.holes.push(self.hole(from));
                self.eat("}");
            }
        }
    }
}

#[must_use]
pub fn parse(source: &Source) -> (File, Vec<Report>) {
    let (file, reports, _) = parse_with_header(source);
    (file, reports)
}

#[must_use]
pub fn parse_with_header(source: &Source) -> (File, Vec<Report>, Option<Span>) {
    let mut parser = Parser::new(source);
    let file = parser.file();
    (file, parser.reports, parser.version_span)
}

#[must_use]
pub fn expression(source: &Source) -> (Option<Expr>, Vec<Report>) {
    let mut parser = Parser::new(source);
    let expr = parser
        .expr()
        .and_then(|expr| parser.end().map(|()| expr))
        .ok();
    (expr, parser.reports)
}
