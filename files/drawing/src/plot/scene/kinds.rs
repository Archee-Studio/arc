use std::collections::HashMap;
use std::sync::LazyLock;

use arc_geom::sheet::PartGroup;
use serde::Deserialize;
use unicode_normalization::UnicodeNormalization as _;

const MOST_OWN_GROUPS: usize = 12;
const OWN: &str = "own:";
const BY_NAME: [&str; 2] = ["item", "block"];
const ITEMS: usize = 5;

#[derive(Deserialize)]
struct Kind {
    key: &'static str,
    title: &'static str,
    machine: bool,
    tables: bool,
    heads: Vec<&'static str>,
    en: Vec<&'static str>,
    vi: Vec<&'static str>,
    ascii_vi: Vec<&'static str>,
}

static KINDS: LazyLock<Vec<Kind>> =
    LazyLock::new(|| serde_json::from_str(include_str!("kinds.json")).unwrap_or_default());

#[derive(Clone, Copy)]
enum Words {
    English,
    Vietnamese,
    Unaccented,
}

impl Kind {
    fn heads(&self, head: &str) -> bool {
        self.heads.contains(&head)
            || (self.tables
                && head
                    .strip_suffix("_table")
                    .is_some_and(|stem| !stem.is_empty() && stem.chars().all(worded)))
    }

    fn words(&self, which: Words) -> &[&'static str] {
        match which {
            Words::English => &self.en,
            Words::Vietnamese => &self.vi,
            Words::Unaccented => &self.ascii_vi,
        }
    }

    fn group(&self) -> PartGroup {
        PartGroup {
            key: self.key.to_owned(),
            name: self.title.to_owned(),
            annotates: !self.machine,
        }
    }
}

