use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;
use std::rc::Rc;

use super::flat::{Flat, Shape};
use super::joined::{Cell, around, cell};
use super::mate::Lie;

const NEAR: f64 = 0.03;
const HALF_TURN: f64 = 0.94 * PI;
const FEWEST: usize = 3;
const WIDEST: f64 = 20.0;
const APART: f64 = 30.0;
const SHARED: f64 = 0.8;
const SHORT: f64 = 2.0;
const AGREE: usize = 4;
const LEAD: usize = 2;
const MOST: usize = 24;

pub(super) type Spot = [f64; 2];

#[derive(Clone, Debug)]
pub(super) struct Ring {
    pub(super) across: f64,
    pub(super) handles: Vec<Rc<str>>,
    sweep: f64,
}

#[derive(Clone, Debug)]
pub(super) struct Eye {
    pub(super) at: Spot,
    pub(super) rings: Vec<Ring>,
}

#[derive(Clone, Debug)]
pub(super) struct Run {
    pub(super) level: f64,
    pub(super) low: f64,
    pub(super) high: f64,
    pub(super) handle: Rc<str>,
}

pub(super) struct Runs {
    level: Vec<Run>,
    upright: Vec<Run>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Seat {
    pub(super) lies: Lie,
    pub(super) at: f64,
    low: f64,
    high: f64,
    across: f64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Line {
    pub(super) lies: Lie,
    pub(super) at: f64,
    pub(super) low: f64,
    pub(super) high: f64,
}

pub(super) struct Pair {
    pub(super) eyes: [usize; 2],
    pub(super) lines: [Line; 2],
    pub(super) agree: usize,
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= NEAR
}

pub(super) const fn split(lies: Lie, [x, y]: Spot) -> [f64; 2] {
    match lies {
        Lie::Level => [x, y],
        Lie::Upright => [y, x],
    }
}

fn arc(own: &Flat) -> Option<(Spot, f64, f64)> {
    if let Some((centre, radius)) = own.round() {
        return Some(([centre.x, centre.y], radius, 2.0 * PI));
    }
    if !matches!(own.shape, Shape::Other) || own.points.len() < 5 {
        return None;
    }
    let (first, last) = (own.points.first()?, own.points.last()?);
    let middle = own.points.get(own.points.len() / 2)?;
    let (bx, by) = (middle.x - first.x, middle.y - first.y);
    let (cx, cy) = (last.x - first.x, last.y - first.y);
    let turn = 2.0 * bx.mul_add(cy, -(by * cx));
    let (b, c) = (bx.mul_add(bx, by * by), cx.mul_add(cx, cy * cy));
    if turn.abs() <= b.max(c) * 1e-6 {
        return None;
    }
    let x = cy.mul_add(b, -(by * c)) / turn;
    let y = bx.mul_add(c, -(cx * b)) / turn;
    let (radius, at) = (x.hypot(y), [first.x + x, first.y + y]);
    let even = |p: &arc_geom::Point| close((p.x - at[0]).hypot(p.y - at[1]), radius);
    if !own.points.iter().all(even) {
        return None;
    }
    let steps = own.points.iter().zip(own.points.iter().skip(1));
    let sweep = steps.map(|(a, b)| {
        let half = (b.x - a.x).hypot(b.y - a.y) / 2.0 / radius;
        2.0 * half.min(1.0).asin()
    });
    Some((at, radius, sweep.sum()))
}

pub(super) fn eyes(all: &[Flat]) -> Vec<Eye> {
    let mut out: Vec<Eye> = Vec::new();
    let mut seats: BTreeMap<Cell, Vec<usize>> = BTreeMap::new();
    for own in all {
        let Some((at, radius, sweep)) = arc(own) else {
            continue;
        };
        let near = around().filter_map(|side| seats.get(&cell(at, NEAR, side)));
        let held = near.flatten().copied().find(|seat| {
            let eye = out.get(*seat);
            eye.is_some_and(|eye| close(eye.at[0], at[0]) && close(eye.at[1], at[1]))
        });
        let seat = held.unwrap_or_else(|| {
            out.push(Eye {
                at,
                rings: Vec::new(),
            });
            let seat = out.len().saturating_sub(1);
            seats.entry(cell(at, NEAR, [0, 0])).or_default().push(seat);
            seat
        });
        let Some(eye) = out.get_mut(seat) else {
            continue;
        };
        let across = 2.0 * radius;
        if let Some(ring) = eye.rings.iter_mut().find(|own| close(own.across, across)) {
            ring.sweep += sweep;
            if !ring.handles.contains(&own.handle) {
                ring.handles.push(Rc::clone(&own.handle));
            }
        } else {
            eye.rings.push(Ring {
                across,
                handles: vec![Rc::clone(&own.handle)],
                sweep,
            });
        }
    }
    for eye in &mut out {
        eye.rings.retain(|own| own.sweep >= HALF_TURN);
        eye.rings.sort_by(|a, b| a.across.total_cmp(&b.across));
    }
    out.retain(|eye| eye.rings.len() >= FEWEST && eye.wide() >= WIDEST);
    out.sort_by_key(|eye| std::cmp::Reverse(eye.rings.len()));
    out.truncate(MOST);
    out
}

impl Eye {
    pub(super) fn wide(&self) -> f64 {
        self.rings.last().map_or(0.0, |own| own.across)
    }
}

impl Runs {
    pub(super) fn of(all: &[Flat]) -> Self {
        let mut out = Self {
            level: Vec::new(),
            upright: Vec::new(),
        };
        for own in all {
            let Some((a, b)) = own.ends() else { continue };
            for lies in [Lie::Level, Lie::Upright] {
                let ([p, from], [q, to]) = (split(lies, [a.x, a.y]), split(lies, [b.x, b.y]));
                if close(from, to) && (p - q).abs() > NEAR {
                    let list = match lies {
                        Lie::Level => &mut out.level,
                        Lie::Upright => &mut out.upright,
                    };
                    list.push(Run {
                        level: f64::midpoint(from, to),
                        low: p.min(q),
                        high: p.max(q),
                        handle: Rc::clone(&own.handle),
                    });
                }
            }
        }
        for list in [&mut out.level, &mut out.upright] {
            list.sort_by(|a, b| a.level.total_cmp(&b.level));
        }
        out
    }

    const fn all(&self, lies: Lie) -> &Vec<Run> {
        match lies {
            Lie::Level => &self.level,
            Lie::Upright => &self.upright,
        }
    }

    pub(super) fn between(&self, lies: Lie, low: f64, high: f64) -> &[Run] {
        let list = self.all(lies);
        let from = list.partition_point(|own| own.level < low);
        let to = list.partition_point(|own| own.level <= high);
        list.get(from..to).unwrap_or_default()
    }

    fn seats(&self, across: f64) -> Vec<Seat> {
        let mut out = Vec::new();
        for lies in [Lie::Level, Lie::Upright] {
            for own in self.all(lies) {
                if own.high - own.low < SHORT {
                    continue;
                }
                let level = own.level + across;
                for other in self.between(lies, level - NEAR, level + NEAR) {
                    let (low, high) = (own.low.max(other.low), own.high.min(other.high));
                    let long = (own.high - own.low).max(other.high - other.low);
                    if high - low >= SHARED * long {
                        out.push(Seat {
                            lies,
                            at: f64::midpoint(own.level, other.level),
                            low,
                            high,
                            across,
                        });
                    }
                }
            }
        }
        out
    }
}

fn apart(seat: &Seat, eyes: [&Eye; 2]) -> bool {
    let reach = eyes[0].wide().max(eyes[1].wide()) / 2.0;
    let [[a, up], [b, over]] = eyes.map(|own| split(seat.lies, own.at));
    let beside = (seat.at - up).abs().min((seat.at - over).abs()) >= reach;
    beside || seat.high < a.min(b) - reach || seat.low > a.max(b) + reach
}

fn lines(seats: &[Seat], eyes: [&Eye; 2]) -> Vec<(Line, usize)> {
    let mut own: Vec<&Seat> = seats.iter().filter(|own| apart(own, eyes)).collect();
    own.sort_by(|a, b| {
        let upright = |own: &Seat| own.lies == Lie::Upright;
        upright(a).cmp(&upright(b)).then(a.at.total_cmp(&b.at))
    });
    let groups = own.chunk_by(|a, b| a.lies == b.lies && close(a.at, b.at));
    let lines = groups.filter_map(|group| {
        let first = group.first()?;
        let widths: BTreeSet<u64> = group.iter().map(|own| own.across.to_bits()).collect();
        let line = Line {
            lies: first.lies,
            at: first.at,
            low: group.iter().map(|own| own.low).fold(f64::MAX, f64::min),
            high: group.iter().map(|own| own.high).fold(f64::MIN, f64::max),
        };
        Some((line, widths.len()))
    });
    lines.collect()
}

fn best(eyes: [&Eye; 2], seats: [&[Seat]; 2], at: [usize; 2]) -> Option<Pair> {
    let gap = (eyes[0].at[0] - eyes[1].at[0]).hypot(eyes[0].at[1] - eyes[1].at[1]);
    if gap < APART {
        return None;
    }
    let [one, two] = seats.map(|own| lines(own, eyes));
    let mut found: Vec<Pair> = Vec::new();
    for (a, many) in &one {
        for (b, more) in &two {
            let agree = many + more;
            if a.lies == b.lies && close((a.at - b.at).abs(), gap) && agree >= AGREE {
                found.push(Pair {
                    eyes: at,
                    lines: [*a, *b],
                    agree,
                });
            }
        }
    }
    found.sort_by_key(|own| std::cmp::Reverse(own.agree));
    let mut found = found.into_iter();
    let first = found.next()?;
    let clear = found
        .next()
        .is_none_or(|next| next.agree + LEAD <= first.agree);
    clear.then_some(first)
}

pub(super) fn paired(eyes: &[Eye], runs: &Runs) -> Vec<Pair> {
    let mut known: BTreeMap<u64, Vec<Seat>> = BTreeMap::new();
    let seats: Vec<Vec<Seat>> = eyes
        .iter()
        .map(|eye| {
            let rings = eye.rings.iter().flat_map(|ring| {
                let held = known.entry(ring.across.to_bits());
                held.or_insert_with(|| runs.seats(ring.across)).clone()
            });
            rings.collect()
        })
        .collect();
    let mut out: Vec<Pair> = Vec::new();
    for (i, (one, a)) in eyes.iter().zip(&seats).enumerate() {
        for (j, (two, b)) in eyes.iter().zip(&seats).enumerate().skip(i + 1) {
            out.extend(best([one, two], [a, b], [i, j]));
        }
    }
    out.sort_by_key(|own| std::cmp::Reverse(own.agree));
    out
}
