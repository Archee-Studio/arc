use std::f64::consts::{PI, TAU};

use arc_cad::{Ink, P2, Path2};

use super::value::{self, Said};
use crate::ink::Kind;
use crate::page::{Form, Page, Seen, Thing};
use crate::ring::area;

pub(crate) const CLOSE: f64 = 0.03;
const MOST_TURN: f64 = 1.01 * PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    X,
    Y,
}

impl Axis {
    pub(crate) const BOTH: [Self; 2] = [Self::X, Self::Y];

    pub(crate) const fn of(self, p: P2) -> f64 {
        match self {
            Self::X => p.x,
            Self::Y => p.y,
        }
    }

    pub(crate) const fn other(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y => Self::X,
        }
    }

    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Round {
    pub(crate) at: P2,
    pub(crate) r: f64,
    pub(crate) ink: Ink,
    pub(crate) whole: bool,
    pub(crate) sweep: f64,
}

impl Round {
    pub(crate) fn most(&self) -> bool {
        self.whole || self.sweep > MOST_TURN
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Wall {
    pub(crate) at: f64,
    pub(crate) low: f64,
    pub(crate) high: f64,
    pub(crate) ink: Ink,
}

#[derive(Clone, Debug)]
pub(crate) struct Size {
    pub(crate) name: String,
    pub(crate) text: String,
    pub(crate) said: Said,
    pub(crate) kind: Kind,
    pub(crate) real: f64,
    pub(crate) spots: Vec<P2>,
}

impl Size {
    pub(crate) fn axis(&self) -> Option<Axis> {
        let Kind::Along(turn) = self.kind else {
            return None;
        };
        if turn.sin().abs() < 1e-4 {
            Some(Axis::X)
        } else if turn.cos().abs() < 1e-4 {
            Some(Axis::Y)
        } else {
            None
        }
    }

    pub(crate) fn middle(&self) -> P2 {
        match (self.spots.first(), self.spots.last()) {
            (Some(a), Some(b)) => a.mix(*b, 0.5),
            _ => P2::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Call {
    pub(crate) text: String,
    pub(crate) said: Said,
    pub(crate) at: P2,
    pub(crate) pointed: bool,
}

#[derive(Debug)]
pub(crate) struct Look<'p> {
    pub(crate) seen: &'p Seen,
    pub(crate) lines: Vec<(Ink, Path2)>,
    pub(crate) rounds: Vec<Round>,
    pub(crate) sizes: Vec<Size>,
    pub(crate) calls: Vec<Call>,
}

pub(crate) fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < CLOSE
}

fn line(thing: &Thing) -> Option<(Ink, Path2)> {
    match &thing.body {
        Form::Path(path) => Some((thing.ink, path.clone())),
        _ => None,
    }
}

impl<'p> Look<'p> {
    fn new(seen: &'p Seen) -> Self {
        let lines: Vec<(Ink, Path2)> = seen.things.iter().filter_map(line).collect();
        let mut rounds: Vec<Round> = Vec::new();
        let mut add = |at: P2, r: f64, ink: Ink, sweep: f64| {
            let whole = sweep > TAU - 1e-6;
            let known = rounds
                .iter()
                .any(|own| own.at.to(at) < CLOSE && same(own.r, r) && own.whole == whole);
            if !known {
                rounds.push(Round {
                    at,
                    r,
                    ink,
                    whole,
                    sweep,
                });
            }
        };
        for ring in &seen.view.shapes.rings {
            if let Some((at, r)) = ring.disc() {
                add(seen.local(at), r * seen.scale, Ink::Outline, TAU);
            }
        }
        for (ink, path) in &lines {
            if let Path2::Arc {
                center,
                radius,
                sweep,
                ..
            } = path
            {
                add(*center, *radius, *ink, sweep.abs());
            }
        }
        let mut sizes = Vec::new();
        let mut calls = Vec::new();
        for thing in &seen.things {
            match &thing.body {
                Form::Size {
                    kind, value, spots, ..
                } => sizes.push(Size {
                    name: thing.name.clone(),
                    text: thing.text.clone(),
                    said: value::read(&thing.text),
                    kind: *kind,
                    real: *value,
                    spots: spots.clone(),
                }),
                Form::Note { at, pointed } => calls.push(Call {
                    text: thing.text.clone(),
                    said: value::read(&thing.text),
                    at: *at,
                    pointed: *pointed,
                }),
                _ => {}
            }
        }
        Self {
            seen,
            lines,
            rounds,
            sizes,
            calls,
        }
    }

    pub(crate) fn name(&self) -> &str {
        &self.seen.name
    }

    pub(crate) fn span(&self, axis: Axis) -> f64 {
        match axis {
            Axis::X => self.seen.wide(),
            Axis::Y => self.seen.high(),
        }
    }

    pub(crate) fn holes(&self) -> impl Iterator<Item = &Round> {
        let own = self.rounds.iter();
        own.filter(|round| round.whole && matches!(round.ink, Ink::Outline | Ink::Hidden))
    }

    pub(crate) fn drawn(&self, ink: Ink) -> bool {
        self.lines.iter().any(|(own, _)| *own == ink)
    }

    pub(crate) fn cut(&self) -> bool {
        !self.seen.view.fills.is_empty()
    }

    pub(crate) fn walls(&self, axis: Axis) -> Vec<Wall> {
        let own = self.lines.iter().filter_map(|(ink, path)| match path {
            Path2::Line(a, b) if same(axis.of(*a), axis.of(*b)) => {
                let (from, to) = (axis.other().of(*a), axis.other().of(*b));
                Some(Wall {
                    at: axis.of(*a),
                    low: from.min(to),
                    high: from.max(to),
                    ink: *ink,
                })
            }
            _ => None,
        });
        own.collect()
    }

    pub(crate) fn pictorial(&self) -> bool {
        let upright = |axis| self.walls(axis).iter().any(|wall| wall.ink != Ink::Center);
        let slanted = self.lines.iter().filter(|(ink, path)| match path {
            Path2::Line(a, b) => *ink != Ink::Center && !same(a.x, b.x) && !same(a.y, b.y),
            _ => false,
        });
        self.sizes.is_empty() && !upright(Axis::Y) && slanted.count() > 3
    }

    pub(crate) fn edged(&self, hole: &Round) -> bool {
        let bounds = Axis::BOTH.into_iter().any(|axis| {
            let at = axis.of(hole.at);
            same(at, hole.r) || same(at + hole.r, self.span(axis))
        });
        let arc = |path: &Path2| {
            matches!(path, Path2::Arc { center, radius, .. }
                if self.seen.local(*center).to(hole.at) < CLOSE
                    && same(radius * self.seen.scale, hole.r))
        };
        let outline = self.seen.outline();
        bounds || outline.is_some_and(|ring| ring.paths.iter().any(arc))
    }

    pub(crate) fn ends(&self, axis: Axis, known: &dyn Fn(&Round) -> bool) -> bool {
        let wide = self.span(axis);
        let held = |level: f64| {
            self.walls(axis)
                .iter()
                .any(|wall| wall.ink == Ink::Outline && same(wall.at, level))
                || self.rounds.iter().any(|round| {
                    let at = axis.of(round.at);
                    let tip = same(at - round.r, level) || same(at + round.r, level);
                    let marked = self.lines.iter().any(|(ink, path)| {
                        *ink == Ink::Center
                            && same(axis.of(path.at(0.0)), at)
                            && same(axis.of(path.at(1.0)), at)
                    });
                    round.ink == Ink::Outline && tip && marked && known(round)
                })
        };
        held(0.0) && held(wide)
    }

    pub(crate) fn levels(&self, axis: Axis) -> Vec<f64> {
        let mut out = Vec::new();
        for (ink, path) in &self.lines {
            if *ink == Ink::Center {
                continue;
            }
            out.extend([axis.of(path.at(0.0)), axis.of(path.at(1.0))]);
            if let Some(own) = area(path) {
                out.extend([axis.of(own.low), axis.of(own.high)]);
            }
            if let Path2::Arc { center, radius, .. } = path {
                let at = axis.of(*center);
                out.extend([at - radius, at + radius]);
            }
        }
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
        out
    }
}

pub(crate) fn looks(page: &Page) -> Vec<Look<'_>> {
    page.real().map(|(_, seen)| Look::new(seen)).collect()
}

pub(crate) fn shared(a: &Look<'_>, b: &Look<'_>, axis: Axis) -> Option<f64> {
    if (a.seen.scale / b.seen.scale - 1.0).abs() > 1e-6 {
        return None;
    }
    let (one, two) = (a.seen.view.area, b.seen.view.area);
    let by = (axis.of(two.low) - axis.of(one.low)) * a.seen.scale;
    let end = (axis.of(two.high) - axis.of(one.high)) * a.seen.scale;
    let apart = axis.other();
    let clear = apart.of(one.low) > apart.of(two.high) || apart.of(two.low) > apart.of(one.high);
    (clear && same(by, 0.0) && same(end, 0.0)).then_some(by)
}
