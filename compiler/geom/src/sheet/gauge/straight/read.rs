use super::super::super::{Item, Lettering, Mark};
use super::super::flat::{At, centre, half_turn, near, spots, wide};
use super::super::{Gauge, Refusal};
use super::Axis;

const SLACK: f64 = 2e-3;
const FAR: f64 = 3.0;
const POINTED: [&str; 7] = [
    "",
    "CLOSEDFILLED",
    "CLOSED",
    "CLOSEDBLANK",
    "OPEN",
    "OPEN30",
    "OPEN90",
];

#[derive(Clone, Copy, Debug)]
pub(super) struct Ext {
    pub(super) side: usize,
    pub(super) sign: f64,
    pub(super) ends: [(bool, f64); 2],
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Part {
    Ext(Ext),
    Along(f64, f64),
    Head(usize),
    Spot(usize),
    Words,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Head {
    pub(super) long: f64,
    pub(super) out: bool,
    pub(super) points: bool,
    pub(super) filled: bool,
}

pub(super) struct Read<'a> {
    pub(super) axis: Axis,
    pub(super) ends: [f64; 2],
    pub(super) held: At,
    pub(super) slack: f64,
    pub(super) tall: f64,
    pub(super) parts: Vec<Part>,
    pub(super) heads: [Option<Head>; 2],
    pub(super) words: Option<&'a Lettering>,
}

fn pointed(block: &str) -> bool {
    let name = block.trim_start_matches('_').to_ascii_uppercase();
    POINTED.contains(&name.as_str())
}

impl<'a> Read<'a> {
    pub(super) fn of(kind: u8, gauge: &Gauge, items: &'a [Item]) -> Result<Self, Refusal> {
        let axis = Axis::of(gauge, kind)?;
        let (a, b) = gauge.pair().ok_or(Refusal::Kind)?;
        let words = items.iter().find_map(|item| match &item.mark {
            Mark::Text(own) if !own.text.trim().is_empty() => Some(own),
            _ => None,
        });
        let spoken =
            |item: &&Item| matches!(&item.mark, Mark::Text(own) if !own.text.trim().is_empty());
        if items.iter().filter(spoken).count() > 1 {
            return Err(Refusal::Parts);
        }
        let tall = words.map_or(1.0, |own| own.height);
        let mut out = Self {
            axis,
            ends: [axis.split(a).1, axis.split(b).1],
            held: At::of(gauge.line.unwrap_or_default()),
            slack: SLACK * tall.max(1e-3),
            tall,
            parts: Vec::with_capacity(items.len()),
            heads: [None, None],
            words,
        };
        for item in items {
            let part = out.part(&item.mark)?;
            out.parts.push(part);
        }
        Ok(out)
    }

    pub(super) fn near(&self, a: f64, b: f64) -> bool {
        near(a, b, self.slack)
    }

    fn part(&mut self, mark: &Mark) -> Result<Part, Refusal> {
        match mark {
            Mark::Text(_) => return Ok(Part::Words),
            Mark::Point(at) => return self.spot(At::of(*at)),
            Mark::Line([px, py, qx, qy]) => {
                let (p, q) = (
                    self.axis.split(At::new(*px, *py)),
                    self.axis.split(At::new(*qx, *qy)),
                );
                let side = [0, 1]
                    .into_iter()
                    .find(|side| self.near(p.0, self.axis.tip(*side)));
                if let Some(side) = side.filter(|_| self.near(p.0, q.0)) {
                    return Ok(Part::Ext(self.ext(side, p.1, q.1)));
                }
                if self.near(p.1, 0.0) && self.near(q.1, 0.0) {
                    return Ok(Part::Along(p.0.min(q.0), p.0.max(q.0)));
                }
            }
            _ => {}
        }
        self.head(mark)
    }