fn worded(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn spaced(text: &str) -> String {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn tokens(text: &str) -> String {
    spaced(&text.nfc().collect::<String>().to_lowercase())
}

fn accented(text: &str) -> bool {
    text.chars().any(|c| !c.is_ascii() && c.is_alphabetic())
}

fn word_at(text: &str, start: usize, names: &[&str], which: Words) -> Option<usize> {
    let rest = text.get(start..)?;
    let endings: &[&str] = match which {
        Words::English => &["s", "es", ""],
        Words::Vietnamese | Words::Unaccented => &[""],
    };
    names.iter().find_map(|name| {
        let after = rest.strip_prefix(name)?;
        endings.iter().find_map(|ending| {
            let tail = after.strip_prefix(ending)?;
            tail.chars()
                .next()
                .is_none_or(|c| !worded(c))
                .then(|| name.len().saturating_add(ending.len()))
        })
    })
}

fn found_words(text: &str, names: &[&str], which: Words) -> Vec<(usize, usize)> {
    let starts = std::iter::once(0).chain(
        text.char_indices()
            .filter(|(_, c)| *c == ' ')
            .map(|(at, _)| at.saturating_add(1)),
    );
    let mut out = Vec::new();
    let mut from = 0;
    for start in starts {
        if start < from || names.is_empty() {
            continue;
        }
        if let Some(len) = word_at(text, start, names, which) {
            out.push((start, len));
            from = start.saturating_add(len);
        }
    }
    out
}

fn found(text: &str, which: Words) -> Option<usize> {
    let last = matches!(which, Words::English);
    let mut best: Option<(i128, usize, usize)> = None;
    for (index, kind) in KINDS.iter().enumerate() {
        for (start, len) in found_words(text, kind.words(which), which) {
            let start = i128::try_from(start).unwrap_or(i128::MAX);
            let at = if last { start } else { -start };
            if best.is_none_or(|(was, long, _)| (at, len) > (was, long)) {
                best = Some((at, len, index));
            }
        }
    }
    best.map(|(_, _, index)| index)
}

fn named(text: &str) -> Option<usize> {
    let folded = tokens(text);
    if accented(&folded) {
        return found(&folded, Words::Vietnamese);
    }
    found(&folded, Words::English).or_else(|| found(&folded, Words::Unaccented))
}

fn head(xid: &str) -> String {
    xid.split('.')
        .next()
        .unwrap_or_default()
        .to_lowercase()
        .trim()
        .to_owned()
}

fn singular(head: &str) -> &str {
    if head.chars().count() > 3 && head.ends_with('s') && !head.ends_with("ss") {
        head.strip_suffix('s').unwrap_or(head)
    } else {
        head
    }
}

fn own(head: &str) -> Option<PartGroup> {
    let name = spaced(singular(head));
    if name.is_empty() || name.chars().all(char::is_numeric) {
        return None;
    }
    let mut letters = name.chars();
    let title: String = letters
        .next()
        .map(|first| {
            first
                .to_uppercase()
                .chain(letters.flat_map(char::to_lowercase))
                .collect()
        })
        .unwrap_or_default();
    Some(PartGroup {
        key: format!("{OWN}{}", name.replace(' ', "-")),
        name: title,
        annotates: false,
    })
}

fn kind_of(xid: &str, label: Option<&str>) -> Option<usize> {
    let head = head(xid);
    let by_head = [head.as_str(), singular(&head)]
        .into_iter()
        .find_map(|one| KINDS.iter().position(|kind| kind.heads(one)));
    if by_head.is_some() && !BY_NAME.contains(&head.as_str()) {
        return by_head;
    }
    label
        .filter(|label| !label.is_empty())
        .and_then(named)
        .or(by_head)
        .or_else(|| named(&head))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Slot {
    Kind(usize),
    Own(usize),
    Other,
}

impl Slot {
    fn rank(self) -> usize {
        match self {
            Self::Kind(index) => index.saturating_mul(10),
            Self::Own(_) => ITEMS.saturating_mul(10).saturating_add(5),
            Self::Other => ITEMS.saturating_mul(10).saturating_add(9),
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Grouping {
    of: HashMap<String, Slot>,
    seen: Vec<Slot>,
    own: Vec<PartGroup>,
}

impl Grouping {
    pub(super) fn add(&mut self, xid: &str, label: Option<&str>) {
        if self.of.contains_key(xid) {
            return;
        }
        let slot = match kind_of(xid, label) {
            Some(index) => Slot::Kind(index),
            None => self.own_slot(xid),
        };
        if !self.seen.contains(&slot) {
            self.seen.push(slot);
        }
        self.of.insert(xid.to_owned(), slot);
    }

    fn own_slot(&mut self, xid: &str) -> Slot {
        let Some(group) = own(&head(xid)) else {
            return Slot::Other;
        };
        if let Some(index) = self.own.iter().position(|one| one.key == group.key) {
            return Slot::Own(index);
        }
        if self.own.len() < MOST_OWN_GROUPS {
            self.own.push(group);
            return Slot::Own(self.own.len().saturating_sub(1));
        }
        Slot::Other
    }

    fn group(&self, slot: Slot) -> PartGroup {
        match slot {
            Slot::Kind(index) => KINDS.get(index).map(Kind::group),
            Slot::Own(index) => self.own.get(index).cloned(),
            Slot::Other => None,
        }
        .unwrap_or_else(|| PartGroup {
            key: "other".to_owned(),
            name: "Other parts".to_owned(),
            annotates: false,
        })
    }

    fn ordered(&self) -> Vec<Slot> {
        let mut slots = self.seen.clone();
        slots.sort_by_key(|slot| slot.rank());
        slots
    }

    pub(super) fn groups_of<'x>(
        &self,
        xids: impl IntoIterator<Item = &'x str>,
    ) -> (Vec<PartGroup>, Vec<u32>) {
        let asked: Vec<Slot> = xids
            .into_iter()
            .map(|xid| self.of.get(xid).copied().unwrap_or(Slot::Other))
            .collect();
        let used: Vec<Slot> = self
            .ordered()
            .into_iter()
            .filter(|slot| asked.contains(slot))
            .collect();
        let index: HashMap<Slot, u32> = used
            .iter()
            .enumerate()
            .map(|(at, slot)| (*slot, u32::try_from(at).unwrap_or(u32::MAX)))
            .collect();
        let of = asked
            .iter()
            .map(|slot| index.get(slot).copied().unwrap_or(0))
            .collect();
        (used.into_iter().map(|slot| self.group(slot)).collect(), of)
    }
}

#[cfg(test)]
#[path = "kinds.test.rs"]
mod tests;
