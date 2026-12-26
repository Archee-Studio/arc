use std::collections::{BTreeMap, BTreeSet};

use arc_geom::sheet::{ALL, folded};
use arc_syntax::Lines as _;

use super::plain;

pub(super) const IT: &str = "it";
const FEWEST: usize = 4;
const LEFT_MOST: usize = 40;
const HALVED_MOST: usize = 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    sets: BTreeMap<String, Option<Vec<String>>>,
    called: Vec<Called>,
    notes: Vec<(Vec<String>, String)>,
    whats: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lies {
    Inside,
    Beside,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Called {
    pub(super) number: usize,
    pub(super) name: String,
    pub(super) at: [f64; 2],
    pub(super) lies: Lies,
    pub(super) handles: Vec<String>,
}

impl Called {
    fn answers(&self, asked: &str) -> bool {
        self.number.to_string() == asked || self.name.to_lowercase() == asked.to_lowercase()
    }

    fn said(&self, parts: &Parts) -> String {
        let [x, y] = self.at.map(plain);
        let what = match (self.handles.is_empty(), self.lies) {
            (true, _) => "no part with a name of its own was found there".to_owned(),
            (false, Lies::Inside) => parts.said(&self.handles),
            (false, Lies::Beside)
                if parts
                    .called
                    .iter()
                    .any(|own| own.lies == Lies::Inside && own.handles == self.handles) =>
            {
                "just outside a part another number points into; its own lines were not told apart"
                    .to_owned()
            }
            (false, Lies::Beside) => {
                format!("just outside {}", parts.said(&self.handles))
            }
        };
        format!("number {} {:?} at {x},{y}: {what}", self.number, self.name)
    }
}

impl Parts {
    pub(super) fn of<'a>(sets: impl Iterator<Item = &'a [String]>) -> Self {
        let mut out: BTreeMap<String, Option<Vec<String>>> = BTreeMap::new();
        for own in sets.filter(|own| own.len() >= FEWEST) {
            let Some(first) = own.first() else { continue };
            out.entry(first.to_uppercase())
                .and_modify(|held| {
                    if held.as_deref() != Some(own) {
                        *held = None;
                    }
                })
                .or_insert_with(|| Some(own.to_vec()));
        }
        Self {
            sets: out,
            called: Vec::new(),
            notes: Vec::new(),
            whats: BTreeMap::new(),
        }
    }

    pub(super) fn calling(self, called: Vec<Called>) -> Self {
        Self { called, ..self }
    }

    pub(super) fn noting(mut self, notes: impl Iterator<Item = (Vec<String>, String)>) -> Self {
        for (handles, said) in notes {
            let said = said.trim_start_matches([',', ';', ' ']).to_owned();
            if !said.is_empty() && !self.notes.iter().any(|own| own.0 == handles) {
                self.notes.push((handles, said));
            }
        }
        self
    }

    pub(super) fn being(mut self, whats: impl Iterator<Item = (String, String)>) -> Self {
        self.whats.extend(whats);
        self
    }

    #[must_use]
    pub fn halved(&self, given: &BTreeSet<String>, touched: &BTreeSet<String>) -> String {
        let mut out = String::new();
        let mut told: usize = 0;
        for (own, first) in given.iter().filter_map(|own| Some((self.held(own)?, own))) {
            let left: Vec<&str> = own
                .iter()
                .map(String::as_str)
                .filter(|one| !touched.contains(*one))
                .collect();
            if left.is_empty() {
                continue;
            }
            told = told.saturating_add(1);
            if told > HALVED_MOST {
                continue;
            }
            let more = match left.len().saturating_sub(LEFT_MOST) {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            let shown: Vec<&str> = left.iter().copied().take(LEFT_MOST).collect();
            out.line(format_args!(
                "! {first} is one item of the part {}, and {} of its items were not in this change: {}{more}; if the whole part was meant, give them the same change",
                self.said(own),
                left.len(),
                shown.join(" ")
            ));
        }
        if let Some(more) = told.checked_sub(HALVED_MOST).filter(|more| *more > 0) {
            out.line(format_args!(
                "! {more} more parts were changed in one item only"
            ));
        }
        out
    }

    #[must_use]
    pub fn within(&self, shown: &[String]) -> String {
        let shown: BTreeSet<&str> = shown.iter().map(String::as_str).collect();
        let mut out = String::new();
        for (first, own) in self
            .sets
            .iter()
            .filter_map(|(k, v)| Some((k, v.as_deref()?)))
        {
            let here = own
                .iter()
                .filter(|one| shown.contains(one.as_str()))
                .count();
            let Some(what) = self.whats.get(first).filter(|_| here > 0) else {
                continue;
            };
            let noted = self.notes.iter().find(|(set, _)| set == own);
            let noted = noted.map_or_else(String::new, |(_, said)| format!(", {said}"));
            out.line(format_args!(
                " {}, {here} listed here: {what}{noted}",
                self.said(own)
            ));
        }
        if out.is_empty() {
            return out;
        }
        format!(
            "parts with items in this list; to change a whole part put its {ALL} name in `handles` as it is, it holds every item of the part, listed here or not:\n{out}"
        )
    }

    #[must_use]
    pub fn noted(&self, handles: &[String]) -> String {
        let held: BTreeSet<&str> = handles.iter().map(String::as_str).collect();
        let own = self
            .notes
            .iter()
            .filter(|(set, _)| !set.is_empty())
            .filter(|(set, _)| set.iter().all(|one| held.contains(one.as_str())));
        own.map(|(set, said)| format!("note: {}: {said}\n", self.said(set)))
            .collect()
    }

    pub fn find(&self, asked: &str) -> Result<Option<Vec<String>>, String> {
        let asked = asked.trim();
        if folded(asked).is_some() {
            return self.unfold(&[asked.to_owned()]).map(Some);
        }
        let called: Vec<&Called> = self
            .called
            .iter()
            .filter(|own| own.answers(asked))
            .collect();
        let holds = |own: &&[String]| own.iter().any(|own| own.eq_ignore_ascii_case(asked));
        let held = self.sets.values().filter_map(Option::as_deref);
        let held: Vec<&[String]> = held.filter(holds).collect();
        let whole = called
            .iter()
            .all(|own| own.lies == Lies::Inside && !own.handles.is_empty());
        let mut sets: Vec<&[String]> = called.iter().map(|own| own.handles.as_slice()).collect();
        sets.extend(&held);
        sets.sort_unstable();
        sets.dedup();
        match sets.as_slice() {
            [] => Ok(None),
            [own] if whole => Ok(Some(own.to_vec())),
            _ => {
                let called = called.iter().map(|own| own.said(self));
                let held = held
                    .iter()
                    .map(|own| format!("{asked} is a line of {}", self.said(own)));
                let said: Vec<String> = called.chain(held).collect();
                let fix = if whole {
                    "give one of these all: names, or the handles or a region"
                } else {
                    "give the handles or a region; a part it lies beside is another part"
                };
                Err(format!(
                    "{asked:?} does not name one part:\n  {}\n    fix: {fix}\n",
                    said.join("\n  ")
                ))
            }
        }
    }

    fn held(&self, first: &str) -> Option<&[String]> {
        self.sets.get(&first.to_uppercase())?.as_deref()
    }

    pub(super) fn name(&self, handles: &[String]) -> String {
        match handles.first() {
            Some(first) if self.held(first) == Some(handles) => format!("{ALL}{first}"),
            _ => IT.to_owned(),
        }
    }

    pub(super) fn said(&self, handles: &[String]) -> String {
        match handles.first() {
            Some(first) if self.held(first) == Some(handles) => {
                format!("{ALL}{first}, {} items", handles.len())
            }
            None => "no line of its own is known".to_owned(),
            _ => handles.join(" "),
        }
    }

    pub fn unfold(&self, handles: &[String]) -> Result<Vec<String>, String> {
        let mut out: Vec<String> = Vec::new();
        for own in handles {
            let Some(first) = folded(own) else {
                out.push(own.clone());
                continue;
            };
            let held = self.held(first).ok_or_else(|| {
                format!(
                    "no part is called {own:?} in this drawing now\n    fix: read the drawing again and take the name from its list of parts, or give the handles\n"
                )
            })?;
            out.extend(held.iter().cloned());
        }
        let mut seen = BTreeSet::new();
        out.retain(|own| seen.insert(own.clone()));
        Ok(out)
    }
}

#[cfg(test)]
#[path = "called.test.rs"]
mod tests;
