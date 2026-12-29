use super::{Engine, Member, Of, Scope};
use arc_syntax::Report;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default)]
pub(crate) struct FastHash(u64);

impl Hasher for FastHash {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h = (h.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
        self.0 = h;
    }

    fn write_u32(&mut self, value: u32) {
        self.0 = (self.0.rotate_left(5) ^ u64::from(value)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_usize(&mut self, value: usize) {
        let v = u64::try_from(value).unwrap_or(u64::MAX);
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

pub(crate) type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHash>>;
pub(crate) type FastSet<T> = HashSet<T, BuildHasherDefault<FastHash>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Symbol(u32);

impl Symbol {
    #[must_use]
    pub(crate) fn index(self) -> Option<usize> {
        usize::try_from(self.0).ok()
    }
}

#[derive(Default)]
pub(crate) struct Interner {
    map: FastMap<String, Symbol>,
    words: Vec<String>,
}

impl Interner {
    pub(crate) fn intern(&mut self, name: &str) -> Symbol {
        if let Some(&sym) = self.map.get(name) {
            return sym;
        }
        let id = u32::try_from(self.words.len()).unwrap_or(u32::MAX);
        let sym = Symbol(id);
        let owned = name.to_owned();
        self.words.push(owned.clone());
        self.map.insert(owned, sym);
        sym
    }

    pub(crate) fn get(&self, name: &str) -> Option<Symbol> {
        self.map.get(name).copied()
    }

    pub(crate) fn resolve(&self, sym: Symbol) -> Option<&str> {
        self.words.get(sym.index()?).map(String::as_str)
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.words.len()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ReportKey {
    file: String,
    line: usize,
    column: usize,
    width: usize,
    message: String,
    fix: String,
    code: Option<&'static str>,
}

impl ReportKey {
    fn of(report: &Report) -> Self {
        Self {
            file: report.file.clone(),
            line: report.line,
            column: report.column,
            width: report.width,
            message: report.message.clone(),
            fix: report.fix.clone(),
            code: report.code,
        }
    }
}

#[derive(Default)]
pub(crate) struct ReportSet {
    items: Vec<Report>,
    seen: HashSet<ReportKey>,
}

impl ReportSet {
    pub(crate) fn push(&mut self, report: Report) -> bool {
        let key = ReportKey::of(&report);
        if self.seen.insert(key) {
            self.items.push(report);
            true
        } else {
            false
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.items.len()
    }

    pub(crate) fn truncate(&mut self, len: usize) {
        if len >= self.items.len() {
            return;
        }
        for removed in self.items.drain(len..) {
            self.seen.remove(&ReportKey::of(&removed));
        }
    }

    pub(crate) fn take(&mut self) -> Vec<Report> {
        self.seen.clear();
        std::mem::take(&mut self.items)
    }
}

type Members<'a> = FastMap<Symbol, &'a Member>;
pub(super) type Index<'a> = RefCell<FastMap<(usize, usize), Members<'a>>>;

impl<'a> Engine<'a> {
    pub(crate) fn intern(&self, name: &str) -> Symbol {
        self.symbols.borrow_mut().intern(name)
    }

    pub(crate) fn source_line(&self, file: usize, offset: usize) -> usize {
        let Some(loaded) = self.library.files.get(file) else {
            return 1;
        };
        let text = &loaded.source.text;
        if !text.is_char_boundary(offset) {
            return 1;
        }
        let mut files = self.breaks.borrow_mut();
        let breaks = files
            .entry(file)
            .or_insert_with(|| text.match_indices('\n').map(|(at, _)| at).collect());
        breaks.partition_point(|at| *at < offset) + 1
    }

    pub(crate) fn member(&self, scope: &Scope<'a>, name: &str) -> Option<&'a Member> {
        let Of::Part(file, part) = scope.of else {
            return None;
        };
        let mut names = self.names.borrow_mut();
        let members = names.entry((file, part)).or_insert_with(|| {
            let mut map = FastMap::default();
            let mut interner = self.symbols.borrow_mut();
            for member in self.members(scope) {
                if let Some(name) = member.name() {
                    let sym = interner.intern(name.text.as_str());
                    map.entry(sym).or_insert(member);
                }
            }
            map
        });
        let sym = self.symbols.borrow().get(name)?;
        members.get(&sym).copied()
    }

    pub(super) fn known(&self, scope: &Scope<'a>) -> Vec<&'a str> {
        match scope.of {
            Of::Solid(kind) => kind.slots.iter().map(|slot| slot.name).collect(),
            Of::Part(..) => self
                .members(scope)
                .iter()
                .filter_map(|member| match member {
                    Member::In(input) => Some(input.name.text.as_str()),
                    Member::Let(field) | Member::Seal(field) | Member::Set(field) => {
                        Some(field.name.text.as_str())
                    }
                    Member::Join(_) | Member::Check { .. } | Member::When { .. } => None,
                })
                .collect(),
        }
    }

    pub(crate) fn is_hint(&self, name: &str) -> bool {
        self.ask.hints.contains(&name)
    }

    pub(crate) fn has(&self, scope: &Scope<'a>, name: &str) -> bool {
        let declared = match scope.of {
            Of::Solid(kind) => kind.slots.iter().any(|slot| slot.name == name),
            Of::Part(..) => self.member(scope, name).is_some(),
        };
        declared
            || self.when_has(scope, name)
            || (self.is_hint(name) && scope.given(name).is_some())
            || scope.told(name).is_some()
    }

    fn when_has(&self, scope: &Scope<'a>, name: &str) -> bool {
        fn scan(members: &[Member], name: &str) -> bool {
            members.iter().any(|m| match m {
                Member::When { members: inner, .. } => scan(inner, name),
                other => other.name().is_some_and(|n| n.text == name),
            })
        }
        self.members(scope).iter().any(|m| match m {
            Member::When { members: inner, .. } => scan(inner, name),
            _ => false,
        })
    }
}

impl<'a> Scope<'a> {
    pub(crate) fn given(&self, name: &str) -> Option<&'a crate::eval::Field> {
        self.given
            .iter()
            .find(|field| field.name.text == name)
            .or_else(|| self.spread_fields.get(name).copied())
    }

    pub(crate) fn told(&self, name: &str) -> Option<&'a crate::eval::Field> {
        let part = matches!(self.of, Of::Part(..));
        (name == crate::eval::ROLE || (part && name == crate::eval::STUFF))
            .then(|| self.given(name))
            .flatten()
    }

    pub(crate) fn values(
        &self,
        interner: &Interner,
    ) -> std::collections::BTreeMap<String, crate::value::Value> {
        let state = self.state.borrow();
        state
            .iter()
            .filter_map(|(&sym, state)| match state {
                crate::eval::State::Done(value) => interner
                    .resolve(sym)
                    .map(|name| (name.to_owned(), value.clone())),
                crate::eval::State::Busy
                | crate::eval::State::Absent
                | crate::eval::State::Range { .. }
                | crate::eval::State::Failed => None,
            })
            .collect()
    }

    pub(crate) fn home_file(&self, engine: &Engine<'a>) -> usize {
        self.home
            .and_then(|home| engine.scope(home).ok())
            .map_or(self.file, |home| home.file)
    }
}
