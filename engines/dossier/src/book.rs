use std::collections::BTreeMap;

use super::drawing::Drawing;
use super::page::Page;
use super::piece::{Cell, Piece, Role, Run, Table};
use super::speech::capital;

pub(super) struct Book<'p, 'd> {
    pub(super) page: &'p Page<'p, 'd>,
    pub(super) pieces: Vec<Piece>,
    pub(super) docs: Vec<String>,
    chapter: usize,
    pub(super) folded: bool,
    pub(super) flat: bool,
    section: usize,
    tables: usize,
    figures: usize,
    pub(super) signs: BTreeMap<String, String>,
}

const CUTS: [&str; 12] = [
    "vol.",
    "table",
    "tables",
    "equation",
    "equations",
    "eq",
    "page",
    "pages",
    "sec",
    "section",
    "ch",
    "fig",
];

const STANDARDS: [&str; 13] = [
    "ISO", "EN", "DIN", "GOST", "VDI", "TCVN", "ASTM", "ASME", "JIS", "BS", "AGMA", "IEC", "IS",
];

const STOPS: [&str; 9] = ["of", "and", "for", "in", "on", "to", "the", "a", "an"];

const TAIL_WORDS: [&str; 6] = [" for ", " with ", " of ", " from ", " as ", " where "];

fn trim_locator(part: &str) -> &str {
    let cuts = TAIL_WORDS.iter().filter_map(|word| part.find(word));
    let at = cuts.min().unwrap_or(part.len());
    part.get(..at).unwrap_or(part).trim()
}

fn is_locator(segment: &str) -> bool {
    let head = segment.split_whitespace().next().unwrap_or_default();
    let head = head.trim_end_matches([',', ';', ':']);
    let head_lower = head.to_lowercase();
    CUTS.iter().any(|cut| head_lower == *cut)
        || head_lower == "part"
        || head_lower == "chapter"
        || head_lower == "figure"
        || head.starts_with(|c: char| c.is_ascii_digit())
}

fn is_title_segment(segment: &str) -> bool {
    let trimmed = segment.trim();
    if trimmed.is_empty() || is_locator(trimmed) || trimmed.contains('(') || trimmed.contains(':') {
        return false;
    }
    trimmed.split_whitespace().enumerate().all(|(idx, word)| {
        let lower = word.to_lowercase();
        if idx > 0 && STOPS.contains(&lower.as_str()) {
            return true;
        }
        if let Some((prefix, _)) = word.split_once('-')
            && prefix.len() >= 2
            && prefix.chars().all(|c| c.is_ascii_uppercase())
        {
            return false;
        }
        word.starts_with(|c: char| c.is_uppercase())
    })
}

fn standard_doc(text: &str) -> Option<&str> {
    let (prefix, rest) = text.split_once(' ')?;
    if !STANDARDS.contains(&prefix) {
        return None;
    }
    let rest = rest.trim_start();
    if !rest.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let len = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '/' | '-')))
        .unwrap_or(rest.len());
    let end = (text.len() - rest.len()) + len;
    let doc = text.get(..end)?.trim_end_matches([',', ';', ':', '.']);
    (!doc.is_empty()).then_some(doc)
}

fn document(text: &str) -> &str {
    let text = text.trim();
    if let Some(code) = standard_doc(text) {
        return code;
    }
    let mut end = text.len();
    let mut first = true;
    let mut offset = 0;
    for part in text.split(", ") {
        if first {
            first = false;
            offset += part.len() + 2;
            continue;
        }
        if !is_title_segment(part) {
            end = offset.saturating_sub(2);
            break;
        }
        offset += part.len() + 2;
    }
    text.get(..end).unwrap_or(text).trim_end_matches([',', ' '])
}

