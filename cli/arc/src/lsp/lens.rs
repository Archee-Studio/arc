use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use arc_compiler::eval::{Program, ProgramEnv};
use arc_compiler::syntax::{File, Item, ItemKind, Span, TokenKind, parse};

use crate::files::read_source_with_embedded;
use crate::lsp::desk::Desk;
use crate::lsp::symbols::SymbolEntry;
use crate::lsp::symbols_build::index_item;
use crate::lsp::text::LineIndex;
use crate::lsp::words::{Role, Word, Words};

const HOPS: usize = 16;

#[derive(Debug)]
pub(crate) struct Found {
    pub(crate) path: String,
    pub(crate) text: String,
    pub(crate) name: String,
    pub(crate) span: Span,
    pub(crate) entry: Option<SymbolEntry>,
}

#[derive(Debug, Clone)]
pub(crate) struct Target {
    pub(crate) found: Rc<Found>,
    pub(crate) member: Option<String>,
}

impl Target {
    pub(crate) fn same(&self, other: &Self) -> bool {
        self.found.path == other.found.path && self.found.span == other.found.span && self.member == other.member
    }

    pub(crate) fn declared(&self) -> Span {
        let words = Words::read(&self.found.text);
        let within = self.found.span;
        let wanted = self.member.as_deref().unwrap_or(&self.found.name);
        let fits = |word: &&Word| {
            let inside = within.start <= word.span.start && word.span.end <= within.end;
            let role = self.member.is_none() || word.role == Role::Declared;
            inside && role && word.kind == TokenKind::Ident && words.text(word) == wanted
        };
        words.all.iter().find(fits).map_or(within, |word| word.span)
    }
}

pub(crate) struct Lens<'a> {
    pub(crate) desk: &'a Desk<'a>,
    pub(crate) path: &'a str,
    pub(crate) text: &'a str,
    pub(crate) file: File,
    pub(crate) words: Words<'a>,
    program: OnceCell<Option<Program>>,
    seen: RefCell<BTreeMap<String, Option<Rc<Found>>>>,
}

pub(crate) const fn name_of(item: &Item) -> Option<&String> {
    match &item.kind {
        ItemKind::Part(one) => Some(&one.name),
        ItemKind::Port(one) => Some(&one.name),
        ItemKind::Fn(one) => Some(&one.name),
        ItemKind::Type(one) => Some(&one.name),
        ItemKind::Enum(one) => Some(&one.name),
        ItemKind::Trait(one) => Some(&one.name),
        ItemKind::Layer(one) => Some(&one.name),
        ItemKind::Test(one) => Some(&one.name),
        ItemKind::Use(_) | ItemKind::Package(_) | ItemKind::Workspace(_) => None,
    }
}

fn declares(module: &ProgramEnv, name: &str) -> bool {
    module.parts.contains_key(name)
        || module.fns.contains_key(name)
        || module.enums.contains_key(name)
        || module.types.contains_key(name)
        || module.traits.contains_key(name)
        || module.layers.contains_key(name)
        || module.ports.contains_key(name)
}

impl<'a> Lens<'a> {
    pub(crate) fn new(desk: &'a Desk<'a>, path: &'a str, text: &'a str) -> Self {
        Self {
            desk,
            path,
            text,
            file: parse(text).file,
            words: Words::read(text),
            program: OnceCell::new(),
            seen: RefCell::default(),
        }
    }

    pub(crate) fn program(&self) -> Option<&Program> {
        let load = || {
            let uses = self.file.items.iter().filter(|item| matches!(item.kind, ItemKind::Use(_)));
            let head: Vec<&str> = uses.map(|item| item.span.slice(self.text)).collect();
            let head = head.join("\n");
            let read = |path: &str| {
                if path == self.path { Some(head.clone()) } else { read_source_with_embedded(self.desk, path) }
            };
            Program::load(self.path, &read).ok()
        };
        self.program.get_or_init(load).as_ref()
    }

    fn found(path: &str, text: &str, item: &Item) -> Found {
        Found {
            path: path.to_owned(),
            text: text.to_owned(),
            name: name_of(item).cloned().unwrap_or_default(),
            span: item.span,
            entry: index_item(item, &LineIndex::build(text)),
        }
    }

    fn search(&self, name: &str) -> Option<Found> {
        let named = |item: &&Item| name_of(item).is_some_and(|one| one == name) && !matches!(item.kind, ItemKind::Test(_));
        if let Some(item) = self.file.items.iter().find(named) {
            return Some(Self::found(self.path, self.text, item));
        }
        let program = self.program()?;
        let (mut at, mut name) = (0_usize, name.to_owned());
        for _ in 0..HOPS {
            let module = program.modules.get(at)?;
            if at > 0 && declares(module, &name) {
                let path = program.paths.get(at)?;
                let text = read_source_with_embedded(self.desk, path)?;
                let file = parse(&text).file;
                let item = file.items.iter().find(|item| name_of(item) == Some(&name))?;
                return Some(Self::found(path, &text, item));
            }
            (at, name) = module.uses.get(&name)?.clone();
        }
        None
    }

    pub(crate) fn find(&self, name: &str) -> Option<Rc<Found>> {
        if let Some(known) = self.seen.borrow().get(name) {
            return known.clone();
        }
        let found = self.search(name).map(Rc::new);
        let _ = self.seen.borrow_mut().insert(name.to_owned(), found.clone());
        found
    }

    pub(crate) fn enclosing(&self, offset: u32) -> Option<&Item> {
        self.file.items.iter().find(|item| item.span.start <= offset && offset <= item.span.end)
    }

    pub(crate) fn kind_of(&self, owner: &str, offset: u32) -> Option<&'a str> {
        let whole = Span::new(0, u32::try_from(self.text.len()).unwrap_or(u32::MAX));
        self.words.given_to(owner, self.enclosing(offset).map_or(whole, |item| item.span))
    }

    fn is_local(&self, name: &str, item: &Item) -> bool {
        let inside = |word: &&Word| item.span.start <= word.span.start && word.span.end <= item.span.end;
        self.words.all.iter().filter(inside).any(|word| word.role == Role::Declared && self.words.text(word) == name)
    }

    pub(crate) fn target(&self, at: usize) -> Option<Target> {
        let word = self.words.all.get(at)?;
        let name = self.words.text(word);
        let member = |found: Rc<Found>| Target { found, member: Some(name.to_owned()) };
        match &word.role {
            Role::JoinOption => None,
            Role::Input(call) => self.find(call).map(member),
            Role::Field => {
                let owner = self.words.all.get(at.checked_sub(2)?)?;
                let owner_name = self.words.text(owner);
                if owner.kind == TokenKind::SelfKw {
                    let item = self.enclosing(word.span.start)?;
                    return Some(member(Rc::new(Self::found(self.path, self.text, item))));
                }
                if owner.kind != TokenKind::Ident || owner.role == Role::Field {
                    return None;
                }
                let kind = self.kind_of(owner_name, word.span.start).unwrap_or(owner_name);
                self.find(kind).map(member)
            }
            Role::Plain | Role::Declared => {
                let item = self.enclosing(word.span.start)?;
                let own = matches!(name_of(item), Some(one) if one == name);
                if !own && !matches!(item.kind, ItemKind::Use(_)) && self.is_local(name, item) {
                    return Some(member(Rc::new(Self::found(self.path, self.text, item))));
                }
                self.find(name).map(|found| Target { found, member: None })
            }
        }
    }
}
