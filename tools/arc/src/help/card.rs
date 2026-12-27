mod examples;
mod llm;
mod summary;

use std::collections::BTreeMap;
use std::sync::Arc;

use arc_design::{about, bundled, share};
use arc_syntax::Lines as _;
use arc_syntax::{ExprKind, File, Member, Part, Source, Span, parse};
use serde::Serialize;

use crate::Outcome;
use crate::show::read::{Pick, listed};
pub(crate) use examples::render as examples;
pub(crate) use llm::render as llm;
pub(crate) use summary::show as card_view;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Size {
    Short,
    Whole,
}

struct Shelf {
    place: String,
    source: Arc<Source>,
    file: File,
}

impl Shelf {
    fn open(path: &str) -> Option<Self> {
        let text = bundled(path)?;
        let name = path.strip_suffix(".arcl").unwrap_or(path);
        let source = Source::new(format!("{name}.arcl"), text);
        let (file, _) = parse(&source);
        Some(Self {
            place: name.to_owned(),
            source,
            file,
        })
    }

    fn words(&self, span: Span) -> &str {
        self.source.text.get(span.start..span.end).unwrap_or("")
    }

    fn short(&self, span: Span, size: Size) -> &str {
        let words = self.words(span);
        if size == Size::Whole || words.len() <= LONG {
            words
        } else {
            "..."
        }
    }

    fn part(&self, name: &str) -> Option<&Part> {
        self.file.parts.iter().find(|part| part.name.text == name)
    }

    fn uses(&self) -> String {
        let uses = self.file.uses.iter().map(|name| name.text.as_str());
        uses.collect::<Vec<_>>().join(" ")
    }

    fn all(&self) -> String {
        let mut out = String::new();
        let uses = self.uses();
        if !uses.is_empty() {
            out.line(format_args!("use {uses}\n"));
        }
        for part in &self.file.parts {
            self.card(part, Size::Short, &mut out);
            out.push('\n');
        }
        out.line(format_args!(
            "next: `arc read {} PART` for one part whole (... marks a long default), `arc read {} PART --source` for one part's text, or `--lines A:B` / `--like WORD`",
            self.place, self.place
        ));
        out
    }

    fn card(&self, part: &Part, size: Size, out: &mut String) {
        let told = about(part);
        let told = if size == Size::Whole {
            told
        } else {
            first(told)
        };
        let gap = if told.is_empty() { "" } else { " — " };
        out.line(format_args!("{}{gap}{told}", part.name.text));
        let ins: Vec<String> = self.inputs(part, size);
        list(out, "in", &ins, "; ");
        let (parts, gives) = made(part);
        let parts: Vec<String> = parts
            .iter()
            .map(|(kind, names)| format!("{}: {kind}", names.join(", ")))
            .collect();
        list(out, "has", &parts, "; ");
        list(out, "gives", &gives, ", ");
    }

    fn inputs(&self, part: &Part, size: Size) -> Vec<String> {
        let each = part.members.iter().filter_map(|member| match member {
            Member::In(input) => Some(match (&input.kind, &input.value) {
                (Some(kind), Some(value)) => format!(
                    "{}: {} = {}",
                    input.name.text,
                    kind.text,
                    self.short(value.span, size)
                ),
                (None, Some(value)) => {
                    format!("{} = {}", input.name.text, self.short(value.span, size))
                }
                (Some(kind), None) => format!("{}: {}", input.name.text, kind.text),
                (None, None) => input.name.text.clone(),
            }),
            _ => None,
        });
        each.collect()
    }

    fn told(&self, part: &Part) -> Card {
        let inputs = part.members.iter().filter_map(|member| match member {
            Member::In(input) => Some(Input {
                name: input.name.text.clone(),
                kind: input.kind.as_ref().map(|kind| kind.text.clone()),
                usual: input
                    .value
                    .as_ref()
                    .map(|value| self.words(value.span).to_owned()),
            }),
            _ => None,
        });
        let (parts, gives) = made(part);
        let has = parts.iter().flat_map(|(kind, names)| {
            names
                .iter()
                .map(|name| ((*name).to_owned(), (*kind).to_owned()))
        });
        Card {
            part: part.name.text.clone(),
            file: self.place.clone(),
            about: about(part).to_owned(),
            inputs: inputs.collect(),
            has: has.collect(),
            gives,
        }
    }
}

#[derive(Serialize)]
struct Input {
    name: String,
    kind: Option<String>,
    #[serde(rename = "default")]
    usual: Option<String>,
}

#[derive(Serialize)]
struct Card {
    part: String,
    file: String,
    about: String,
    #[serde(rename = "in")]
    inputs: Vec<Input>,
    has: BTreeMap<String, String>,
    gives: Vec<String>,
}