fn locator(place: &str) -> String {
    let stripped = place.split(':').next().unwrap_or(place);
    let stripped = stripped.split(" (").next().unwrap_or(stripped);
    let mut kept: Vec<&str> = Vec::new();
    let mut saw_locator = false;
    for part in stripped.split(", ").map(str::trim) {
        if part.is_empty() {
            continue;
        }
        let body = part.strip_prefix("and ").unwrap_or(part);
        let head = body.split_whitespace().next().unwrap_or_default();
        let digit = head.starts_with(|c: char| c.is_ascii_digit());
        let loc = is_locator(body) && (!digit || saw_locator);
        if loc {
            saw_locator = true;
            kept.push(trim_locator(part));
        } else {
            saw_locator = false;
        }
    }
    kept.join(", ")
}

impl<'p, 'd> Book<'p, 'd> {
    pub(super) const fn new(page: &'p Page<'p, 'd>) -> Self {
        Self {
            page,
            pieces: Vec::new(),
            signs: BTreeMap::new(),
            docs: Vec::new(),
            chapter: 0,
            folded: false,
            flat: false,
            section: 0,
            tables: 0,
            figures: 0,
        }
    }

    pub(super) fn say(&self, text: &str) -> String {
        self.page.speech.say(text)
    }

    pub(super) fn add(&mut self, piece: Piece) {
        self.pieces.push(piece);
    }

    pub(super) fn text(&mut self, text: &str) {
        if !text.is_empty() {
            self.add(Piece::Text(Run::text(text)));
        }
    }

    pub(super) fn part(&mut self, title: &str) {
        let title = self.say(title);
        self.add(Piece::Part(title));
    }

    pub(super) fn open(&mut self, title: &str) {
        if self.folded {
            self.section(title);
            return;
        }
        if self.flat {
            self.add(Piece::Part(title.to_owned()));
            return;
        }
        self.chapter += 1;
        (self.section, self.tables, self.figures) = (0, 0, 0);
        self.add(Piece::Chapter(self.chapter.to_string(), title.to_owned()));
    }

    pub(super) fn gather(&mut self, title: &str) {
        self.folded = false;
        self.open(title);
        self.folded = true;
    }

    pub(super) fn section(&mut self, title: &str) {
        self.section += 1;
        let number = format!("{}.{}", self.chapter, self.section);
        self.add(Piece::Section(number, title.to_owned()));
    }

    fn number(&self, at: usize) -> String {
        match self.chapter {
            0 => at.to_string(),
            chapter => format!("{chapter}.{at}"),
        }
    }

    pub(super) fn table(
        &mut self,
        (role, title): (Role, String),
        (wide, heads): (&[u8], Vec<Cell>),
        rows: Vec<Vec<Cell>>,
    ) {
        if rows.is_empty() {
            return;
        }
        self.tables += 1;
        self.add(Piece::Table(Table {
            role,
            number: self.number(self.tables),
            title,
            wide: wide.to_vec(),
            heads,
            rows,
        }));
    }

    pub(super) fn heads(&self, names: &[&str]) -> Vec<Cell> {
        let names = names.iter();
        names
            .map(|name| Run::text(capital(&self.say(name))))
            .collect()
    }

    pub(super) fn figure(&mut self, title: String, drawing: Drawing) {
        self.figures += 1;
        let number = self.number(self.figures);
        self.add(Piece::Figure {
            number,
            title,
            drawing,
        });
    }

    pub(super) fn source(&mut self, text: &str) -> String {
        let mut told = Vec::new();
        for piece in text.split(';').map(str::trim).filter(|one| !one.is_empty()) {
            let piece = piece.trim_end_matches('.');
            if !piece.starts_with(char::is_uppercase) {
                told.push(self.say(piece));
                continue;
            }
            let raw = document(piece);
            let name = self.say(raw);
            let known = self.docs.iter().position(|one| one == &name);
            let at = known.unwrap_or_else(|| {
                self.docs.push(name);
                self.docs.len() - 1
            });
            let place = piece.get(raw.len()..).unwrap_or_default();
            let place = place.trim_start_matches([',', ' ']);
            let place = locator(place);
            let place = self.page.speech.cite(&place);
            told.push(format!("[{}] {place}", at + 1).trim_end().to_owned());
        }
        told.join("; ")
    }
}

#[cfg(test)]
#[path = "book.test.rs"]
mod tests;
