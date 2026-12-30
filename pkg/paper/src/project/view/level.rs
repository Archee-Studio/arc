mod draw;
mod fill;
mod parse;
mod pool;
mod shelf;

use std::sync::OnceLock;

use arc_machine::Node;
use arc_kernel::solid::{Body, Box3, V3};

pub(crate) use crate::project::hatch::clear::Label;
pub(crate) use crate::ink::flat::{Box2, Ink, P2, Path2, Stroke};
pub(crate) use crate::ink::paper::{ARROW, Anchor, Item, Lead, Words, wide};
use crate::ink::paper::TEXT as STANDARD;
use crate::layout::marks::Frame;
use crate::project::view::lines::Center;

pub(crate) use crate::project::view::level::draw::draw_center;
pub(crate) use crate::project::view::level::fill::{FillJob, FillSet};

const TEXT: f64 = 0.8 * STANDARD;
const DESCENT: f64 = 0.44 * TEXT;
const GAP: f64 = 0.8;
const SLIDES: u32 = 40;
const RISES: u32 = 8;
const STEP: f64 = 3.0;
const OUT: f64 = 5.0;
const START: f64 = 2.0;
const TAIL: f64 = 1.0;
const LEADER_COST: f64 = 6000.0;
const AWAY_COST: f64 = 12.0;
const INSIDE_COST: f64 = 16.0;
const TIGHT: f64 = TEXT + DESCENT + GAP + 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MediumKind {
    Liquid,
    Oil,
    Water,
    Coolant,
    Fuel,
    Gas,
    Granular,
    Soil,
    Concrete,
    SolidFill,
}

