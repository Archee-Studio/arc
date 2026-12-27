mod item;

use std::collections::HashSet;

use arc_design::{
    FUNCTIONS, HINTS, Hint, Holds, JOINS, KINDS, Parsed, Value, Word, about, form, inputs,
};
use arc_syntax::{Basis, TokenKind, units};
use lsp_types::{CompletionItem, CompletionItemKind as Sort};

use item::{Offer, finish, offer};

use crate::hover::{short, written};
use crate::names::{Home, Ty, faces, named};
use crate::spot::{Frame, Here};
use crate::store::Store;
use crate::text::Lines;
use crate::view::{View, ruled};

const KINDS_OF_VALUE: [&str; 20] = [
    "length",
    "angle",
    "number",
    "text",
    "flag",
    "list",
    "record",
    "part",
    "force",
    "torque",
    "stress",
    "power",
    "rate",
    "mass",
    "time",
    "temperature",
    "velocity",
    "acceleration",
    "volume",
    "any",
];
const OWN: [&str; 5] = ["name", "path", "of", "copies", "assumed"];

struct Desk<'v> {
    store: &'v Store,
    view: &'v View,
    hints: &'static [Hint],
    here: Here,
}

#[derive(Clone, Copy)]
struct Inner {
    words: &'static [Word],
    holds: Option<Holds>,
}

fn field(name: &str, detail: &str, note: &str) -> Offer {
    offer(name, Sort::FIELD, detail)
        .note(note)
        .insert(format!("{name} = "))
}

fn holds(holds: Holds) -> &'static str {
    match holds {
        Holds::Plain(kind) => kind,
        Holds::One(_) => "text",
        Holds::Place => "place",
        Holds::Record(_) => "record",
    }
}

fn flags(out: &mut Vec<Offer>) {
    out.extend(["true", "false"].map(|word| offer(word, Sort::KEYWORD, "flag")));
}

