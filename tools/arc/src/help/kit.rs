use std::collections::BTreeSet;
use std::path::Path;

use arc_design::{about, share};
use arc_syntax::Lines as _;
use arc_syntax::{Expr, ExprKind, File, Member, Part, Source, parse, usual as usual_unit};

use crate::Outcome;
use crate::help::card::{first, made};

const MOST: usize = 3_000;
const WIDE: usize = 160;
const SHORT: usize = 16;
const CITED: &str = "source";

struct Book {
    place: String,
    source: std::sync::Arc<Source>,
    file: File,
}

impl Book {
    fn new(place: String, text: String) -> Self {
        let source = Source::new(format!("{place}.arcl"), text);
        let (file, _) = parse(&source);
        Self {
            place,
            source,
            file,
        }
    }

    fn words(&self, expr: &Expr) -> &str {
        let span = expr.span;
        self.source.text.get(span.start..span.end).unwrap_or("")
    }

    fn part(&self, name: &str) -> Option<&Part> {
        self.file.parts.iter().find(|part| part.name.text == name)
    }
}

struct Call {
    name: String,
    line: String,
}

#[derive(Default)]
struct Desk {
    own: Vec<Book>,
    shelf: Vec<String>,
    calls: Vec<Call>,
}

fn library() -> Vec<Book> {
    let each = share().parts.iter().map(|(file, text)| {
        let name = file.strip_suffix(".arcl").unwrap_or(file);
        Book::new(format!("std/{name}"), (*text).to_owned())
    });
    each.collect()
}

fn open(desk: &mut Desk, path: &Path, seen: &mut BTreeSet<String>) -> Result<(), String> {
    let place = path.display().to_string();
    if !seen.insert(place.clone()) {
        return Ok(());
    }
    let text = std::fs::read_to_string(path).map_err(|err| format!("{place}: {err}\n"))?;
    let book = Book::new(place, text);
    let near = path.parent().unwrap_or_else(|| Path::new("."));
    for used in &book.file.uses {
        let name = used.text.as_str();
        if let Some(rest) = name.strip_prefix("std/") {
            desk.shelf
                .push(format!("std/{}", rest.trim_end_matches(".arcl")));
        } else {
            let local = near.join(format!("{}.arcl", name.trim_end_matches(".arcl")));
            if local.is_file() {
                open(desk, &local, seen)?;
            }
        }
    }
    for part in &book.file.parts {
        for member in &part.members {
            let exprs: Vec<&Expr> = match member {
                Member::In(input) => input.value.iter().collect(),
                Member::Let(field) | Member::Seal(field) | Member::Set(field) => {
                    vec![&field.value]
                }
                Member::Join(join) => join.fields.iter().map(|field| &field.value).collect(),
                Member::Check { test, .. } => vec![test],
                Member::When { cond, members, .. } => {
                    let mut all = vec![cond];
                    for inner in members {
                        if let Member::Set(field) | Member::Let(field) = inner {
                            all.push(&field.value);
                        }
                    }
                    all
                }
            };
            for expr in exprs {
                called(&book, expr, &mut desk.calls);
            }
        }
    }
    desk.own.push(book);
    Ok(())
}

