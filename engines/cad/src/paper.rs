use serde::{Deserialize, Serialize};

use crate::angle::Angle;
use crate::check::Told;
use crate::flat::{Ink, P2, Path2, Stroke};
use crate::grid::Grid;
pub use crate::norm::TEXT;
pub(crate) use crate::norm::{ARROW, ROW, ROWS};
use crate::radius::{Radius, middle};
use crate::section::Loop;
use crate::sheet::Gap;
use crate::standard::Look;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Anchor {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Words {
    pub at: P2,
    pub text: String,
    pub height: f64,
    pub turn: f64,
    pub anchor: Anchor,
    pub ink: Ink,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dim {
    pub a: P2,
    pub b: P2,
    pub line: P2,
    pub turn: f64,
    pub label: String,
    pub value: f64,
    pub bare: bool,
    pub slide: f64,
    pub spot: Option<Box<Spot>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    pub starts: (P2, P2),
    pub ends: Option<(P2, P2)>,
    pub text: Option<P2>,
    pub turn: Option<f64>,
    pub out: Option<bool>,
    pub past: f64,
    pub height: f64,
    pub arrow: f64,
}

impl Spot {
    fn turned(&self, turn: f64, go: &dyn Fn(P2) -> P2) -> Box<Self> {
        Box::new(Self {
            starts: (go(self.starts.0), go(self.starts.1)),
            ends: self.ends.map(|(a, b)| (go(a), go(b))),
            text: self.text.map(go),
            turn: self.turn.map(|known| known + turn),
            ..self.clone()
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hatch {
    pub loops: Vec<Loop>,
    pub turn: f64,
    pub gap: f64,
    #[serde(default)]
    pub cross: bool,
    #[serde(default)]
    pub phase: f64,
    #[serde(default)]
    pub origin: P2,
}

impl Hatch {
    pub(crate) fn shift(&self, gap: f64) -> f64 {
        if self.phase.is_finite() {
            self.phase.rem_euclid(1.0) * gap
        } else {
            0.0
        }
    }

    #[must_use]
    pub fn shift_along(&self, turn: f64, gap: f64) -> f64 {
        self.origin.dot(P2::new(-turn.sin(), turn.cos())) + self.shift(gap)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lead {
    pub points: Vec<P2>,
    pub dot: bool,
    pub arrow: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tag {
    pub name: &'static str,
    pub words: Words,
}

impl Tag {
    #[must_use]
    pub fn start(&self) -> P2 {
        let words = &self.words;
        let width = wide(&words.text, words.height);
        let way = P2::new(words.turn.cos(), words.turn.sin());
        match words.anchor {
            Anchor::Left => words.at,
            Anchor::Middle => words.at.along(way, -width / 2.0),
            Anchor::Right => words.at.along(way, -width),
        }
    }
}

pub(crate) const TITLE: &str = "ARC_TITLE";
pub(crate) const TABLE: &str = "ARC_TABLE";

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Sign {
    pub name: &'static str,
    pub at: P2,
    pub turn: f64,
    pub parts: Vec<Item>,
    pub tags: Vec<Tag>,
    pub leads: Vec<Lead>,
    pub code: Option<String>,
    pub grid: Option<Grid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
}

fn elbow(sign: &Sign) -> Option<P2> {
    let points = &sign.leads.first()?.points;
    match points.as_slice() {
        [.., bend, _] if points.len() >= 3 => Some(*bend),
        [_, end] => Some(*end),
        _ => None,
    }
}

fn is_around(item: &Item) -> bool {
    matches!(
        item,
        Item::Stroke(Stroke {
            path: Path2::Arc {
                center,
                radius,
                sweep,
                ..
            },
            ..
        }) if center.x < 0.0
            && (*radius - 1.0).abs() < 1e-6
            && (*sweep - std::f64::consts::TAU).abs() < 1e-6
    )
}

impl Sign {
    #[must_use]
    pub fn placed(&self) -> Vec<Item> {
        let bend = if self.name == "ARC_FRAME" {
            elbow(self)
        } else {
            None
        };
        let mut out: Vec<Item> = self
            .parts
            .iter()
            .map(|part| match bend {
                Some(at) if is_around(part) => Item::Stroke(Stroke {
                    ink: Ink::Dim,
                    path: Path2::Arc {
                        center: at,
                        radius: 1.0,
                        from: 0.0,
                        sweep: std::f64::consts::TAU,
                    },
                }),
                _ => turned(part, self.turn, self.at),
            })
            .collect();
        for tag in self.tags.iter().filter(|tag| !tag.words.text.is_empty()) {
            let mut words = tag.words.clone();
            words.at = words.at.shift(self.at.x, self.at.y);
            out.push(Item::Words(words));
        }
        out.extend(self.leads.iter().cloned().map(Item::Lead));
        out
    }
}

#[must_use]
pub fn turned(item: &Item, turn: f64, by: P2) -> Item {
    let (sin, cos) = turn.sin_cos();
    let go = |p: P2| {
        P2::new(
            p.x.mul_add(cos, -(p.y * sin)) + by.x,
            p.x.mul_add(sin, p.y * cos) + by.y,
        )
    };
    match item {
        Item::Stroke(stroke) => Item::Stroke(Stroke {
            ink: stroke.ink,
            path: stroke.path.moved(1.0, turn, by),
        }),
        Item::Words(words) => Item::Words(Words {
            at: go(words.at),
            turn: words.turn + turn,
            ..words.clone()
        }),
        Item::Fill(points) => Item::Fill(points.iter().map(|p| go(*p)).collect()),
        Item::Shade { points, gray } => Item::Shade {
            points: points.iter().map(|p| go(*p)).collect(),
            gray: *gray,
        },
        Item::Dim(dim) => Item::Dim(Dim {
            a: go(dim.a),
            b: go(dim.b),
            line: go(dim.line),
            turn: dim.turn + turn,
            spot: dim.spot.as_ref().map(|spot| spot.turned(turn, &go)),
            ..dim.clone()
        }),
        Item::Hatch(hatch) => Item::Hatch(Hatch {
            loops: hatch
                .loops
                .iter()
                .map(|points| points.iter().map(|(p, bulge)| (go(*p), *bulge)).collect())
                .collect(),
            turn: hatch.turn + turn,
            gap: hatch.gap,
            cross: hatch.cross,
            phase: hatch.phase,
            origin: go(hatch.origin),
        }),
        Item::Angle(angle) => Item::Angle(Angle {
            center: go(angle.center),
            from: angle.from + turn,
            spot: angle.spot.as_ref().map(|spot| spot.turned(turn, &go)),
            ..angle.clone()
        }),
        Item::Radius(radius) => Item::Radius(Box::new(radius.turned(turn, &go))),
        Item::Arrow { tip, from } => Item::Arrow {
            tip: go(*tip),
            from: go(*from),
        },
        Item::Lead(lead) => Item::Lead(Lead {
            points: lead.points.iter().map(|p| go(*p)).collect(),
            ..lead.clone()
        }),
        Item::Sign(sign) => {
            let mut sign = sign.clone();
            sign.at = go(sign.at);
            sign.turn += turn;
            for point in sign.leads.iter_mut().flat_map(|lead| &mut lead.points) {
                *point = go(*point);
            }
            Item::Sign(sign)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Item {
    Fill(Vec<P2>),
    Shade { points: Vec<P2>, gray: f64 },
    Sign(Box<Sign>),
    Stroke(Stroke),
    Words(Words),
    Dim(Dim),
    Hatch(Hatch),
    Angle(Angle),
    Radius(Box<Radius>),
    Arrow { tip: P2, from: P2 },
    Lead(Lead),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    pub part: String,
    pub paths: Vec<Path2>,
    #[serde(default)]
    pub axes: Vec<Path2>,
    #[serde(default)]
    pub faces: Vec<P2>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub name: String,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
    pub text: f64,
    pub arrow: f64,
    pub items: Vec<Item>,
    pub frame: Vec<Item>,
    pub told: Vec<Told>,
    pub owed: Vec<Gap>,
    pub title: Option<String>,
    pub source: Option<String>,
    pub look: Look,
    pub parts: Vec<Drawing>,
}

impl Sheet {
    #[must_use]
    pub fn blank(scale: f64) -> Self {
        Self {
            name: String::new(),
            width: 420.0,
            height: 297.0,
            scale,
            text: TEXT,
            arrow: ARROW,
            items: Vec::new(),
            frame: Vec::new(),
            told: Vec::new(),
            owed: Vec::new(),
            title: None,
            source: None,
            look: Look::usual(),
            parts: Vec::new(),
        }
    }
}

pub(crate) const STACK: char = '\u{1f}';
const MARK: f64 = 4.5;
const SMALL: f64 = 0.6;
const RISE: f64 = 1.35;
const LOW: f64 = 0.0;
const HIGH: f64 = LOW + RISE;

pub(crate) fn halo_width(height: f64) -> f64 {
    (0.25 * height).clamp(0.4, 0.9)
}

pub(crate) fn short_mark(length: f64, dash: &[f64]) -> Option<f64> {
    let period: f64 = dash.iter().sum();
    let chain = dash.len() == 4 && dash.iter().all(|part| part.is_finite() && *part > 0.0);
    (chain && (MARK..period).contains(&length)).then_some(length / period)
}

pub(crate) fn fit_dash(length: f64, dash: &[f64]) -> (Vec<f64>, f64) {
    if dash.is_empty() || !length.is_finite() || length <= 0.0 {
        return (Vec::new(), 0.0);
    }
    let full: Vec<f64> = if dash.len().is_multiple_of(2) {
        dash.to_vec()
    } else {
        dash.iter().chain(dash).copied().collect()
    };
    if !full.iter().all(|part| part.is_finite() && *part > 0.0) {
        return (Vec::new(), 0.0);
    }
    let Some(&first) = full.first() else {
        return (Vec::new(), 0.0);
    };
    let period: f64 = full.iter().sum();
    if let (Some(scale), &[long, gap, dot, last]) = (short_mark(length, dash), full.as_slice()) {
        let arm = long / 2.0;
        let mark = [arm, gap, dot, last, arm, gap];
        return (mark.map(|part| part * scale).to_vec(), 0.0);
    }
    let least = if full.len() == 4 { period } else { 1.5 * first };
    if length < least {
        return (Vec::new(), 0.0);
    }
    let count = ((length - first) / period).round().max(1.0);
    let scale = length / count.mul_add(period, first);
    (full.into_iter().map(|part| part * scale).collect(), 0.0)
}

fn plain(text: &str, height: f64) -> f64 {
    text.chars().fold(0.0, |sum, c| {
        sum + height
            * match c {
                'i' | 'l' | 'j' | '.' | ',' | ' ' | '\'' | ':' | '|' | '/' => 0.42,
                'M' | 'W' | 'm' | 'w' | '\u{2300}' | '\u{00d8}' => 1.2,
                'A'..='Z' => 0.95,
                c if c.is_uppercase() => 0.95,
                _ => 0.78,
            }
    })
}

enum Run<'t> {
    Flat(&'t str),
    Stack(&'t str, &'t str),
}

fn place_clamp(at: P2, p: P2, way: P2, reach: (f64, f64)) -> f64 {
    P2::new(at.x - p.x, at.y - p.y)
        .dot(way)
        .clamp(reach.0, reach.1)
}

fn runs(text: &str) -> Vec<Run<'_>> {
    let mut out = Vec::new();
    let mut parts = text.split(STACK);
    while let Some(flat) = parts.next() {
        out.push(Run::Flat(flat));
        if let Some(upper) = parts.next() {
            if let Some(lower) = parts.next() {
                out.push(Run::Stack(upper, lower));
            } else {
                out.push(Run::Flat(upper));
            }
        }
    }
    out
}

impl Run<'_> {
    fn wide(&self, height: f64) -> f64 {
        match self {
            Self::Flat(text) => plain(text, height),
            Self::Stack(upper, lower) => {
                plain(upper, SMALL * height).max(plain(lower, SMALL * height))
            }
        }
    }
}

pub(crate) fn wide(text: &str, height: f64) -> f64 {
    runs(text).iter().map(|run| run.wide(height)).sum()
}

pub(crate) fn coded(text: &str) -> String {
    let parts = runs(text).into_iter().map(|run| match run {
        Run::Flat(text) => text.to_owned(),
        Run::Stack(upper, lower) => format!("{{\\H{SMALL}x;\\S{upper}^ {};}}", lower.trim_start()),
    });
    parts.collect()
}

impl Words {
    #[must_use]
    pub fn split(&self) -> Vec<Self> {
        if !self.text.contains(STACK) {
            return vec![self.clone()];
        }
        let way = P2::new(self.turn.cos(), self.turn.sin());
        let long = wide(&self.text, self.height);
        let mut at = match self.anchor {
            Anchor::Left => self.at,
            Anchor::Middle => self.at.along(way, -long / 2.0),
            Anchor::Right => self.at.along(way, -long),
        };
        let mut out = Vec::new();
        for run in runs(&self.text) {
            let mut put = |text: &str, height: f64, up: f64, shift: f64| {
                if !text.trim().is_empty() {
                    out.push(Self {
                        at: at.along(way, shift).along(way.left(), up),
                        text: text.to_owned(),
                        height,
                        anchor: Anchor::Left,
                        ..self.clone()
                    });
                }
            };
            match run {
                Run::Flat(text) => put(text, self.height, 0.0, 0.0),
                Run::Stack(upper, lower) => {
                    let h = SMALL * self.height;
                    let (u, l) = (upper.trim(), lower.trim());
                    let signed = |s: &str| s.starts_with(['+', '-']);
                    let (u_shift, l_shift) = if u == "0" && signed(l) {
                        (plain("+", h), 0.0)
                    } else if l == "0" && signed(u) {
                        (0.0, plain("+", h))
                    } else {
                        (0.0, 0.0)
                    };
                    put(u, h, HIGH * self.height, u_shift);
                    put(l, h, LOW * self.height, l_shift);
                }
            }
            at = at.along(way, run.wide(self.height));
        }
        out
    }

    pub(crate) fn tall(&self) -> (f64, f64) {
        if self.text.contains(STACK) {
            (LOW * self.height, (HIGH + SMALL) * self.height)
        } else {
            (0.0, self.height)
        }
    }
}

impl Dim {
    #[must_use]
    pub fn ends(&self) -> (P2, P2) {
        let way = P2::new(self.turn.cos(), self.turn.sin());
        let along = |p: P2| P2::new(p.x - self.line.x, p.y - self.line.y).dot(way);
        (
            self.line.along(way, along(self.a)),
            self.line.along(way, along(self.b)),
        )
    }

    fn sizes(&self) -> (f64, f64) {
        let spot = self.spot.as_ref();
        spot.map_or((TEXT, ARROW), |spot| (spot.height, spot.arrow))
    }

    #[must_use]
    pub fn head(&self) -> f64 {
        self.sizes().1
    }

    #[must_use]
    pub fn words(&self) -> Words {
        let (p, q) = self.ends();
        let (height, arrow) = self.sizes();
        let mut turn = self.turn.rem_euclid(std::f64::consts::PI);
        if turn > std::f64::consts::FRAC_PI_2 + 1e-6 {
            turn -= std::f64::consts::PI;
        }
        if let Some(spot) = &self.spot {
            turn = spot.turn.unwrap_or(turn);
            if let Some(at) = spot.text {
                return middle(at, turn, height, &self.label);
            }
        }
        let up = P2::new(-turn.sin(), turn.cos());
        let way = p.way(q);
        let width = wide(&self.label, height);
        let tight = p.to(q) < width + 1.0;
        let middle = if tight {
            let off = arrow.mul_add(1.5, width / 2.0) + 1.0;
            if self.slide < 0.0 {
                p.along(way, self.slide - off)
            } else {
                q.along(way, off + self.slide)
            }
        } else if self.bare && self.slide.abs() < 1e-9 && p.to(q) > 2.0 * width + 4.0 * arrow {
            p.mix(q, 0.5).along(way, width / 2.0 + 1.5)
        } else {
            p.mix(q, 0.5).along(way, self.slide)
        };
        Words {
            at: middle.along(up, 1.0),
            text: self.label.clone(),
            height,
            turn,
            anchor: Anchor::Middle,
            ink: Ink::Dim,
        }
    }

    #[must_use]
    pub fn outside(&self) -> bool {
        let (p, q) = self.ends();
        let asked = self.spot.as_ref().and_then(|spot| spot.out);
        asked.unwrap_or_else(|| p.to(q) < 3.0 * self.head())
    }

    #[must_use]
    pub fn lines(&self) -> Vec<(P2, P2)> {
        let (p, q) = self.ends();
        let way = p.way(q);
        if let Some(spot) = &self.spot {
            return self.placed(spot, (p, q));
        }
        let width = wide(&self.label, TEXT);
        let mut out = Vec::new();
        let tight = p.to(q) < width + 1.0;
        let tail = if tight {
            ARROW.mul_add(1.5, width) + 2.0 + self.slide.abs()
        } else {
            (self.slide.abs() + (width - p.to(q)) / 2.0).max(0.0)
        };
        let (back, tail) = if self.slide < 0.0 {
            (tail, 0.0)
        } else {
            (0.0, tail)
        };
        if self.outside() {
            out.push((
                p.along(way, -back.max(2.0 * ARROW)),
                q.along(way, tail.max(2.0 * ARROW)),
            ));
        } else {
            out.push((p.along(way, -back), q.along(way, tail)));
        }
        if !self.bare {
            for (from, to) in [(self.a, p), (self.b, q)] {
                if from.to(to) > 1.0 {
                    let way = from.way(to);
                    out.push((from.along(way, 0.6), to.along(way, 1.5)));
                }
            }
        }
        out
    }

    fn placed(&self, spot: &Spot, (p, q): (P2, P2)) -> Vec<(P2, P2)> {
        let way = p.way(q);
        let place = |at: P2| P2::new(at.x - p.x, at.y - p.y).dot(way);
        let long = p.to(q);
        let mut reach = (0.0, long);
        if let Some((a, b)) = spot.ends {
            let (a, b) = (place(a), place(b));
            reach = (a.min(b), a.max(b));
        } else if self.outside() {
            reach = (-2.0 * spot.arrow, 2.0f64.mul_add(spot.arrow, long));
        }
        if let Some(at) = spot.text {
            let half = wide(&self.label, spot.height) / 2.0;
            if place(at) < reach.0 {
                reach.0 = place(at) - half;
            } else if place(at) > reach.1 {
                reach.1 = place(at) + half;
            }
        }
        let mut out = vec![(p.along(way, reach.0), p.along(way, reach.1))];
        if spot.text.is_some() {
            out.extend(self.lead(p.along(way, place_clamp(self.words().at, p, way, reach))));
        }
        for (from, to) in [(spot.starts.0, p), (spot.starts.1, q)] {
            if from.to(to) > 0.3 {
                out.push((from, to.along(from.way(to), spot.past)));
            }
        }
        out
    }

    fn lead(&self, foot: P2) -> Option<(P2, P2)> {
        let words = self.words();
        let tway = P2::new(words.turn.cos(), words.turn.sin());
        let half = wide(&self.label, words.height) / 2.0;
        let centre = words.at.along(tway.left(), words.height / 2.0);
        let near = [-half, half]
            .map(|by| centre.along(tway, by))
            .into_iter()
            .min_by(|a, b| foot.to(*a).total_cmp(&foot.to(*b)))?;
        (foot.to(near) > 8.0 * words.height).then(|| (foot, near.along(near.way(foot), 0.8)))
    }

    #[must_use]
    pub fn arrows(&self) -> [(P2, P2); 2] {
        let (p, q) = self.ends();
        let way = p.way(q);
        let sign = if self.outside() { -1.0 } else { 1.0 };
        [
            (p, p.along(way, sign * self.head())),
            (q, q.along(way, -sign * self.head())),
        ]
    }
}

#[cfg(test)]
#[path = "paper.test.rs"]
mod tests;