impl Desk<'_> {
    fn home(&self) -> Option<Home<'_>> {
        self.view.home(self.here.part()?)
    }

    fn inner(&self) -> Option<Inner> {
        let mut frames = self.here.frames.iter();
        let words = frames.by_ref().find_map(|frame| match frame {
            Frame::Record {
                of: None,
                name: Some(name),
            } => self.hints.iter().find(|hint| hint.name == name),
            _ => None,
        })?;
        let mut inner = Inner {
            words: words.words,
            holds: None,
        };
        let step = |inner: Inner, name: &str| {
            let word = inner.words.iter().find(|word| word.name == name);
            match word.map(|word| word.holds) {
                Some(Holds::Record(words)) => Inner { words, holds: None },
                holds => Inner { words: &[], holds },
            }
        };
        for frame in frames {
            let (Frame::Record { name, .. } | Frame::List { name }) = frame else {
                continue;
            };
            if let Some(name) = name {
                inner = step(inner, name);
            }
        }
        if let [TokenKind::Word(name), TokenKind::Mark("="), ..] = self.here.line.as_slice()
            && !matches!(self.here.frames.last(), Some(Frame::List { .. }))
        {
            inner = step(inner, name);
        }
        Some(inner)
    }

    fn own(&self, out: &mut Vec<Offer>) {
        let Some(home) = self.home() else { return };
        self.members(home, out);
        out.extend(FUNCTIONS.iter().map(|function| {
            offer(function.name, Sort::FUNCTION, function.form)
                .note(function.note)
                .insert(format!("{}(", function.name))
        }));
        out.push(offer("pi", Sort::CONSTANT, "number"));
        flags(out);
    }

    fn members(&self, home: Home<'_>, out: &mut Vec<Offer>) {
        let Some(part) = home.body() else { return };
        for member in &part.members {
            let Some(name) = member.name() else { continue };
            let text = written(self.store, home.name(), &part.name.text, &name.text);
            let sort = match member {
                arc_syntax::Member::In(_) => Sort::VARIABLE,
                _ => Sort::FIELD,
            };
            out.push(offer(&name.text, sort, text.unwrap_or_default()));
        }
    }

    fn types(&self, out: &mut Vec<Offer>) {
        for kind in &KINDS {
            let slots = kind.slots.iter().filter(|slot| slot.need);
            let slots = slots.map(|slot| slot.name).collect::<Vec<_>>().join(", ");
            let detail = format!("{} {{ {slots} }}", kind.name);
            out.push(offer(kind.name, Sort::STRUCT, detail).note(kind.note));
        }
        let Some(library) = &self.view.library else {
            return;
        };
        let file = library.root();
        for name in library.visible(file) {
            let Some((file, at)) = library.find(file, name) else {
                continue;
            };
            let Some(part) = library.part((file, at)) else {
                continue;
            };
            if Some(name) == self.here.part() {
                continue;
            }
            let source = library.files.get(file).map(|loaded| &loaded.source);
            let detail = source.map_or_else(String::new, |source| form(source, part));
            out.push(offer(name, Sort::CLASS, detail).note(about(part)));
        }
        for parsed in self.store.stock() {
            let file = parsed.source.name.trim_end_matches(".arcl");
            for part in &parsed.file.parts {
                let name = part.name.text.as_str();
                if library.find(library.root(), name).is_none() {
                    let found = offer(name, Sort::CLASS, form(&parsed.source, part));
                    out.push(Offer {
                        import: Some(file.to_owned()),
                        ..found.note(about(part))
                    });
                }
            }
        }
    }

    fn things(&self, out: &mut Vec<Offer>) {
        let Some(home) = self.home() else { return };
        let Some(part) = home.body() else { return };
        for member in &part.members {
            let arc_syntax::Member::Set(field) = member else {
                continue;
            };
            if let Some((of, ..)) = home.made(field) {
                out.push(offer(&field.name.text, Sort::FIELD, of.text.as_str()));
            }
        }
    }

    fn after(&self, home: Home<'_>, chain: &[String], out: &mut Vec<Offer>) {
        let ty = home.reach(chain.iter().map(String::as_str));
        self.inside(ty, out);
        if out.is_empty() {
            for (_, value) in self.view.values(home.part, chain).into_iter().take(1) {
                if let Value::Record(fields) = value {
                    let fields = fields.iter();
                    out.extend(
                        fields.map(|(name, value)| {
                            offer(name, Sort::FIELD, short(&value.to_string()))
                        }),
                    );
                }
            }
        }
    }

    fn inside(&self, ty: Ty<'_>, out: &mut Vec<Offer>) {
        match ty {
            Ty::Part(home) => {
                self.members(home, out);
                out.extend(["start", "end"].map(|name| offer(name, Sort::PROPERTY, "face")));
            }
            Ty::Solid(kind, _) => {
                let slots = kind.slots.iter();
                out.extend(
                    slots.map(|slot| offer(slot.name, Sort::FIELD, slot.kind).note(slot.note)),
                );
                let faces = faces(kind).filter(|face| !face.contains(' '));
                out.extend(faces.map(|face| offer(face, Sort::PROPERTY, "face")));
                if kind.name == "extrude" {
                    out.push(offer("side1", Sort::PROPERTY, "face"));
                }
            }
            Ty::Data(_, fields) => {
                let names = fields.iter().map(|field| field.name.text.as_str());
                out.extend(names.map(|name| offer(name, Sort::FIELD, "")));
            }
            Ty::Blank => {}
        }
    }

    fn fields(&self, of: &str, out: &mut Vec<Offer>) {
        let Some(home) = self.home() else { return };
        match home.ty(of, &[]) {
            Ty::Solid(kind, _) => out.extend(kind.slots.iter().map(|slot| {
                if slot.need {
                    field(slot.name, slot.kind, slot.note)
                } else {
                    field(slot.name, &format!("{}, optional", slot.kind), slot.note)
                }
            })),
            Ty::Part(target) => {
                let loaded = target.library.files.get(target.file);
                if let Some((loaded, part)) = loaded.zip(target.body()) {
                    let inputs = inputs(&loaded.source, part).into_iter();
                    out.extend(inputs.map(|(name, form)| field(&name, &form, "")));
                }
            }
            Ty::Data(..) | Ty::Blank => {}
        }
        self.hinted(out);
    }

    fn hinted(&self, out: &mut Vec<Offer>) {
        let hints = self.hints.iter().filter(|hint| HINTS.contains(&hint.name));
        out.extend(hints.map(|hint| field(hint.name, "record", hint.note)));
    }

    fn quoted(&self, typed: &str, out: &mut Vec<Offer>) {
        match self.inner().and_then(|inner| inner.holds) {
            Some(Holds::One(words)) => {
                out.extend(words.iter().map(|word| offer(word, Sort::ENUM_MEMBER, "")));
            }
            Some(Holds::Place) => {
                let Some(home) = self.home() else { return };
                let mut chain: Vec<String> = typed.split('.').map(str::to_owned).collect();
                chain.pop();
                if chain.is_empty() {
                    self.members(home, out);
                } else {
                    self.after(home, &chain, out);
                }
            }
            _ => {}
        }
    }

    fn worth(&self, out: &mut Vec<Offer>) {
        match self.inner().and_then(|inner| inner.holds) {
            Some(Holds::One(words)) => {
                let quote =
                    |word: &&str| offer(word, Sort::ENUM_MEMBER, "").insert(format!("\"{word}\""));
                out.extend(words.iter().map(quote));
            }
            Some(Holds::Plain("flag")) => flags(out),
            _ => self.own(out),
        }
    }

    fn statement(&self, out: &mut Vec<Offer>) {
        let line = self.here.line.as_slice();
        let set = line.contains(&TokenKind::Mark("="));
        match self.here.lead() {
            None => {
                for (word, note) in [
                    ("in", "an input"),
                    ("let", "a helper value"),
                    ("join", "where a piece goes"),
                    ("check", "what must hold"),
                ] {
                    out.push(offer(word, Sort::KEYWORD, note).insert(format!("{word} ")));
                }
                for name in ["name", "material", "about"] {
                    out.push(field(name, "text", ""));
                }
                self.hinted(out);
            }
            Some("join") => match self.here.last() {
                Some("join" | "," | "on" | "in") => self.things(out),
                _ => {
                    out.push(offer("on", Sort::KEYWORD, "stands on that face"));
                    out.push(offer("in", Sort::KEYWORD, "sinks into that face"));
                }
            },
            Some("in") if self.here.last() == Some(":") => {
                out.extend(KINDS_OF_VALUE.map(|name| offer(name, Sort::KEYWORD, "")));
            }
            Some("check") => self.own(out),
            Some("in" | "let") if !set => {}
            Some(_) if line.len() == 2 && set => {
                self.types(out);
                self.own(out);
            }
            Some(_) if set => self.own(out),
            Some(_) => {}
        }
    }

    fn clause(&self, rule: &str, out: &mut Vec<Offer>) {
        let mut rules = self.view.parsed.file.rules.iter();
        let binds = rules
            .find(|own| own.name.text == rule)
            .map_or(&[][..], |rule| rule.binds.as_slice());
        match self.here.lead() {
            None => out.extend(
                ["for", "where", "check", "say"]
                    .map(|word| offer(word, Sort::KEYWORD, "").insert(format!("{word} "))),
            ),
            Some("for") if self.here.last() == Some("in") => {
                let all = ["part", "solid"].map(|name| offer(name, Sort::KEYWORD, "all of them"));
                out.extend(all);
                out.extend(
                    KINDS
                        .iter()
                        .map(|kind| offer(kind.name, Sort::STRUCT, kind.note)),
                );
                let parts = |parsed: &Parsed, out: &mut Vec<Offer>| {
                    out.extend(parsed.file.parts.iter().map(|part| {
                        offer(&part.name.text, Sort::CLASS, parsed.source.name.as_str())
                            .note(about(part))
                    }));
                };
                for parsed in self.store.open.values().chain(self.store.stock()) {
                    parts(parsed, out);
                }
            }
            Some("for" | "say") => {}
            Some(_) => {
                let names = binds.iter().map(|(name, kind)| (&name.text, &kind.text));
                out.extend(
                    names.map(|(name, kind)| offer(name, Sort::VARIABLE, format!("in {kind}"))),
                );
                out.extend(FUNCTIONS.iter().map(|function| {
                    offer(function.name, Sort::FUNCTION, function.form).note(function.note)
                }));
                flags(out);
            }
        }
    }

    fn bound(&self, rule: &str, chain: &[String], out: &mut Vec<Offer>) {
        let mut rules = self.view.parsed.file.rules.iter();
        let Some((first, rest)) = chain.split_first() else {
            return;
        };
        let bind = rules
            .find(|own| own.name.text == rule)
            .and_then(|rule| rule.binds.iter().find(|(name, _)| name.text == *first));
        let Some((_, kind)) = bind else { return };
        let mut ty = named(&self.view.far, &kind.text);
        for name in rest {
            ty = ty.step(name, 0).map_or(Ty::Blank, |(_, ty)| ty);
        }
        self.inside(ty, out);
        if rest.is_empty() {
            out.extend(OWN.map(|name| offer(name, Sort::PROPERTY, "")));
        }
    }

    fn top(&self, out: &mut Vec<Offer>) {
        if self.here.lead() == Some("use") {
            let files = self.store.stock().iter();
            out.extend(files.map(|parsed| {
                let name = parsed.source.name.trim_end_matches(".arcl");
                let parts = parsed.file.parts.iter().map(|part| part.name.text.as_str());
                offer(name, Sort::FILE, parts.collect::<Vec<_>>().join(", "))
            }));
            let own = &self.view.parsed.source.name;
            let beside = self.store.beside(own).into_iter();
            out.extend(beside.map(|stem| offer(&format!("./{stem}"), Sort::FILE, "")));
        } else if self.here.line.is_empty() {
            let words: &[&str] = if ruled(&self.view.parsed.source.name) {
                &["rule", "change", "use"]
            } else {
                &["part", "use"]
            };
            out.extend(
                words
                    .iter()
                    .map(|word| offer(word, Sort::KEYWORD, "").insert(format!("{word} "))),
            );
        }
    }

    fn offers(&self) -> Vec<Offer> {
        let mut out = Vec::new();
        let frames = &self.here.frames;
        let rule = frames.iter().find_map(|frame| match frame {
            Frame::Rule(name) => Some(name.as_str()),
            _ => None,
        });
        if let Some(typed) = &self.here.quoted {
            self.quoted(typed, &mut out);
        } else if self.here.counted {
            out.extend(units().map(|(name, what)| offer(name, Sort::UNIT, what)));
        } else if self.here.last() == Some(".") {
            let chain = self.here.chain().unwrap_or_default();
            match (rule, self.home()) {
                (Some(rule), _) => self.bound(rule, &chain, &mut out),
                (None, Some(home)) => self.after(home, &chain, &mut out),
                (None, None) => {}
            }
        } else if let Some(rule) = rule {
            self.clause(rule, &mut out);
        } else {
            match frames.last() {
                None => self.top(&mut out),
                Some(Frame::Part(_)) => self.statement(&mut out),
                Some(Frame::Join) if self.here.line.is_empty() => {
                    let words = JOINS.iter();
                    out.extend(words.map(|word| field(word.name, holds(word.holds), word.note)));
                }
                Some(Frame::Record { of, .. }) if self.here.line.is_empty() => {
                    match (of, self.inner()) {
                        (Some(of), _) => self.fields(of, &mut out),
                        (None, Some(inner)) => out.extend(
                            inner
                                .words
                                .iter()
                                .map(|word| field(word.name, holds(word.holds), word.note)),
                        ),
                        (None, None) => {}
                    }
                    if self.here.given.len() > 8 {
                        let given: HashSet<&str> =
                            self.here.given.iter().map(String::as_str).collect();
                        out.retain(|offer| !given.contains(offer.label.as_str()));
                    } else {
                        out.retain(|offer| !self.here.given.contains(&offer.label));
                    }
                }
                Some(_) => self.worth(&mut out),
            }
        }
        if self.here.valued() {
            let words = Basis::ALL.map(Basis::text);
            out.extend(words.map(|word| offer(word, Sort::KEYWORD, "where it comes from")));
        }
        out
    }
}