fn called(book: &Book, expr: &Expr, out: &mut Vec<Call>) {
    match &expr.kind {
        ExprKind::Record { of, fields } => {
            if let Some(of) = of {
                out.push(Call {
                    name: of.text.clone(),
                    line: clip(
                        &book
                            .words(expr)
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" "),
                    ),
                });
            }
            for field in fields {
                called(book, &field.value, out);
            }
        }
        ExprKind::List(items) | ExprKind::Call { args: items, .. } => {
            for item in items {
                called(book, item, out);
            }
        }
        ExprKind::Negate(inner) | ExprKind::Not(inner) => called(book, inner, out),
        ExprKind::Binary(_, left, right) => {
            called(book, left, out);
            called(book, right, out);
        }
        ExprKind::Spread { of, items } => {
            if let Some(of) = of {
                out.push(Call {
                    name: of.text.clone(),
                    line: clip(
                        &book
                            .words(expr)
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" "),
                    ),
                });
            }
            for item in items {
                match item {
                    arc_syntax::RecordItem::Spread(sub) => called(book, sub, out),
                    arc_syntax::RecordItem::Field(field) => called(book, &field.value, out),
                }
            }
        }
        ExprKind::Tolerance {
            nominal,
            upper,
            lower,
            ..
        } => {
            called(book, nominal, out);
            called(book, upper, out);
            called(book, lower, out);
        }
        ExprKind::Convert { value, .. } | ExprKind::HolePick { domain: value } => {
            called(book, value, out);
        }
        ExprKind::Comp { body, clauses } => {
            called(book, body, out);
            for clause in clauses {
                called(book, &clause.iter, out);
                for guard in &clause.guards {
                    called(book, guard, out);
                }
            }
        }
        ExprKind::Range { start, end, .. } => {
            if let Some(s) = start {
                called(book, s, out);
            }
            if let Some(e) = end {
                called(book, e, out);
            }
        }
        ExprKind::In { value, target }
        | ExprKind::Coalesce(value, target)
        | ExprKind::With {
            scope: value,
            body: target,
        } => {
            called(book, value, out);
            called(book, target, out);
        }
        ExprKind::Match { value, arms } => {
            called(book, value, out);
            for arm in arms {
                called(book, &arm.body, out);
            }
        }
        ExprKind::Approx {
            left, right, tol, ..
        } => {
            called(book, left, out);
            called(book, right, out);
            called(book, tol, out);
        }
        ExprKind::Anchor(path) => {
            if let [only] = path.names.as_slice() {
                let _ = only;
            }
        }
        ExprKind::Where { body, bindings } => {
            for field in bindings {
                called(book, &field.value, out);
            }
            called(book, body, out);
        }
        ExprKind::Number { .. }
        | ExprKind::Text(_)
        | ExprKind::Flag(_)
        | ExprKind::None
        | ExprKind::Path(_)
        | ExprKind::Hole => {}
    }
}

fn clip(text: &str) -> String {
    if text.len() <= WIDE {
        return text.to_owned();
    }
    let room = text.get(..WIDE).map_or(text, |room| {
        room.rsplit_once(' ').map_or(room, |(left, _)| left)
    });
    format!("{room} ...")
}

fn listed(head: &str, items: &[String], room: usize) -> String {
    let mut line = head.to_owned();
    for (at, item) in items.iter().enumerate() {
        let gap = if at == 0 { "" } else { ", " };
        if line.len() + gap.len() + item.len() > room {
            line.add(format_args!(", +{}", items.len() - at));
            break;
        }
        line.push_str(gap);
        line.push_str(item);
    }
    line
}

struct Card<'b> {
    name: &'b str,
    place: &'b str,
    about: &'b str,
    needs: Vec<String>,
    usual: Vec<String>,
    gives: Vec<String>,
    example: String,
}

impl<'b> Card<'b> {
    fn new(book: &'b Book, part: &'b Part, example: Option<&str>) -> Self {
        let (mut needs, mut usual, mut plain) = (Vec::new(), Vec::new(), Vec::new());
        for member in &part.members {
            let Member::In(input) = member else {
                continue;
            };
            let name = input.name.text.as_str();
            let Some(value) = &input.value else {
                let kind = input.kind.as_ref().map_or("", |kind| kind.text.as_str());
                let (need, one) = match usual_unit(kind) {
                    Some("") => (name.to_owned(), format!("{name} = 1")),
                    Some(unit) => (format!("{name} {unit}"), format!("{name} = 1 {unit}")),
                    None if kind.is_empty() => (name.to_owned(), format!("{name} = {name}")),
                    None => (format!("{name}: {kind}"), format!("{name} = {name}")),
                };
                needs.push(need);
                plain.push(one);
                continue;
            };
            let words = book.words(value);
            usual.push(if words.len() <= SHORT {
                format!("{name} = {words}")
            } else {
                name.to_owned()
            });
        }
        let (parts, gives) = made(part);
        let has = parts
            .iter()
            .flat_map(|(_, names)| names.iter().map(|name| (*name).to_owned()));
        let example = example.map_or_else(
            || clip(&format!("{} {{ {} }}", part.name.text, plain.join(", "))),
            str::to_owned,
        );
        Self {
            name: &part.name.text,
            place: &book.place,
            about: first(about(part)),
            needs,
            usual,
            gives: has.chain(gives).filter(|name| name != CITED).collect(),
            example,
        }
    }

