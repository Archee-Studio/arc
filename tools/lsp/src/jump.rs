use std::collections::{BTreeMap, BTreeSet};

use arc_design::{FUNCTIONS, Hint, KINDS};
use arc_syntax::{ExprKind, Member, Source, Span, TokenKind, lex};

use crate::names::{Mark, Role, Spot, Symbol, What};
use crate::store::Store;
use crate::view::{View, Wide};

pub(crate) const KEYS: [&str; 23] = [
    "arc", "use", "part", "rule", "in", "let", "join", "check", "on", "for", "where", "say",
    "change", "set", "move", "copy", "delete", "add", "and", "or", "not", "true", "false",
];

pub(crate) type Uses = BTreeMap<String, Vec<(Span, Role)>>;

pub(crate) fn locate(store: &Store, view: &View, symbol: &Symbol) -> Option<Spot> {
    let (file, part) = match symbol {
        Symbol::File(file) => {
            store.parsed(file)?;
            return Some((file.clone(), Span::default()));
        }
        Symbol::Rule(_) | Symbol::Bind { .. } => {
            let made = view.marks.iter().find(|mark| {
                mark.role == Role::Made && matches!(&mark.what, What::Known(own) if own == symbol)
            });
            let name = view.parsed.source.name.clone();
            return made.map(|mark| (name, mark.span));
        }
        Symbol::Part { file, part } | Symbol::Member { file, part, .. } => (file, part),
    };
    let parsed = store.parsed(file)?;
    let mut parts = parsed.file.parts.iter();
    let part = parts.find(|own| own.name.text == *part)?;
    let name = match symbol {
        Symbol::Member { name, .. } => part.member(name).and_then(Member::name)?,
        _ => &part.name,
    };
    Some((file.clone(), name.span))
}

fn target(store: &Store, view: &View, mark: &Mark) -> Option<Spot> {
    match &mark.what {
        What::Known(symbol) => locate(store, view, symbol),
        What::Slot(_, at) | What::Data(at) => at.clone().or_else(|| {
            let before = view.marks.iter().find(|own| {
                own.span.end + 1 == mark.span.start && own.trail.len() < mark.trail.len()
            })?;
            target(store, view, before)
        }),
        What::Solid(_) | What::Face | What::Function(_) | What::Word(_) => None,
    }
}

pub(crate) fn definition(store: &Store, view: &View, offset: usize) -> Option<(Span, Spot)> {
    let mark = view.mark(offset)?;
    Some((mark.span, target(store, view, mark)?))
}

fn symbol_at(view: &View, offset: usize) -> Option<(&Mark, &Symbol)> {
    let mark = view.mark(offset)?;
    match &mark.what {
        What::Known(symbol) => Some((mark, symbol)),
        _ => None,
    }
}

fn of(view: &View, symbol: &Symbol) -> Vec<(Span, Role)> {
    let marks = view.marks.iter();
    marks
        .filter(|mark| matches!(&mark.what, What::Known(own) if own == symbol))
        .map(|mark| (mark.span, mark.role))
        .collect()
}

fn everywhere(store: &Store, hints: &'static [Hint], view: &View, symbol: &Symbol) -> Uses {
    let word = match symbol {
        Symbol::File(file) => {
            let name = file.rsplit('/').next().unwrap_or(file);
            name.strip_suffix(".arcl")
                .or_else(|| name.strip_suffix(".arql"))
                .unwrap_or(name)
        }
        Symbol::Part { part, .. } => part,
        Symbol::Member { name, .. } => name,
        Symbol::Rule(_) | Symbol::Bind { .. } => {
            let name = view.parsed.source.name.clone();
            return BTreeMap::from([(name, of(view, symbol))]);
        }
    };
    let mut names: BTreeSet<String> = store.everything();
    names.insert(view.parsed.source.name.clone());
    let stock = store
        .stock()
        .iter()
        .map(|parsed| parsed.source.name.clone());
    names.extend(stock);
    if let Symbol::Part { file, .. } | Symbol::Member { file, .. } = symbol {
        names.insert(file.clone());
    }
    let holds = |name: &String| {
        store
            .parsed(name)
            .is_some_and(|parsed| parsed.source.text.contains(word))
    };
    let mut out = Uses::new();
    for name in names.into_iter().filter(holds) {
        let found = View::new(store, &name, hints, Wide::Disk).map(|view| of(&view, symbol));
        if let Some(found) = found.filter(|found| !found.is_empty()) {
            out.insert(name, found);
        }
    }
    out
}

