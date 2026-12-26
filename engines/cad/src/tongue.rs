use std::collections::BTreeMap;
use std::sync::LazyLock;

use arc_design::{Node, Value};

type Words = BTreeMap<String, &'static str>;

const FILES: [(&str, &str); 2] = [("en", ""), ("vi", include_str!("../data/language/vi.txt"))];
const WORD: usize = 3;
const FEW: usize = 8;

static READY: LazyLock<BTreeMap<&str, Words>> = LazyLock::new(|| {
    let read = |text: &'static str| {
        let pairs = text.lines().filter_map(|line| line.split_once(" = "));
        pairs.map(|(a, b)| (a.to_lowercase(), b)).collect()
    };
    FILES
        .into_iter()
        .map(|(name, text)| (name, read(text)))
        .collect()
});

#[derive(Clone, Copy, Debug)]
pub(crate) struct Tongue {
    name: &'static str,
    words: Option<&'static Words>,
}

fn spelled(text: &str) -> impl Iterator<Item = &str> {
    let words = text.split(|c: char| !c.is_alphabetic());
    words.filter(|word| {
        let small = word.chars().skip(1).all(char::is_lowercase);
        small && word.chars().count() >= WORD
    })
}

fn lower(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_lowercase);
    first.chain(letters).collect()
}

fn bare(text: &str) -> bool {
    spelled(text).next().is_none()
}

impl Tongue {
    pub(crate) fn of(root: &Node) -> Self {
        Self::read(root, &mut Vec::new())
    }

    pub(crate) fn read(root: &Node, wrong: &mut Vec<String>) -> Self {
        let given = crate::wrap::sheet_hint(root, "language");
        let asked = given.and_then(Value::text).map(str::to_lowercase);
        let short = asked.as_deref().and_then(|name| name.split('-').next());
        let found = FILES.iter().find(|(name, _)| Some(*name) == short);
        if given.is_some() && found.is_none() {
            let known = FILES.map(|(name, _)| format!("\"{name}\"")).join(", ");
            wrong.push(format!(
                "cad.language is one word for the whole sheet, one of {known}; \"en\" was used"
            ));
        }
        let name = found.map_or("en", |(name, _)| name);
        let words = READY.get(name).filter(|words| !words.is_empty());
        Self { name, words }
    }

    pub(crate) fn unit(word: &str) -> Option<&'static str> {
        let mut pairs = READY.values().flatten();
        let named = |key: &str| arc_syntax::unit(key).is_some();
        let found = pairs.find(|(key, own)| **own == word && named(key));
        found.map(|(key, _)| key.as_str())
    }

    pub(crate) fn word(self, name: &str) -> Option<&'static str> {
        self.words?.get(name).copied()
    }

    pub(crate) fn foreign(self) -> bool {
        self.words.is_some()
    }

    #[cfg(test)]
    pub(crate) const fn plain() -> Self {
        Self {
            name: "en",
            words: None,
        }
    }

    fn part(self, text: &str) -> Option<String> {
        let words = self.words?;
        let low = text.to_lowercase();
        if let Some(found) = words.get(&low) {
            return Some((*found).to_owned());
        }
        let ends = low.char_indices().filter(|(_, c)| *c == ' ');
        let ends: Vec<usize> = ends.map(|(at, _)| at).collect();
        ends.into_iter().rev().find_map(|at| {
            let found = words.get(low.get(..at)?)?;
            let rest = text.get(at..).filter(|rest| bare(rest))?;
            Some(format!("{found}{rest}"))
        })
    }

    pub(crate) fn say(self, text: &str) -> String {
        if let Some(found) = self.part(text) {
            return found;
        }
        let parts = text.split(", ").enumerate().map(|(index, part)| {
            let small = index > 0 && part.starts_with(char::is_lowercase);
            let known = || {
                let found = self.part(part)?;
                Some(if small { lower(&found) } else { found })
            };
            known().or_else(|| bare(part).then(|| part.to_owned()))
        });
        let parts: Option<Vec<String>> = parts.collect();
        parts.map_or_else(|| text.to_owned(), |parts| parts.join(", "))
    }

    fn turn(self, value: &mut Value) {
        match value {
            Value::List(items) => items.iter_mut().for_each(|item| self.turn(item)),
            Value::Record(fields) => {
                for (name, value) in fields {
                    match value {
                        Value::Text(text) if name == "text" => *text = self.say(text),
                        other => self.turn(other),
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn marks(self, node: &mut Node) {
        if self.words.is_none() {
            return;
        }
        let own = node.facts.iter_mut().filter(|fact| fact.name == "cad");
        for fact in own {
            if let Value::Record(fields) = &mut fact.value {
                let read = fields
                    .iter_mut()
                    .filter(|(name, _)| ["dims", "marks"].contains(&name.as_str()));
                read.for_each(|(_, value)| self.turn(value));
            }
        }
        node.nodes.iter_mut().for_each(|inner| self.marks(inner));
    }

    fn strange(self, text: &str) -> bool {
        let Some(words) = self.words.filter(|_| text.is_ascii()) else {
            return false;
        };
        let known = |word: &str| {
            let mut own = words.values().flat_map(|text| text.split(' '));
            own.any(|own| own.to_lowercase() == word.to_lowercase())
        };
        !spelled(text).all(known)
    }

    pub(crate) fn check(self, texts: impl Iterator<Item = String>) -> Option<String> {
        let mut found: Vec<String> = Vec::new();
        for text in texts.filter(|text| self.strange(text)) {
            let text = format!("`{text}`");
            if !found.contains(&text) {
                found.push(text);
            }
        }
        if found.is_empty() {
            return None;
        }
        let more = match found.len().saturating_sub(FEW) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        found.truncate(FEW);
        Some(format!(
            "cad.language is \"{}\", and these words on the sheet are not written in it, with its accents: {}{more}; write them in that language, a part by its `name`",
            self.name,
            found.join(", ")
        ))
    }
}

#[cfg(test)]
#[path = "tongue.test.rs"]
mod tests;