    fn whole(&self) -> String {
        let gap = if self.about.is_empty() { "" } else { ": " };
        let mut out = String::new();
        out.line(format_args!(
            "{} {}{gap}{}",
            self.name,
            self.place,
            clip(self.about)
        ));
        for (head, items) in [
            ("needs", &self.needs),
            ("usual", &self.usual),
            ("gives", &self.gives),
        ] {
            if !items.is_empty() {
                out.line(format_args!(
                    "{}",
                    listed(&format!("  {head} "), items, WIDE)
                ));
            }
        }
        out.line(format_args!("  e.g. {}", self.example));
        out
    }

    fn short(&self) -> String {
        let mut line = format!("{} {}", self.name, self.place);
        if !self.needs.is_empty() {
            line = listed(&format!("{line} needs "), &self.needs, WIDE);
        }
        if !self.usual.is_empty() {
            line.add(format_args!(" +{} usual", self.usual.len()));
        }
        if !self.gives.is_empty() {
            line = listed(&format!("{line}; gives "), &self.gives, WIDE);
        }
        line.push('\n');
        line
    }
}

fn found<'b>(books: &'b [Book], shelf: &[String], name: &str) -> Option<(&'b Book, &'b Part)> {
    let near = books
        .iter()
        .filter(|book| shelf.contains(&book.place))
        .find_map(|book| book.part(name).map(|part| (book, part)));
    near.or_else(|| {
        books
            .iter()
            .find_map(|book| book.part(name).map(|part| (book, part)))
    })
}

pub(crate) fn kit(file: &str, names: &[String]) -> Outcome {
    let mut desk = Desk::default();
    let design = !(file == "std" || file.starts_with("std/"));
    if design {
        open(&mut desk, Path::new(file), &mut BTreeSet::new())?;
    } else if file != "std" {
        desk.shelf.push(file.trim_end_matches(".arcl").to_owned());
    }
    let books = library();
    let own = |name: &str| desk.own.iter().any(|book| book.part(name).is_some());
    let every: Vec<&str> = match desk.shelf.first() {
        Some(place) if !design && names.is_empty() => books
            .iter()
            .filter(|book| &book.place == place)
            .flat_map(|book| book.file.parts.iter().map(|part| part.name.text.as_str()))
            .collect(),
        _ => Vec::new(),
    };
    let asked = names.iter().map(String::as_str).chain(every);
    let mut wanted: Vec<&str> = Vec::new();
    for name in asked.chain(desk.calls.iter().map(|call| call.name.as_str())) {
        if !wanted.contains(&name) && !own(name) {
            wanted.push(name);
        }
    }
    let (mut cards, mut lost) = (Vec::new(), Vec::new());
    for name in wanted {
        let Some((book, part)) = found(&books, &desk.shelf, name) else {
            if names.iter().any(|asked| asked == name) {
                lost.push(name.to_owned());
            }
            continue;
        };
        let example = desk.calls.iter().find(|call| call.name == name);
        cards.push(Card::new(
            book,
            part,
            example.map(|call| call.line.as_str()),
        ));
    }
    let whole: Vec<String> = cards.iter().map(Card::whole).collect();
    let fits = whole.iter().map(String::len).sum::<usize>() <= MOST;
    let shown = if fits {
        whole
    } else {
        cards.iter().map(Card::short).collect()
    };
    let (mut out, mut rest) = (String::new(), Vec::new());
    for (card, text) in cards.iter().zip(&shown) {
        if out.len() + text.len() > MOST {
            rest.push(format!("{} {}", card.name, card.place));
        } else {
            out.push_str(text);
        }
    }
    let mut missing = String::new();
    for name in &lost {
        let names: Vec<&str> = books
            .iter()
            .flat_map(|book| book.file.parts.iter().map(|part| part.name.text.as_str()))
            .collect();
        let fix = match arc_syntax::nearest_within(name, names, 2) {
            Some(near) => format!("did you mean `{near}`?"),
            None => format!("`arc search {name}`"),
        };
        missing.line(format_args!("`{name}` is no library part\n    fix: {fix}"));
    }
    if out.is_empty() && missing.is_empty() {
        return Err(format!(
            "{file} calls no library part\n    fix: `arc read std` lists every part; `arc read std --kit PART...` cards the ones the job needs\n"
        ));
    }
    if out.is_empty() {
        return Err(missing);
    }
    if !rest.is_empty() {
        out.line(format_args!("more: {}", rest.join(", ")));
    }
    if !fits {
        out.line(format_args!("whole cards: `arc read std/FILE PART...`"));
    }
    out.push_str(&missing);
    Ok((out, true))
}
