use std::fmt;

use super::{Item, Label, Sheet};
use crate::BBox;

mod bound;
#[cfg(test)]
#[path = "dom/bound.test.rs"]
mod bound_tests;
mod detail;
mod diff;
mod overview;
mod page;
mod say;
mod shape;
mod table;
#[cfg(test)]
#[path = "dom.test.rs"]
mod tests;
mod touch;
mod views;

pub use bound::strays;
pub use diff::{Diff, diff};
use say::{list, put, quote};

const PAPER: &str = "paper";
const OVERVIEW_MOST: usize = 60;
const DETAIL_MOST: usize = 400;
const TEXT_MOST: usize = 120;
const POINTS_MOST: usize = 24;
const HANDLES_MOST: usize = 40;

#[derive(Clone, Copy, Debug, Default)]
pub struct Ask<'a> {
    pub region: Option<BBox>,
    pub layer: Option<&'a str>,
    pub part: Option<&'a str>,
    pub block: Option<&'a str>,
    pub handles: &'a [&'a str],
    pub most: Option<usize>,
}

impl Ask<'_> {
    #[must_use]
    pub const fn whole(&self) -> bool {
        self.region.is_none()
            && self.layer.is_none()
            && self.part.is_none()
            && self.block.is_none()
            && self.handles.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub text: String,
    pub opening: usize,
    pub listed: usize,
    pub shown: Vec<String>,
    pub counted: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DomError {
    Region,
    Layer(String),
    Part(String),
    Block(String),
    Handles(Vec<String>),
}

impl std::error::Error for DomError {}

struct Space<'a> {
    name: &'static str,
    items: &'a [Item],
}

impl fmt::Display for DomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Region => f.write_str("a region needs finite corners, the low one first"),
            Self::Layer(name) => write!(f, "the sheet has no layer {}", quote(name, TEXT_MOST)),
            Self::Part(name) => write!(
                f,
                "the sheet has no part or group {}: name a part, a group, or any handle in a group",
                quote(name, TEXT_MOST)
            ),
            Self::Block(name) => write!(f, "the sheet uses no block {}", quote(name, TEXT_MOST)),
            Self::Handles(names) => write!(
                f,
                "not on this sheet: {}",
                list(names.iter().map(String::as_str), HANDLES_MOST)
            ),
        }
    }
}

fn spaces(sheet: &Sheet) -> Vec<Space<'_>> {
    match &sheet.model {
        None => vec![Space {
            name: "",
            items: &sheet.items,
        }],
        Some(model) => vec![
            Space {
                name: "model",
                items: model,
            },
            Space {
                name: PAPER,
                items: &sheet.items,
            },
        ],
    }
}

fn layer<'a>(sheet: &'a Sheet, item: &Item) -> &'a str {
    usize::try_from(item.look.layer)
        .ok()
        .and_then(|index| sheet.layers.get(index))
        .map_or("", |own| own.name.as_str())
}

#[must_use]
pub fn written(text: &str, value: Option<f64>) -> String {
    say::plain(text, value)
}

#[must_use]
pub fn quoted(text: &str, most: usize) -> String {
    quote(text, most)
}

pub const ALL: &str = "all:";

#[must_use]
pub fn folded(handle: &str) -> Option<&str> {
    let start = handle.get(..ALL.len())?;
    start
        .eq_ignore_ascii_case(ALL)
        .then(|| handle.get(ALL.len()..))
        .flatten()
        .map(str::trim)
}

fn called(sheet: &Sheet, group: usize) -> String {
    let Some(Label { name, about }) = sheet.labels.get(group) else {
        return String::new();
    };
    let mut out = String::new();
    if !name.is_empty() {
        put(&mut out, format_args!(" {}", quote(name, TEXT_MOST)));
    }
    if !about.is_empty() && !repeats(name, about) {
        put(&mut out, format_args!(" about {}", quote(about, TEXT_MOST)));
    }
    out
}

fn repeats(name: &str, about: &str) -> bool {
    let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    let mut rest = name.chars();
    let same = about
        .chars()
        .all(|c| rest.next().is_some_and(|own| own == c || own == plain(c)));
    same && matches!(rest.next(), None | Some('_'))
}

pub fn snapshot(sheet: &Sheet, ask: &Ask<'_>) -> Result<Snapshot, DomError> {
    if ask.whole() {
        Ok(overview::overview(sheet, ask.most.unwrap_or(OVERVIEW_MOST)))
    } else {
        detail::detail(sheet, ask)
    }
}
