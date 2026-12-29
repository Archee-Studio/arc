use std::collections::{BTreeMap, BTreeSet};

use arc_compiler::check::JOIN_WORDS;
use arc_compiler::syntax::{ItemKind, KEYWORDS, TokenKind};
use arc_machine::faces_of;
use arc_sys::fs::Fs as _;

use crate::lsp::desk::Desk;
use crate::lsp::doc::OpenDoc;
use crate::lsp::lens::{Lens, name_of};
use crate::lsp::symbols::{SymbolEntry, SymbolKind};
use crate::lsp::words::{Frame, Role, Words};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompletionKind {
    Keyword,
    Module,
    Face,
    Option,
    Symbol(SymbolKind),
}

impl CompletionKind {
    pub const fn lsp_code(self) -> u32 {
        match self {
            Self::Keyword => 14,
            Self::Module | Self::Symbol(SymbolKind::Layer) => 9,
            Self::Symbol(SymbolKind::Part) => 7,
            Self::Symbol(SymbolKind::Fn | SymbolKind::Test) => 3,
            Self::Symbol(SymbolKind::Type) => 22,
            Self::Symbol(SymbolKind::Enum) => 13,
            Self::Symbol(SymbolKind::EnumVariant) => 20,
            Self::Symbol(SymbolKind::Trait | SymbolKind::Norm) => 8,
            Self::Option | Self::Symbol(SymbolKind::Port | SymbolKind::Param) => 10,
            Self::Face | Self::Symbol(SymbolKind::Field) => 5,
            Self::Symbol(SymbolKind::Rule | SymbolKind::Binding | SymbolKind::Unknown) => 6,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub kind: CompletionKind,
    pub detail: String,
}

struct Offer<'a> {
    prefix: &'a str,
    items: BTreeMap<String, CompletionItem>,
    order: Vec<String>,
}

impl Offer<'_> {
    fn add(&mut self, label: &str, kind: CompletionKind, detail: &str) {
        let named = label.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.');
        if !named || !label.starts_with(self.prefix) || self.items.contains_key(label) {
            return;
        }
        self.order.push(label.to_owned());
        let item = CompletionItem { label: label.to_owned(), kind, detail: detail.to_owned() };
        let _ = self.items.insert(label.to_owned(), item);
    }

    fn entry(&mut self, one: &SymbolEntry) {
        self.add(&one.name, CompletionKind::Symbol(one.kind), &one.signature);
    }

    fn faces(&mut self, shape: &str) {
        for face in faces_of(shape) {
            let name = face.split([',', ' ']).next().unwrap_or(face);
            self.add(name, CompletionKind::Face, &format!("face of a {shape}"));
        }
    }

    fn done(mut self) -> Vec<CompletionItem> {
        self.order.iter().filter_map(|label| self.items.remove(label)).collect()
    }
}

fn inputs<'e>(entry: &'e SymbolEntry) -> impl Iterator<Item = &'e SymbolEntry> {
    entry.children.iter().filter(|one| one.kind == SymbolKind::Param)
}

fn variants(lens: &Lens<'_>, frame: &Frame, offer: &mut Offer<'_>, dot: bool) {
    let Some((call, label)) = frame.call.as_ref().zip(frame.label.as_ref()) else {
        return;
    };
    let Some(found) = lens.find(call) else {
        return;
    };
    let input = found.entry.iter().flat_map(inputs).find(|one| one.name == *label);
    let kind = input.and_then(|one| one.signature.split_once(": ")).map(|(_, kind)| kind.split(' ').next().unwrap_or(kind));
    let Some(kind) = kind else {
        return;
    };
    let near = if found.path == lens.path { lens.find(kind) } else { Lens::new(lens.desk, &found.path, &found.text).find(kind) };
    for one in near.iter().filter_map(|one| one.entry.as_ref()).flat_map(|one| &one.children) {
        if one.kind == SymbolKind::EnumVariant {
            let label = if dot { one.name.clone() } else { format!(".{}", one.name) };
            offer.add(&label, CompletionKind::Symbol(SymbolKind::EnumVariant), kind);
        }
    }
}

fn members(lens: &Lens<'_>, owner: &str, offset: u32, joining: bool, offer: &mut Offer<'_>) {
    let kind = lens.kind_of(owner, offset);
    let shape = kind.unwrap_or(owner);
    if joining {
        offer.faces(shape);
    }
    if let Some(entry) = lens.find(shape).as_ref().and_then(|found| found.entry.as_ref()) {
        entry.children.iter().for_each(|one| offer.entry(one));
    }
    offer.faces(shape);
}

fn folders(desk: &Desk<'_>, typed: &[&str], offer: &mut Offer<'_>) {
    let folder = typed.join("/");
    let head = if folder.is_empty() { String::new() } else { format!("{folder}/") };
    let mut names = BTreeSet::new();
    for path in arc_std::paths() {
        let next = path.strip_prefix(&head).and_then(|rest| rest.split('/').next());
        names.extend(next.map(str::to_owned));
    }
    let place = if folder.is_empty() { "." } else { &folder };
    names.extend(desk.list(place).unwrap_or_default().into_iter().filter(|name| {
        name.ends_with(".arcl") || desk.is_dir(&format!("{head}{name}")).unwrap_or(false)
    }));
    for name in names.iter().filter(|name| !name.starts_with('.')) {
        let name = name.strip_suffix(".arcl").unwrap_or(name);
        offer.add(name, CompletionKind::Module, &format!("{head}{name}"));
    }
}

