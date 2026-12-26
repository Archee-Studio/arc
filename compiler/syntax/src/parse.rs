mod change;
#[cfg(test)]
#[path = "parse/cost.test.rs"]
mod cost;
mod cursor;
mod decl;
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
mod pratt;
mod skip;
mod sugar;

use crate::ast::{Expr, Field, File, Hole, Input, Member, Part};
use crate::lexer::{Span, Token, TokenKind, scan};
use crate::report::{Report, Reporter, Source, nearest};
use change::{CLAUSES, DEEDS};
use skip::Until;

const TOP: [&str; 12] = [
    "use", "type", "enum", "spec", "let", "seal", "part", "export", "rule", "change", "need",
    "test",
];
const MEMBERS: [&str; 10] = [
    "in", "let", "seal", "join", "stack", "check", "when", "cut", "export", "default",
];

struct FastHasher(u64);

impl Default for FastHasher {
    #[inline]
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl std::hash::Hasher for FastHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        self.0 = h;
    }
}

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

    fn fail<T>(
        &mut self,
        span: Span,
        message: impl Into<String>,
        fix: impl Into<String>,
    ) -> Parsed<T> {
        self.reports.push(self.reporter.report(span, message, fix));
        Err(Stop)
    }

    fn member_list(&mut self) -> Parsed<Vec<Member>> {
        let mut out = Vec::new();
        self.member_list_into(&mut out)?;
        Ok(out)
    }

    fn member_list_into(&mut self, out: &mut Vec<Member>) -> Parsed<()> {
        self.settle();
        let word = self.word_str(self.at);
        match word {
            "with" if !self.named(self.at) => {
                self.bump();
                let batch = self.with_block()?;
                out.extend(batch);
                return Ok(());
            }
            "join" => {
                self.bump();
                let batch = self.join_list(None)?;
                out.extend(batch);
                return Ok(());
            }
            "stack" if self.is_stack_stmt() => {
                self.bump();
                let batch = self.stack_stmt(None)?;
                out.extend(batch);
                return Ok(());
            }
            "seal" if self.is_seal_member() => {
                out.push(self.parse_seal_member()?);
                return Ok(());
            }
            "let" => {
                self.bump();
                if self.is("{") {
                    let batch = self.record_destruct(sugar::Bind::Let)?;
                    out.extend(batch);
                } else if self.is("[") {
                    let batch = self.list_destruct(sugar::Bind::Let)?;
                    out.extend(batch);
                } else {
                    self.comma_let_into(out)?;
                }
                return Ok(());
            }
            "in" => {
                self.bump();
                out.push(self.parse_in_member()?);
                return Ok(());
            }
            "check" => {
                self.bump();
                out.push(self.parse_check_member()?);
                return Ok(());
            }
            "when" => {
                self.bump();
                out.push(self.parse_when_member()?);
                return Ok(());
            }
            "cut" if self.is_cut_member() => {
                out.push(self.parse_cut_member()?);
                return Ok(());
            }
            "" if self.is_destruct_stmt() => {
                let batch = if self.is("{") {
                    self.record_destruct(sugar::Bind::Set)?
                } else {
                    self.list_destruct(sugar::Bind::Set)?
                };
                out.extend(batch);
                return Ok(());
            }
            _ => {}
        }
        out.push(self.parse_set_member()?);
        Ok(())
    }

    fn parse_in_member(&mut self) -> Parsed<Member> {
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
                format!(
                    "write `in {text} = ... {word} \"...\"`, or put it where the value is passed"
                ),
            );
        }
        Ok(Member::In(Input {
            name,
            kind,
            value,
            origin,
        }))
    }

    fn parse_set_member(&mut self) -> Parsed<Member> {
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
        self.bump();
        let value = self.value();
        let origin = self.origin()?;
        Ok(Member::Set(Field {
            name,
            value,
            origin,
        }))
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
        if let Some((text, _)) = self.take_text() {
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
        if members.is_empty() {
            members.reserve(16);
        }
        let implements = self.parse_implements()?;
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
                parser.member_list_into(&mut members)
            },
            |hole| holes.push(hole),
        );
        if closed.is_err() && self.at == open {
            return Err(Stop);
        }
        let mut seen = (members.len() > 12).then(|| {
            std::collections::HashSet::with_capacity_and_hasher(
                members.len(),
                std::hash::BuildHasherDefault::<FastHasher>::new(),
            )
        });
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
            implements,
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
            let result = match self.peek_word() {
                Some("enum") => {
                    self.bump();
                    self.parse_enum_decl().map(|item| file.enums.push(item))
                }
                Some("spec") => {
                    self.bump();
                    self.parse_spec_decl().map(|item| file.specs.push(item))
                }
                Some("use") => {
                    self.bump();
                    self.parse_use().map(|used| file.uses.push(used))
                }
                Some("type") => {
                    self.bump();
                    self.parse_refinement().map(|ty| file.types.push(ty))
                }
                Some("let") => {
                    self.bump();
                    self.parse_top_consts(params::ConstVis::Private, params::ConstKind::Let)
                        .map(|consts| file.consts.extend(consts))
                }
                Some("seal") => {
                    self.bump();
                    self.parse_top_consts(params::ConstVis::Private, params::ConstKind::Seal)
                        .map(|consts| file.consts.extend(consts))
                }
                Some("export") => {
                    self.bump();
                    self.parse_export(&mut file)
                }
                Some("part") => {
                    self.bump();
                    self.part(header::PartVisibility::Private)
                        .map(|part| file.parts.push(part))
                }
                Some("rule") => {
                    self.bump();
                    self.rule().map(|rule| file.rules.push(rule))
                }
                Some("change") => {
                    self.bump();
                    self.change().map(|change| file.changes.push(change))
                }
                Some("need") => {
                    self.bump();
                    self.need_block().map(|need| file.needs.push(need))
                }
                Some("test") => {
                    self.bump();
                    self.inline_test(None).map(|test| file.tests.push(test))
                }
                _ => {
                    let found = self.found();
                    self.fail(
                        span,
                        format!("{found} starts nothing"),
                        format!("a file holds {}", TOP.join(", ")),
                    )
                }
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

#[cfg(test)]
#[path = "parse.test.rs"]
mod tests;

#[cfg(test)]
#[path = "parse/sugar.test.rs"]
mod sugar_tests;

#[cfg(test)]
#[path = "parse/join.test.rs"]
mod join_tests;