#[derive(Serialize)]
struct Unknown {
    part: String,
    problem: String,
    fix: String,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Answer {
    Card(Card),
    Unknown(Unknown),
}

pub(crate) type Made<'p> = (Vec<(&'p str, Vec<&'p str>)>, Vec<String>);

pub(crate) fn made(part: &Part) -> Made<'_> {
    let mut parts: Vec<(&str, Vec<&str>)> = Vec::new();
    let mut gives = Vec::new();
    for member in &part.members {
        let Member::Set(field) = member else {
            continue;
        };
        match &field.value.kind {
            _ if field.name.text == "about" => {}
            ExprKind::Record { of: Some(of), .. } => {
                match parts.iter_mut().find(|(kind, _)| *kind == of.text) {
                    Some((_, names)) => names.push(&field.name.text),
                    None => parts.push((&of.text, vec![&field.name.text])),
                }
            }
            _ => gives.push(field.name.text.clone()),
        }
    }
    (parts, gives)
}

fn list(out: &mut String, label: &str, items: &[String], with: &str) {
    if !items.is_empty() {
        out.line(format_args!("  {label:<5} {}", items.join(with)));
    }
}

const LONG: usize = 40;
const LINE: usize = 100;

fn cut<'t>(about: &'t str, marks: &[&str]) -> &'t str {
    let end = marks.iter().filter_map(|mark| about.find(mark)).min();
    let head = end.and_then(|end| about.get(..end)).unwrap_or(about);
    head.trim_end_matches('.')
}

pub(crate) fn first(about: &str) -> &str {
    cut(about, &[". ", "; "])
}

fn line(about: &str) -> String {
    let head = cut(about, &[". ", "; ", ": ", ", with "]);
    if head.len() <= LINE {
        return head.to_owned();
    }
    let room = head.get(..LINE).map_or(head, |room| {
        room.rsplit_once(' ').map_or(room, |(left, _)| left)
    });
    format!("{room} ...")
}

pub(crate) fn library(path: &str) -> bool {
    let plain = path.strip_suffix(".arcl").unwrap_or(path);
    plain.starts_with("std/")
        && share()
            .parts
            .iter()
            .any(|(file, _)| file.strip_suffix(".arcl") == plain.strip_prefix("std/"))
}

pub(crate) fn index() -> String {
    let mut out = String::new();
    for &(file, text) in &share().parts {
        let name = file.strip_suffix(".arcl").unwrap_or(file);
        let source = Source::new(format!("std/{file}"), text);
        let (parsed, _) = parse(&source);
        for part in &parsed.parts {
            let told = line(about(part));
            let gap = if told.is_empty() { "" } else { " — " };
            out.line(format_args!("{name} {}{gap}{told}", part.name.text));
        }
    }
    out.line(format_args!(
        "next: `arc read std/FILE` for the cards of one file, `arc read std/FILE PART` for one part"
    ));
    out
}

pub(crate) fn missing_library(path: &str) -> String {
    let word = path
        .strip_prefix("std/")
        .unwrap_or(path)
        .trim_end_matches(".arcl");
    let names = share()
        .parts
        .iter()
        .filter_map(|(name, _)| name.strip_suffix(".arcl"));
    let fix = crate::suggest::best(word, names).map_or_else(
        || "`arc read std` lists every file and part".to_owned(),
        |near| format!("did you mean `std/{near}`?"),
    );
    format!("`{path}` is not in the library\n    fix: {fix}\n")
}

fn opened(path: &str) -> Result<Shelf, String> {
    Shelf::open(path).ok_or_else(|| missing_library(path))
}

fn shelves() -> impl Iterator<Item = Shelf> {
    share()
        .parts
        .iter()
        .filter_map(|(file, _)| Shelf::open(&format!("std/{file}")))
}

pub(crate) fn holder(name: &str) -> Option<String> {
    let head = name.split('.').next().unwrap_or(name);
    let shelf = shelves().find(|shelf| shelf.part(head).is_some())?;
    Some(format!("{}.arcl", shelf.place))
}

enum Asked {
    Shelf(Shelf),
    Part(Shelf, String),
    Nothing(Unknown),
}

fn asked(path: &str, names: &[String]) -> Result<Vec<Asked>, String> {
    let own = opened(path)?;
    let each = names.iter().map(|name| {
        if library(name) {
            return opened(name).map(Asked::Shelf);
        }
        let head = name.split('.').next().unwrap_or(name);
        let holds = |shelf: &Shelf| shelf.part(head).is_some();
        let found = if holds(&own) {
            Shelf::open(path)
        } else {
            shelves().find(holds)
        };
        Ok(found.map_or_else(
            || Asked::Nothing(unknown(&own, head)),
            |shelf| Asked::Part(shelf, head.to_owned()),
        ))
    });
    each.collect()
}