fn exports(lens: &Lens<'_>, path: &[&str], offer: &mut Offer<'_>) {
    let text = format!("{}.arcl", path.join("/"));
    let Some(source) = crate::files::read_source_with_embedded(lens.desk, &text) else {
        return;
    };
    let other = Lens::new(lens.desk, &text, &source);
    for item in other.file.items.iter().filter(|item| item.is_pub()) {
        if let Some(entry) = name_of(item).and_then(|name| other.find(name)).as_ref().and_then(|one| one.entry.as_ref()) {
            offer.entry(entry);
        }
    }
}

fn anything(lens: &Lens<'_>, offset: u32, joining: bool, offer: &mut Offer<'_>) {
    let item = lens.enclosing(offset);
    let own = item.and_then(name_of).and_then(|name| lens.find(name));
    if let Some(entry) = own.as_ref().and_then(|found| found.entry.as_ref()) {
        entry.children.iter().for_each(|one| offer.entry(one));
    }
    for word in &lens.words.all {
        let inside = item.is_none_or(|item| item.span.start <= word.span.start && word.span.end <= item.span.end);
        if inside && word.role == Role::Declared {
            offer.add(lens.words.text(word), CompletionKind::Symbol(SymbolKind::Binding), "");
        }
    }
    if joining {
        return;
    }
    let tops = lens.file.items.iter().filter(|one| !matches!(one.kind, ItemKind::Test(_))).filter_map(name_of);
    let used = lens.program().and_then(|program| program.modules.first()).map(|own| own.uses.keys());
    for name in tops.chain(used.into_iter().flatten()) {
        if let Some(entry) = lens.find(name).as_ref().and_then(|found| found.entry.as_ref()) {
            offer.entry(entry);
        }
    }
    for (word, _) in KEYWORDS {
        offer.add(word, CompletionKind::Keyword, "");
    }
}

pub(crate) fn complete(desk: &Desk<'_>, doc: &OpenDoc, offset: usize) -> Vec<CompletionItem> {
    let lens = Lens::new(desk, &doc.place.path, &doc.text);
    let whole = doc.text.get(..offset).unwrap_or(&doc.text);
    let start = whole.trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_').len();
    let prefix = whole.get(start..).unwrap_or_default();
    let mut offer = Offer { prefix, items: BTreeMap::new(), order: Vec::new() };
    let before = Words::read(whole.get(..start).unwrap_or_default());
    let place = u32::try_from(start).unwrap_or(u32::MAX);
    let frame = before.around.last().cloned().unwrap_or_default();
    let last = |back: usize| before.all.len().checked_sub(back).and_then(|at| before.all.get(at));
    let line = whole.rsplit('\n').next().unwrap_or_default().trim_start();
    if let Some(path) = line.strip_prefix("use ") {
        let (path, group) = path.split_once('{').map_or((path, false), |(path, _)| (path, true));
        let mut typed: Vec<&str> = path.split('.').filter(|one| !one.is_empty()).collect();
        if group {
            exports(&lens, &typed, &mut offer);
        } else {
            if !path.ends_with('.') {
                let _ = typed.pop();
            }
            folders(desk, &typed, &mut offer);
            exports(&lens, &typed, &mut offer);
        }
        return offer.done();
    }
    let kind = last(1).map(|word| word.kind);
    if kind == Some(TokenKind::Dot) {
        match last(2) {
            Some(owner) if owner.kind == TokenKind::Ident => {
                members(&lens, before.text(owner), place, frame.joining, &mut offer);
            }
            Some(owner) if owner.kind == TokenKind::SelfKw => {
                let own = lens.enclosing(place).and_then(name_of).and_then(|name| lens.find(name));
                let entry = own.as_ref().and_then(|found| found.entry.as_ref());
                entry.iter().flat_map(|one| &one.children).for_each(|one| offer.entry(one));
            }
            _ => variants(&lens, &frame, &mut offer, true),
        }
        return offer.done();
    }
    if frame.label.is_none() && frame.join {
        for word in JOIN_WORDS.iter().filter(|word| !frame.given.iter().any(|one| one == *word)) {
            offer.add(word, CompletionKind::Option, "place of the join");
        }
        return offer.done();
    }
    let called = frame.call.as_ref().and_then(|call| lens.find(call));
    if let (None, Some(entry)) = (&frame.label, called.as_ref().and_then(|found| found.entry.as_ref())) {
        for one in inputs(entry).filter(|one| !frame.given.contains(&one.name)) {
            offer.entry(one);
        }
        if entry.kind == SymbolKind::Part {
            return offer.done();
        }
    }
    variants(&lens, &frame, &mut offer, false);
    anything(&lens, place, frame.joining, &mut offer);
    offer.done()
}