pub(crate) fn uses(
    store: &Store,
    hints: &'static [Hint],
    view: &View,
    offset: usize,
) -> Option<Uses> {
    let (_, symbol) = symbol_at(view, offset)?;
    Some(everywhere(store, hints, view, symbol))
}

pub(crate) fn movable(view: &View, offset: usize) -> Result<(Span, &Symbol), String> {
    let (mark, symbol) = symbol_at(view, offset)
        .ok_or_else(|| "only a part, a value, a rule or its names can be renamed".to_owned())?;
    match symbol {
        Symbol::File(_) => Err("rename the file itself, then its `use` lines".to_owned()),
        Symbol::Part { file, .. } | Symbol::Member { file, .. } if file.starts_with("std/") => {
            Err(format!("{file} is built in and cannot be changed"))
        }
        Symbol::Bind { rule, binding } => {
            let own = view.parsed.file.rules.get(*rule).ok_or("missing rule")?;
            let (name, _) = own.binds.get(*binding).ok_or("missing binding")?;
            if own
                .binds
                .iter()
                .any(|(other, _)| other.text == name.text && other.span != name.span)
            {
                return Err(format!(
                    "ambiguous binding `{}` in `{}`",
                    name.text, own.name.text
                ));
            }
            Ok((mark.span, symbol))
        }
        _ => Ok((mark.span, symbol)),
    }
}

fn plain(name: &str) -> bool {
    let (tokens, reports) = lex(&Source::new("", name));
    let single = matches!(tokens.as_slice(), [only, _] if matches!(&only.kind, TokenKind::Word(word) if word == name));
    single && reports.is_empty() && !KEYS.contains(&name)
}

fn taken(store: &Store, view: &View, symbol: &Symbol, name: &str) -> Option<String> {
    match symbol {
        Symbol::Member { file, part, .. } => {
            let parsed = store.parsed(file)?;
            let mut parts = parsed.file.parts.iter();
            let own = parts.find(|own| own.name.text == *part)?;
            let bare = own.members.iter().any(|member| {
                let Member::Set(field) = member else {
                    return false;
                };
                matches!(&field.value.kind, ExprKind::Path(path) if path.text() == name)
            });
            (own.member(name).is_some() || bare)
                .then(|| format!("`{part}` already uses the name `{name}`"))
        }
        Symbol::Part { .. } => {
            let solid = KINDS.iter().any(|kind| kind.name == name);
            if solid || FUNCTIONS.iter().any(|function| function.name == name) {
                return Some(format!("`{name}` is a word of the language"));
            }
            None
        }
        Symbol::Rule(index) => view
            .parsed
            .file
            .rules
            .iter()
            .enumerate()
            .any(|(i, r)| i != *index && r.name.text == name)
            .then(|| format!("this file already declares rule `{name}`")),
        Symbol::Bind { rule, .. } => {
            let own = view.parsed.file.rules.get(*rule)?;
            own.binds
                .iter()
                .any(|(bind, _)| bind.text == name)
                .then(|| format!("`{}` already uses the name `{name}`", own.name.text))
        }
        Symbol::File(_) => None,
    }
}

fn part_conflict(store: &Store, uses: &Uses, name: &str) -> Option<String> {
    uses.keys().find_map(|file| {
        let (library, ..) = store.library(file);
        let seen = library.find(library.root(), name).is_some();
        let parsed = store.parsed(file)?;
        let inside = parsed
            .file
            .parts
            .iter()
            .any(|part| part.member(name).is_some());
        (seen || inside).then(|| format!("{file} already uses the name `{name}`"))
    })
}

pub(crate) fn rename(
    store: &Store,
    hints: &'static [Hint],
    view: &View,
    offset: usize,
    name: &str,
) -> Result<Uses, String> {
    let (_, symbol) = movable(view, offset)?;
    if !plain(name) {
        return Err(format!(
            "`{name}` is not a name; names start with a letter and use letters, digits and _"
        ));
    }
    if let Some(wrong) = taken(store, view, symbol, name) {
        return Err(wrong);
    }
    let found = everywhere(store, hints, view, symbol);
    if matches!(symbol, Symbol::Part { .. })
        && let Some(wrong) = part_conflict(store, &found, name)
    {
        return Err(wrong);
    }
    Ok(found)
}