fn unknown(own: &Shelf, name: &str) -> Unknown {
    let shelves: Vec<Shelf> = shelves().collect();
    let all = |shelf: &Shelf| -> Vec<String> {
        let parts = shelf.file.parts.iter();
        parts.map(|part| part.name.text.clone()).collect()
    };
    let every: Vec<String> = shelves.iter().flat_map(all).collect();
    let near = crate::suggest::best(name, every.iter().map(String::as_str));
    let near = near.and_then(|near| {
        let shelf = shelves.iter().find(|shelf| shelf.part(near).is_some())?;
        Some(format!("did you mean `{near}` of {}?", shelf.place))
    });
    let own_parts = all(own);
    let (shown, total) = crate::suggest::available_list(name, own_parts.iter().map(String::as_str));
    Unknown {
        part: name.to_owned(),
        problem: format!("no library file has a part `{name}`"),
        fix: near.unwrap_or_else(|| {
            format!(
                "{} has {}",
                own.place,
                crate::suggest::format_available(&shown, total)
            )
        }),
    }
}

fn moved(own: &str, shelf: &Shelf, name: &str, out: &mut String) {
    let own = own.strip_suffix(".arcl").unwrap_or(own);
    if own != shelf.place {
        out.line(format_args!("`{name}` is in {}, not {own}", shelf.place));
    }
}

fn each(path: &str, names: &[String], show: impl Fn(&Shelf, Option<&str>) -> String) -> Outcome {
    let (mut out, mut lost) = (String::new(), String::new());
    for one in asked(path, names)? {
        match one {
            Asked::Shelf(shelf) => out.push_str(&show(&shelf, None)),
            Asked::Part(shelf, name) => {
                moved(path, &shelf, &name, &mut out);
                out.push_str(&show(&shelf, Some(&name)));
            }
            Asked::Nothing(Unknown { problem, fix, .. }) => {
                lost.line(format_args!("{problem}\n    fix: {fix}"));
            }
        }
    }
    if out.is_empty() && !lost.is_empty() {
        return Err(lost);
    }
    out.push_str(&lost);
    Ok((out, lost.is_empty()))
}

pub(crate) fn cards(path: &str, names: &[String]) -> Outcome {
    if names.is_empty() {
        return Ok((opened(path)?.all(), true));
    }
    each(path, names, |shelf, name| {
        let Some(part) = name.and_then(|name| shelf.part(name)) else {
            return shelf.all();
        };
        let mut out = String::new();
        shelf.card(part, Size::Whole, &mut out);
        out
    })
}

pub(crate) enum SourceMode {
    Index,
    Full,
}

pub(crate) struct SourceAsk<'a> {
    pub(crate) mode: SourceMode,
    pub(crate) lines: Option<&'a str>,
    pub(crate) like: &'a [String],
}

impl SourceAsk<'_> {
    fn filtered(&self) -> bool {
        matches!(self.mode, SourceMode::Full) || self.lines.is_some() || !self.like.is_empty()
    }
}