    fn ext(&self, side: usize, p: f64, q: f64) -> Ext {
        let [foot, other] = if side == 0 {
            self.ends
        } else {
            [self.ends[1], self.ends[0]]
        };
        let (line, far) = (0.0, FAR * self.tall);
        let cost = |a: f64, b: f64| (a - foot).abs() + (b - line).abs();
        let first = if self.near(foot, line) {
            (p - foot).abs() <= (q - foot).abs()
        } else {
            cost(p, q) <= cost(q, p)
        };
        let over = if first { q } else { p };
        let start = if first { p } else { q };
        let side_of = if !self.near(foot, line) {
            line - foot
        } else if self.near(over, line) {
            line - other
        } else {
            over
        };
        let sign = if side_of < 0.0 { -1.0 } else { 1.0 };
        let fixed = (start - foot).abs() > far && (start - line).abs() < (start - foot).abs();
        let foot_end = if fixed {
            (false, start * sign)
        } else {
            (true, (start - foot) * sign)
        };
        let line_end = (false, over * sign);
        Ext {
            side,
            sign,
            ends: if first {
                [foot_end, line_end]
            } else {
                [line_end, foot_end]
            },
        }
    }

    fn spot(&self, at: At) -> Result<Part, Refusal> {
        let (along, off) = self.axis.split(at);
        let at_foot = |side: usize| {
            let foot = self.ends.get(side).copied().unwrap_or_default();
            self.near(along, self.axis.tip(side)) && self.near(off, foot)
        };
        if at_foot(0) {
            Ok(Part::Spot(0))
        } else if at_foot(1) {
            Ok(Part::Spot(1))
        } else if (at - self.held).long() <= self.slack {
            Ok(Part::Spot(2))
        } else {
            Err(Refusal::Parts)
        }
    }

    fn head(&mut self, mark: &Mark) -> Result<Part, Refusal> {
        let points = spots(mark);
        let side = [0, 1].into_iter().find(|side| {
            let tip = self.axis.at(self.axis.tip(*side), 0.0);
            points.iter().any(|own| (*own - tip).long() <= self.slack)
        });
        let Some(side) = side else {
            return Err(Refusal::Parts);
        };
        let outward = if side == 0 { -1.0 } else { 1.0 };
        let reach = |at: &At| (self.axis.split(*at).0 - self.axis.tip(side)) * outward;
        let head =
            if let Mark::Insert(placed) = mark {
                let way = At::turned(placed.rotation) * placed.scale[0].signum();
                Head {
                    long: placed.scale[0].abs(),
                    out: way.dot(self.axis.way) * outward < 0.0,
                    points: pointed(&placed.block),
                    filled: placed.block.to_ascii_uppercase().contains("CLOSED"),
                }
            } else {
                let far = points.iter().map(reach).fold(0.0, |far: f64, own| {
                    if own.abs() > far.abs() { own } else { far }
                });
                Head {
                    long: far.abs(),
                    out: far > 0.0,
                    points: points.len() > 1 && far.abs() > self.slack,
                    filled: matches!(mark, Mark::Solid(_)),
                }
            };
        let known = self.heads.get_mut(side).ok_or(Refusal::Parts)?;
        if known.is_none_or(|own| head.long > own.long) {
            *known = Some(head);
        }
        Ok(Part::Head(side))
    }

    pub(super) fn along(&self) -> Vec<(f64, f64)> {
        let parts = self.parts.iter();
        parts
            .filter_map(|part| match part {
                Part::Along(from, to) => Some((*from, *to)),
                _ => None,
            })
            .collect()
    }
}

pub(super) struct Words {
    pub(super) mid: At,
    pub(super) level: bool,
    pub(super) crosses: bool,
    pub(super) turn: f64,
    pub(super) wide: f64,
    pub(super) tall: f64,
}

impl Words {
    pub(super) fn of(text: &Lettering, axis: &Axis) -> Self {
        let lean = half_turn(text.rotation - axis.way.degrees()).abs();
        Self {
            mid: centre(text),
            level: lean < 0.5,
            crosses: near(lean, 90.0, 0.5),
            turn: text.rotation,
            wide: wide(text),
            tall: text.height,
        }
    }

    pub(super) fn off(&self, axis: &Axis) -> f64 {
        axis.split(self.mid).1
    }

    pub(super) fn inline(&self, axis: &Axis) -> bool {
        self.off(axis).abs() <= self.tall / 2.0
    }
}