pub(crate) fn complete(
    store: &Store,
    view: &View,
    hints: &'static [Hint],
    offset: usize,
) -> Vec<CompletionItem> {
    let text = view.parsed.source.text.as_str();
    let mut here = Here::new(text, offset);
    let mut typed = here.typed;
    if here.frames.is_empty() && here.lead() == Some("use") {
        let before = text.get(..offset).unwrap_or(text);
        typed.start = before
            .char_indices()
            .rev()
            .find(|(_, ch)| ch.is_whitespace())
            .map_or(offset, |(at, ch)| at + ch.len_utf8());
    }
    if let Some(dot) = here.quoted.as_ref().and_then(|text| text.rfind('.')) {
        typed.start += dot + 1;
    }
    here.typed = typed;
    let lines = Lines::new(text);
    let scope = if here
        .frames
        .iter()
        .any(|f| matches!(f, Frame::Record { of: None, name: Some(n) } if n == "cad"))
    {
        item::Scope::Cad
    } else {
        item::Scope::Other
    };
    let desk = Desk {
        store,
        view,
        hints,
        here,
    };
    let offers = desk.offers();
    finish(&view.parsed, &lines, typed, offset, scope, offers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn use_completion_handles_multibyte_whitespace_boundary() {
        let text = "use\u{00A0}f";
        let offset = text.len();
        let mut store = Store::new(PathBuf::from("."), PathBuf::from("."));
        store.insert_open("test.arcl".to_owned(), text.to_owned());
        let Some(view) = View::new(&store, "test.arcl", &[], crate::view::Wide::Open) else {
            unreachable!("expected view");
        };
        let items = complete(&store, &view, &[], offset);
        for item in items {
            if let Some(lsp_types::CompletionTextEdit::Edit(edit)) = item.text_edit {
                assert_eq!(edit.range.start.character, 4, "{edit:?}");
            }
        }
    }
}