fn part_names(shelf: &Shelf) -> String {
    shelf
        .file
        .parts
        .iter()
        .map(|part| part.name.text.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn index_of(shelf: &Shelf) -> String {
    let lines = shelf.source.text.lines().count();
    format!(
        "{}.arcl: {lines} lines, parts: {}; next: `arc read {} PART --source`, `--lines 1:80`, `--like WORD`, or `--full`\n",
        shelf.place,
        part_names(shelf),
        shelf.place
    )
}

fn missing_part(shelf: &Shelf, name: &str) -> String {
    format!(
        "{} has no part `{name}`\n    fix: {} has {}\n",
        shelf.place,
        shelf.place,
        part_names(shelf)
    )
}

const META_KEYS: [&str; 5] = [
    "about =",
    "source =",
    "dossier =",
    "let signs =",
    "let notes =",
];
const META_KEEP: usize = 96;

fn compact_meta_line(line: &str) -> String {
    let trimmed = line.trim_start();
    if trimmed.len() <= META_KEEP || !META_KEYS.iter().any(|key| trimmed.starts_with(key)) {
        return line.to_owned();
    }
    let indent_len = line.len().saturating_sub(trimmed.len());
    let indent = line.get(..indent_len).unwrap_or("");
    if let Some((lhs, rhs)) = trimmed.split_once('=') {
        let key = lhs.trim_end();
        let val = rhs.trim_start();
        if val.starts_with('"') {
            let inner = val.trim_start_matches('"');
            let mut end = 48.min(inner.len());
            while !inner.is_char_boundary(end) {
                end -= 1;
            }
            let head = inner.get(..end).unwrap_or("");
            return format!("{indent}{key} = \"{head}...\"");
        }
        return format!("{indent}{key} = ...");
    }
    line.to_owned()
}

fn compact_source(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        out.line(format_args!("{}", compact_meta_line(line)));
    }
    out
}

fn source_one(path: &str, one: Asked, ask: &SourceAsk<'_>, out: &mut String, lost: &mut String) {
    let compact = !matches!(ask.mode, SourceMode::Full);
    match one {
        Asked::Shelf(shelf) if !ask.filtered() => out.push_str(&index_of(&shelf)),
        Asked::Shelf(shelf) => {
            match crate::show::read::filter_source(&shelf.source.text, 1, ask.lines, ask.like) {
                Ok(text) => out.push_str(&if compact { compact_source(&text) } else { text }),
                Err(err) => lost.push_str(&err),
            }
        }
        Asked::Part(shelf, name) => {
            let Some(part) = shelf.part(&name) else {
                lost.push_str(&missing_part(&shelf, &name));
                return;
            };
            moved(path, &shelf, &name, out);
            let (slice, offset) = body_at(&shelf.source.text, part.name.span.start);
            match crate::show::read::filter_source(slice, offset, ask.lines, ask.like) {
                Ok(text) => out.push_str(&if compact { compact_source(&text) } else { text }),
                Err(err) => lost.push_str(&err),
            }
        }
        Asked::Nothing(Unknown { problem, fix, .. }) => {
            lost.line(format_args!("{problem}\n    fix: {fix}"));
        }
    }
}

pub(crate) fn source(path: &str, names: &[String], ask: &SourceAsk<'_>) -> Outcome {
    if names.is_empty() {
        let shelf = opened(path)?;
        if !ask.filtered() {
            return Ok((index_of(&shelf), true));
        }
        let text = crate::show::read::filter_source(&shelf.source.text, 1, ask.lines, ask.like)?;
        let out = if matches!(ask.mode, SourceMode::Full) {
            text
        } else {
            compact_source(&text)
        };
        return Ok((out, true));
    }
    let (mut out, mut lost) = (String::new(), String::new());
    for one in asked(path, names)? {
        source_one(path, one, ask, &mut out, &mut lost);
    }
    if out.is_empty() && !lost.is_empty() {
        return Err(lost);
    }
    out.push_str(&lost);
    Ok((out, lost.is_empty()))
}

pub(crate) fn told(path: &str, names: &[String], pick: Pick<'_>) -> Outcome {
    let card = |shelf: &Shelf, part: &Part| -> (Answer, String) {
        let (text, _) = body_at(&shelf.source.text, part.name.span.start);
        (Answer::Card(shelf.told(part)), text.to_owned())
    };
    let all = |shelf: &Shelf| -> Vec<(Answer, String)> {
        let parts = shelf.file.parts.iter();
        parts.map(|part| card(shelf, part)).collect()
    };
    let mut out = Vec::new();
    if path == "std" {
        out.extend(shelves().flat_map(|shelf| all(&shelf)));
    } else if names.is_empty() {
        out.extend(all(&opened(path)?));
    } else {
        for one in asked(path, names)? {
            match one {
                Asked::Shelf(shelf) => out.extend(all(&shelf)),
                Asked::Part(shelf, name) => {
                    out.extend(shelf.part(&name).map(|part| card(&shelf, part)));
                }
                Asked::Nothing(lost) => out.push((Answer::Unknown(lost), String::new())),
            }
        }
    }
    let mut pick = pick;
    if !pick.like.is_empty() {
        let words = pick.words();
        let holds = |(answer, text): &(Answer, String)| match answer {
            Answer::Card(_) => words.hit(text),
            Answer::Unknown(_) => true,
        };
        let found = out
            .iter()
            .any(|one| matches!(one.0, Answer::Card(_)) && holds(one));
        if found {
            out.retain(holds);
            pick.like = &[];
        }
    }
    let answers: Vec<Answer> = out.into_iter().map(|(answer, _)| answer).collect();
    listed(&answers, pick)
}

fn body_at(text: &str, at: usize) -> (&str, usize) {
    let before = text.get(..at).unwrap_or("");
    let start = before.rfind("\npart ").map_or(0, |line| line + 1);
    let offset = 1 + text
        .get(..start)
        .unwrap_or("")
        .bytes()
        .filter(|&byte| byte == b'\n')
        .count();
    let rest = text.get(start..).unwrap_or("");
    let end = rest.find("\n}\n").map_or(rest.len(), |close| close + 3);
    (rest.get(..end).unwrap_or(rest), offset)
}

#[cfg(test)]
#[path = "card.test.rs"]
mod tests;
