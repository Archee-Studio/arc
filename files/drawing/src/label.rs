mod list;
mod seen;

use std::collections::BTreeMap;

use acadrust::{CadDocument, EntityType, Handle};
use arc_cad::P2;

use crate::ink::{factor, sketch};
use crate::ring::Area;
use crate::view;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Hold {
    Text(Handle),
    Field(Handle, usize),
    Cell(Handle, usize, usize),
    Callout(Handle),
}

impl Hold {
    #[must_use]
    pub const fn handle(self) -> Handle {
        match self {
            Self::Text(own) | Self::Field(own, _) | Self::Cell(own, ..) | Self::Callout(own) => own,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Wire {
    pub handle: Handle,
    pub within: Option<Handle>,
    pub spots: Vec<P2>,
    pub hook: bool,
}

#[derive(Clone, Debug)]
pub struct Balloon {
    pub number: usize,
    pub at: P2,
    pub half: f64,
    pub height: f64,
    pub round: bool,
    pub tips: Vec<P2>,
    pub hold: Hold,
    pub body: Vec<Handle>,
    pub wires: Vec<Wire>,
    pub owner: Handle,
}

impl Balloon {
    #[must_use]
    pub fn key(&self) -> Handle {
        self.body
            .first()
            .copied()
            .unwrap_or_else(|| self.hold.handle())
    }
}

#[derive(Clone, Debug)]
pub struct Line {
    pub number: usize,
    pub hold: Hold,
    pub at: P2,
    pub cells: Vec<(Hold, String, P2)>,
}

impl Line {
    #[must_use]
    pub fn name(&self) -> String {
        let letters = |text: &&str| text.chars().any(char::is_alphabetic);
        let cells = self.cells.iter().map(|cell| cell.1.as_str());
        cells.filter(letters).take(2).collect::<Vec<_>>().join(", ")
    }
}

#[derive(Debug)]
pub struct Labels {
    pub balloons: Vec<Balloon>,
    pub list: Vec<Line>,
    pub closed: usize,
}

#[must_use]
pub fn labels(doc: &CadDocument) -> Labels {
    let balloons = seen::balloons(doc);
    let list = list::list(doc, &balloons);
    let closed = doc.entities().filter(|own| shut(own)).count();
    Labels {
        balloons,
        list,
        closed,
    }
}

#[must_use]
pub fn balloons(doc: &CadDocument) -> Vec<Balloon> {
    seen::balloons(doc)
}

fn shut(entity: &EntityType) -> bool {
    let EntityType::Unknown(own) = entity else {
        return false;
    };
    let name = own.dxf_name.to_uppercase();
    name.starts_with("ACM")
        && ["BALLOON", "PARTREF", "PARTLIST"]
            .iter()
            .any(|own| name.contains(own))
}

pub type Frame = (P2, P2);

#[must_use]
pub fn areas(doc: &CadDocument) -> Vec<Frame> {
    let size = factor(doc);
    let drawing = sketch(doc);
    let mut found: Vec<Area> = view::views(&drawing)
        .into_iter()
        .map(|view| view.area)
        .collect();
    for own in &mut found {
        for mark in &drawing.marks {
            if mark.spots.iter().any(|spot| own.holds(*spot)) {
                let spots = mark.spots.iter().chain(&mark.line).copied();
                *own = Area::around(spots).map_or(*own, |more| own.joined(more));
            }
        }
    }
    let real = |p: P2| P2::new(p.x / size, p.y / size);
    found
        .into_iter()
        .map(|own| (real(own.low), real(own.high)))
        .collect()
}

#[must_use]
pub fn spaces(doc: &CadDocument) -> Vec<Handle> {
    let names = doc.block_records.iter().filter(|own| {
        let name = own.name.to_ascii_lowercase();
        name.starts_with("*model_space") || name.starts_with("*paper_space")
    });
    names.map(|own| own.handle).collect()
}

pub(crate) fn used(doc: &CadDocument) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for entity in doc.entities() {
        if let EntityType::Insert(own) = entity {
            *out.entry(own.block_name.to_ascii_lowercase()).or_default() += 1;
        }
    }
    out
}

pub(crate) fn counted(text: &str) -> Option<usize> {
    let text = text.trim();
    let text = text.strip_suffix('.').unwrap_or(text);
    let plain = !text.is_empty() && text.len() < 4 && text.chars().all(|c| c.is_ascii_digit());
    text.parse().ok().filter(|own| plain && *own > 0)
}