impl MediumKind {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "liquid" => Some(Self::Liquid),
            "oil" => Some(Self::Oil),
            "water" => Some(Self::Water),
            "coolant" => Some(Self::Coolant),
            "fuel" => Some(Self::Fuel),
            "gas" => Some(Self::Gas),
            "granular" => Some(Self::Granular),
            "soil" => Some(Self::Soil),
            "concrete" => Some(Self::Concrete),
            "solid_fill" | "solid fill" => Some(Self::SolidFill),
            _ => None,
        }
    }

    pub(crate) const fn noun(self) -> &'static str {
        match self {
            Self::Liquid => "liquid",
            Self::Oil => "oil",
            Self::Water => "water",
            Self::Coolant => "coolant",
            Self::Fuel => "fuel",
            Self::Gas => "gas",
            Self::Granular => "granular",
            Self::Soil => "soil",
            Self::Concrete => "concrete",
            Self::SolidFill => "solid fill",
        }
    }

    pub(crate) const fn default_mode(self) -> DrawMode {
        match self {
            Self::Oil | Self::Water | Self::Coolant | Self::Fuel | Self::Liquid => DrawMode::Bath,
            Self::Gas | Self::Granular | Self::Soil | Self::Concrete | Self::SolidFill => {
                DrawMode::Fill
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DrawMode {
    Bath,
    Surface,
    Fill,
}

impl DrawMode {
    pub(crate) const fn ink(self) -> Ink {
        match self {
            Self::Bath => Ink::Hidden,
            Self::Surface | Self::Fill => Ink::Thin,
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "bath" => Some(Self::Bath),
            "surface" => Some(Self::Surface),
            "fill" => Some(Self::Fill),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Medium {
    pub(crate) owner: String,
    pub(crate) own: Option<Box3>,
    pub(crate) kind: MediumKind,
    pub(crate) mode: DrawMode,
    pub(crate) up: V3,
    pub(crate) high: f64,
    pub(crate) words: Vec<(f64, String)>,
    pub(crate) brief: bool,
    pub(crate) views: Option<Vec<String>>,
    room: OnceLock<pool::Room>,
}

pub(crate) fn read(root: &Node) -> Result<Vec<Medium>, String> {
    parse::read(root)
}

impl Medium {
    pub(crate) fn shows(&self, name: &str) -> bool {
        self.views
            .as_ref()
            .is_none_or(|views| views.iter().any(|view| view == name))
    }

    pub(crate) fn noun(&self) -> &'static str {
        self.kind.noun()
    }

    pub(crate) fn said(&self) -> Vec<(&str, f64)> {
        self.words
            .iter()
            .map(|(at, text)| (text.as_str(), *at))
            .collect()
    }

    fn room(&self, bodies: &[Body]) -> &pool::Room {
        self.room
            .get_or_init(|| pool::Room::find(bodies, self.own, self.up, self.high))
    }
}

struct Told<'a> {
    from: P2,
    to: P2,
    text: &'a str,
    open: [bool; 2],
    ink: Ink,
}

fn told<'a>(centers: &'a [Center], frame: &Frame) -> Vec<Told<'a>> {
    let mut out: Vec<Told<'_>> = centers
        .iter()
        .filter_map(|center| {
            let Center::Level {
                from,
                to,
                text,
                open,
                mode,
                ..
            } = center
            else {
                return None;
            };
            if text.is_empty() {
                return None;
            }
            let path = frame.path(&Path2::Line(*from, *to));
            Some(Told {
                from: path.at(0.0),
                to: path.at(1.0),
                text,
                open: *open,
                ink: mode.ink(),
            })
        })
        .collect();
    out.sort_by(|a, b| b.from.y.total_cmp(&a.from.y));
    out
}

fn words(at: P2, text: &str, anchor: Anchor) -> Item {
    Item::Words(Words {
        at,
        text: text.to_owned(),
        height: TEXT,
        turn: 0.0,
        anchor,
        ink: Ink::Text,
    })
}

fn rises(rows: &[Told<'_>]) -> Vec<f64> {
    let mut above: Option<f64> = None;
    let last = rows.len().saturating_sub(1);
    rows.iter()
        .enumerate()
        .map(|(at, row)| {
            let tight = above.is_some_and(|y: f64| y - row.from.y < TIGHT) || (at > 0 && at == last);
            above = Some(row.from.y);
            if tight {
                -(GAP + TEXT)
            } else {
                GAP + DESCENT
            }
        })
        .collect()
}

fn beside(rows: &[Told<'_>], right: bool, slide: f64) -> Vec<Item> {
    let way = if right { 1.0 } else { -1.0 };
    let tip = |row: &Told<'_>| if right { row.to } else { row.from };
    let edge = rows.iter().map(|row| way * tip(row).x).fold(f64::MIN, f64::max);
    let start = way * (edge + START + slide);
    let long = rows.iter().map(|row| wide(row.text, TEXT)).fold(0.0, f64::max);
    let left = if right { start } else { start - long };
    let mut out = Vec::new();
    for (row, rise) in rows.iter().zip(rises(rows)) {
        let tip = tip(row);
        out.push(Item::Stroke(Stroke {
            ink: row.ink,
            path: Path2::Line(tip, P2::new(way.mul_add(long + TAIL, start), tip.y)),
        }));
        out.push(words(P2::new(left, tip.y + rise), row.text, Anchor::Left));
    }
    out
}

fn within(rows: &[Told<'_>], at: f64) -> Option<Vec<Item>> {
    let low = rows.iter().map(|row| row.from.x).fold(f64::MIN, f64::max) + 1.0;
    let high = rows.iter().map(|row| row.to.x).fold(f64::MAX, f64::min) - 1.0;
    let long = rows.iter().map(|row| wide(row.text, TEXT)).fold(0.0, f64::max);
    let spare = high - low - long;
    (spare >= 0.0).then(|| {
        let x = spare.mul_add(at, low);
        let set = rows.iter().zip(rises(rows));
        set.map(|(row, rise)| words(P2::new(x, row.from.y + rise), row.text, Anchor::Left))
            .collect()
    })
}

fn led(rows: &[Told<'_>], right: bool, rise: f64, around: Box2) -> Vec<Item> {
    let mut floor = f64::MAX;
    let mut out = Vec::new();
    for row in rows {
        let (tip, x, way, anchor) = if right {
            (row.to, around.high.x + OUT, 1.0, Anchor::Left)
        } else {
            (row.from, around.low.x - OUT, -1.0, Anchor::Right)
        };
        let y = (tip.y + rise).min(floor - TIGHT);
        floor = y;
        let knee = P2::new(x, y);
        out.push(Item::Lead(Lead {
            points: vec![tip, knee, knee.shift(way * wide(row.text, TEXT), 0.0)],
            dot: true,
            arrow: ARROW,
        }));
        out.push(words(knee.shift(0.0, GAP + DESCENT), row.text, anchor));
    }
    out
}

pub(crate) fn label(centers: &[Center], frame: &Frame, around: Box2) -> Option<Label> {
    if let Some(own) = shelf::label(centers, frame) {
        return Some(own);
    }
    let rows = told(centers, frame);
    let first = rows.first()?;
    let mut choices = Vec::new();
    let inward = first.from.mix(first.to, 0.5).x < around.low.mix(around.high, 0.5).x;
    let sides = [inward, !inward];
    for right in sides {
        if !rows.iter().all(|row| row.open.get(usize::from(right)).copied().unwrap_or(false)) {
            continue;
        }
        let away = if right == inward { 0.0 } else { AWAY_COST };
        for slide in 0..=SLIDES {
            let slide = STEP / 2.0 * f64::from(slide);
            let items = beside(&rows, right, slide);
            let held = items.iter().all(|item| match item {
                Item::Stroke(Stroke { path, .. }) => {
                    let x = path.at(1.0).x;
                    x < around.high.x && x > around.low.x
                }
                _ => true,
            });
            if held {
                choices.push((away + slide / 5.0, items));
            }
        }
    }
    let shut = choices.is_empty();
    for step in 0..=SLIDES {
        let t = f64::from(step) / f64::from(SLIDES);
        if let Some(items) = within(&rows, t) {
            let far = if shut { 0.0 } else { INSIDE_COST };
            choices.push((far + (t - 0.5).abs(), items));
        }
    }
    for step in 0..=RISES {
        for rise in [STEP, -STEP].map(|by| by * f64::from(step)) {
            for right in sides {
                choices.push((LEADER_COST + rise.abs(), led(&rows, right, rise, around)));
            }
        }
    }
    Some(Label::new(choices))
}

pub(crate) fn once<'a>(views: impl Iterator<Item = &'a mut Vec<Center>>) {
    let mut views: Vec<&mut Vec<Center>> = views.collect();
    let long = |centers: &[Center]| {
        centers.iter().fold(0.0, |long: f64, center| match center {
            Center::Level { shelf: Some(_), .. } => f64::INFINITY,
            Center::Level { from, to, text, .. } if !text.is_empty() => long.max(from.to(*to)),
            _ => long,
        })
    };
    let best = views
        .iter()
        .enumerate()
        .max_by(|(a, x), (b, y)| long(x).total_cmp(&long(y)).then(b.cmp(a)))
        .map(|(at, _)| at);
    for (at, centers) in views.iter_mut().enumerate() {
        if Some(at) == best {
            continue;
        }
        for center in centers.iter_mut() {
            if let Center::Level { text, shelf, .. } = center {
                text.clear();
                *shelf = None;
            }
        }
    }
}
