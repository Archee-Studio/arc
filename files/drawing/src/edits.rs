use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use arc_cad::{Kind, Said};
use serde::Serialize;

use crate::Broken;
use crate::ink::{open, plain};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Change {
    pub what: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub now: Option<String>,
    pub fix: String,
}

impl Change {
    #[must_use]
    pub fn say(&self) -> String {
        match (&self.was, &self.now) {
            (Some(was), Some(now)) => format!("{}: \"{was}\" is now \"{now}\"", self.what),
            (Some(was), None) => format!("{}: \"{was}\" was removed", self.what),
            (None, Some(now)) => format!("{}: \"{now}\" was added", self.what),
            (None, None) => self.what.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Changes {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub checked: usize,
    pub changes: Vec<Change>,
}

type Rows = Vec<Vec<String>>;

fn file(mark: &str) -> Option<String> {
    let name = mark.split(':').nth(2)?;
    let mut out = Vec::new();
    let mut bytes = name.bytes();
    while let Some(byte) = bytes.next() {
        if byte != b'%' {
            out.push(byte);
            continue;
        }
        let pair = [bytes.next()?, bytes.next()?];
        let pair = std::str::from_utf8(&pair).ok()?;
        out.push(u8::from_str_radix(pair, 16).ok()?);
    }
    String::from_utf8(out).ok()
}

fn rows(said: &[&Said]) -> Rows {
    let mut out = Rows::new();
    for one in said {
        let Kind::Cell { row, column } = one.kind else {
            continue;
        };
        if out.len() <= row {
            out.resize(row + 1, Vec::new());
        }
        if let Some(line) = out.get_mut(row) {
            if line.len() <= column {
                line.resize(column + 1, String::new());
            }
            if let Some(cell) = line.get_mut(column) {
                *cell = plain(&one.text);
            }
        }
    }
    out
}

fn alike(a: &[String], b: &[String]) -> usize {
    let same = |pair: &(&String, &String)| pair.0 == pair.1 && !pair.0.is_empty();
    a.iter().zip(b).filter(same).count()
}

fn headed(row: &[String]) -> String {
    let words = row
        .iter()
        .map(String::as_str)
        .filter(|text| !text.is_empty());
    words.take(3).collect::<Vec<_>>().join(" ")
}

fn paired(was: &Rows, now: &Rows, out: &mut Vec<Change>) {
    let mut free: BTreeSet<usize> = (0..now.len()).collect();
    let mut pairs: BTreeMap<usize, usize> = BTreeMap::new();
    for (at, row) in was.iter().enumerate() {
        let same = |index: &usize| now.get(*index) == Some(row);
        let near = free.iter().copied().filter(same);
        if let Some(found) = near.min_by_key(|index| index.abs_diff(at)) {
            free.remove(&found);
            pairs.insert(at, found);
        }
    }
    for (at, row) in was.iter().enumerate() {
        if pairs.contains_key(&at) {
            continue;
        }
        let score = |index: &usize| now.get(*index).map_or(0, |own| alike(own, row));
        let held = |index: &usize| score(index) > 0 || (was.len() == now.len() && *index == at);
        let best = free.iter().copied().filter(held);
        let best = best.max_by_key(|index| (score(index), usize::MAX - index.abs_diff(at)));
        if let Some(found) = best {
            free.remove(&found);
            pairs.insert(at, found);
        }
    }
    let fix = "give the part this value in the source; the table is written from the parts";
    let mut tell = |what: String, was: Option<String>, now: Option<String>| {
        out.push(Change {
            what,
            was,
            now,
            fix: fix.to_owned(),
        });
    };
    for (at, row) in was.iter().enumerate() {
        let Some(own) = pairs.get(&at).and_then(|found| now.get(*found)) else {
            tell("table row".to_owned(), Some(headed(row)), None);
            continue;
        };
        for column in 0..row.len().max(own.len()) {
            let pick = |cells: &[String]| cells.get(column).cloned().unwrap_or_default();
            let (old, new) = (pick(row), pick(own));
            if old != new {
                tell(
                    format!("table row \"{}\"", headed(row)),
                    Some(old),
                    Some(new),
                );
            }
        }
    }
    for row in free.iter().filter_map(|index| now.get(*index)) {
        tell("table row".to_owned(), None, Some(headed(row)));
    }
}

fn field(tag: &str) -> String {
    let low = tag.to_lowercase();
    let low = low.trim_end_matches(|c: char| c.is_ascii_digit());
    match low.trim_end_matches('_') {
        "name" => "write it as the `name` of the part in the source".to_owned(),
        "material" => "write it as the `material` of the part in the source".to_owned(),
        "scale" => {
            "the views set the scale: write cad.scale in the source, not the text".to_owned()
        }
        "format" | "units" | "sheet" | "page" | "pages" => {
            "the sheet writes this itself; draw it again from the source".to_owned()
        }
        own => {
            let (name, late) = own
                .strip_suffix("_date")
                .map_or((own, false), |name| (name, true));
            let place = if late {
                ", the second text of the pair"
            } else {
                ""
            };
            format!("write it as cad.title.{name}{place} in the source")
        }
    }
}

fn told(kind: Kind, tag: &str) -> (String, String) {
    match kind {
        Kind::Field => (format!("title block {tag}"), field(tag)),
        Kind::Mark => (
            format!("{} in a sign", tag.to_lowercase()),
            "change the mark or the part number in the source".to_owned(),
        ),
        Kind::Size => (
            "size".to_owned(),
            "change the input that gives this size in the source".to_owned(),
        ),
        Kind::Note | Kind::Cell { .. } => (
            "text".to_owned(),
            "change the note in the source".to_owned(),
        ),
    }
}

fn compared(was: &[Said], now: &[Said]) -> Vec<Change> {
    let cell = |one: &&Said| matches!(one.kind, Kind::Cell { .. });
    let mut out = Vec::new();
    let mut tables: BTreeMap<u64, [Vec<&Said>; 2]> = BTreeMap::new();
    for (side, said) in [was, now].into_iter().enumerate() {
        for one in said.iter().filter(cell) {
            if let Some(own) = tables.entry(one.handle).or_default().get_mut(side) {
                own.push(one);
            }
        }
    }
    let key = |one: &Said| (one.handle, one.tag.clone());
    let plains = |said: &[Said]| {
        let own = said.iter().filter(|one| !cell(one));
        own.map(|one| (key(one), (one.kind, plain(&one.text))))
            .collect::<BTreeMap<_, _>>()
    };
    let (old, new) = (plains(was), plains(now));
    for ((handle, tag), (kind, text)) in &old {
        let found = new.get(&(*handle, tag.clone())).map(|own| own.1.clone());
        if found.as_ref() != Some(text) {
            let (what, fix) = told(*kind, tag);
            out.push(Change {
                what,
                was: Some(text.clone()),
                now: found,
                fix,
            });
        }
    }
    for ((_, tag), (kind, text)) in new.iter().filter(|(own, _)| !old.contains_key(*own)) {
        let (what, fix) = told(*kind, tag);
        out.push(Change {
            what,
            was: None,
            now: Some(text.clone()),
            fix,
        });
    }
    for [was, now] in tables.values() {
        paired(&rows(was), &rows(now), &mut out);
    }
    out
}

pub(crate) fn changes_of(doc: &acadrust::CadDocument) -> Option<Changes> {
    let origin = arc_cad::origin(doc)?;
    Some(Changes {
        source: origin.source.as_deref().and_then(file),
        checked: origin.said.len(),
        changes: compared(&origin.said, &arc_cad::said(doc)),
    })
}

pub fn changes(path: &Path) -> Result<Option<Changes>, Broken> {
    let doc = open(path)?;
    Ok(changes_of(&doc))
}
