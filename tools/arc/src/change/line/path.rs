use std::cmp::Ordering;

use super::curve::{Curve, NEAR, Spot, crossings};

#[derive(Clone, Copy, Debug)]
pub(in crate::change) struct Part {
    pub(in crate::change) curve: Curve,
    pub(in crate::change) wide: (f64, f64),
}

impl Part {
    pub(in crate::change) const fn thin(curve: Curve) -> Self {
        Self {
            curve,
            wide: (0.0, 0.0),
        }
    }

    pub(in crate::change) fn cut(&self, from: f64, to: f64) -> Self {
        let wide = |u: f64| (self.wide.1 - self.wide.0).mul_add(u.clamp(0.0, 1.0), self.wide.0);
        Self {
            curve: self.curve.part(from, to),
            wide: (wide(from), wide(to)),
        }
    }
}

#[derive(Clone, Debug)]
pub(in crate::change) struct Path {
    pub(in crate::change) parts: Vec<Part>,
    pub(in crate::change) closed: bool,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::change) struct Stop {
    pub(in crate::change) part: usize,
    pub(in crate::change) u: f64,
}

impl Stop {
    fn order(&self, other: &Self) -> Ordering {
        self.part.cmp(&other.part).then(self.u.total_cmp(&other.u))
    }
}

impl Path {
    pub(in crate::change) fn of(curve: Curve) -> Self {
        Self {
            closed: curve.full(),
            parts: vec![Part::thin(curve)],
        }
    }

    pub(in crate::change) fn spot(&self, stop: Stop) -> Spot {
        let part = self.parts.get(stop.part);
        part.map_or(Spot::new(f64::NAN, f64::NAN), |part| part.curve.at(stop.u))
    }

    fn ends(&self) -> (Stop, Stop) {
        let last = self.parts.len().saturating_sub(1);
        (Stop { part: 0, u: 0.0 }, Stop { part: last, u: 1.0 })
    }

    pub(in crate::change) fn tips(&self) -> Option<(Spot, Spot)> {
        let (from, to) = self.ends();
        (!self.closed).then(|| (self.spot(from), self.spot(to)))
    }

    pub(in crate::change) fn near(&self, to: Spot) -> Stop {
        let each = self.parts.iter().enumerate();
        let each = each.map(|(part, own)| Stop {
            part,
            u: own.curve.near(to),
        });
        let gap = |stop: &Stop| self.spot(*stop).far(to);
        each.min_by(|a, b| gap(a).total_cmp(&gap(b)))
            .unwrap_or(Stop { part: 0, u: 0.0 })
    }

    pub(in crate::change) fn gap(&self, to: Spot) -> f64 {
        self.spot(self.near(to)).far(to)
    }

    pub(in crate::change) fn meets(&self, other: &Self, reach: (bool, bool)) -> Vec<Stop> {
        let last = self.parts.len().saturating_sub(1);
        let slack = |curve: &Curve| NEAR / curve.long().max(NEAR);
        let mut out: Vec<Stop> = Vec::new();
        for (part, own) in self.parts.iter().enumerate() {
            let near = slack(&own.curve);
            let before = reach.0 && part == 0 && !self.closed;
            let after = reach.1 && part == last && !self.closed;
            for held in &other.parts {
                let edge = slack(&held.curve);
                for (u, v) in crossings(&own.curve, &held.curve) {
                    let on = held.curve.shares(v);
                    if !on.iter().any(|v| (-edge..=1.0 + edge).contains(v)) {
                        continue;
                    }
                    for u in own.curve.shares(u) {
                        let inside = (-near..=1.0 + near).contains(&u);
                        if inside {
                            let u = u.clamp(0.0, 1.0);
                            out.push(Stop { part, u });
                        } else if u < 0.0 && before || u > 1.0 && after {
                            out.push(Stop { part, u });
                        }
                    }
                }
            }
        }
        self.tidy(out)
    }

    pub(in crate::change) fn tidy(&self, mut stops: Vec<Stop>) -> Vec<Stop> {
        stops.sort_by(Stop::order);
        let mut out: Vec<Stop> = Vec::new();
        for stop in stops {
            let here = self.spot(stop);
            let seen = |own: &Stop| {
                self.spot(*own).far(here) < NEAR && self.between(*own, stop).long() < 10.0 * NEAR
            };
            let lap = self.closed
                && out.first().is_some_and(|own| {
                    self.spot(*own).far(here) < NEAR
                        && self.between(stop, *own).long() < 10.0 * NEAR
                });
            if !out.last().is_some_and(seen) && !lap {
                out.push(stop);
            }
        }
        out
    }

    pub(in crate::change) fn long(&self) -> f64 {
        self.parts.iter().map(|part| part.curve.long()).sum()
    }

    pub(in crate::change) fn walk(&self, from: Stop, by: f64) -> Option<Stop> {
        let mut at = from;
        let mut left = by;
        for _ in 0..=2 * self.parts.len() {
            let curve = self.parts.get(at.part)?.curve;
            let end = if by < 0.0 { 0.0 } else { 1.0 };
            let (low, high) = if at.u < end { (at.u, end) } else { (end, at.u) };
            let room = curve.part(low, high).long();
            if left.abs() <= room + NEAR {
                let u = curve.walk(at.u, left).clamp(0.0, 1.0);
                return Some(Stop { part: at.part, u });
            }
            left -= room.copysign(by);
            let last = self.parts.len() - 1;
            let next = if by < 0.0 {
                let part = at.part.checked_sub(1);
                part.or_else(|| self.closed.then_some(last))?
            } else if at.part < last {
                at.part + 1
            } else if self.closed {
                0
            } else {
                return None;
            };
            at = Stop {
                part: next,
                u: 1.0 - end,
            };
        }
        None
    }

    pub(in crate::change) fn between(&self, from: Stop, to: Stop) -> Self {
        let wraps = from.order(&to) == Ordering::Greater;
        let mut parts = Vec::new();
        let each = self.parts.iter().enumerate();
        let mut add = |part: &Part, low: f64, high: f64| {
            if part.curve.part(low, high).long() > NEAR {
                parts.push(part.cut(low, high));
            }
        };
        if wraps {
            for (at, part) in each.clone().filter(|(at, _)| *at >= from.part) {
                add(part, if at == from.part { from.u } else { 0.0 }, 1.0);
            }
            for (at, part) in each.filter(|(at, _)| *at <= to.part) {
                add(part, 0.0, if at == to.part { to.u } else { 1.0 });
            }
            if let ([.., last], Some(first)) = (parts.as_slice(), self.parts.first())
                && self.parts.len() == 1
                && parts.len() == 2
                && let Curve::Round(_) = last.curve
            {
                let lap = first.curve.lap().unwrap_or(1.0);
                parts = vec![first.cut(from.u, to.u + lap)];
            }
        } else {
            let held = each.filter(|(at, _)| (from.part..=to.part).contains(at));
            for (at, part) in held {
                let low = if at == from.part { from.u } else { 0.0 };
                let high = if at == to.part { to.u } else { 1.0 };
                add(part, low, high);
            }
        }
        Self {
            parts,
            closed: false,
        }
    }

    fn inner(&self, stops: Vec<Stop>) -> Vec<Stop> {
        let stops = self.tidy(stops);
        let Some((from, to)) = self.tips() else {
            return stops;
        };
        stops
            .into_iter()
            .filter(|stop| {
                let here = self.spot(*stop);
                here.far(from) > NEAR && here.far(to) > NEAR
            })
            .collect()
    }

    pub(in crate::change) fn pieces(&self, stops: Vec<Stop>) -> Vec<(Stop, Stop)> {
        let stops = self.inner(stops);
        let (from, to) = self.ends();
        let bounds: Vec<Stop> = if self.closed {
            let first = stops.first().copied();
            stops.into_iter().chain(first).collect()
        } else {
            [from].into_iter().chain(stops).chain([to]).collect()
        };
        bounds
            .windows(2)
            .filter_map(|pair| match pair {
                [a, b] => Some((*a, *b)),
                _ => None,
            })
            .collect()
    }

    pub(in crate::change) fn piece(&self, (from, to): (Stop, Stop)) -> Self {
        if self.closed && self.spot(from).far(self.spot(to)) < NEAR {
            let last = self.parts.len();
            let mut parts = self.parts.clone();
            let Some(own) = self.parts.get(from.part) else {
                return self.clone();
            };
            if last == 1 && own.curve.lap().is_some() {
                parts = vec![own.cut(from.u, from.u + own.curve.lap().unwrap_or(1.0))];
            } else {
                parts.rotate_left(from.part);
                if let Some(first) = parts.first_mut() {
                    *first = own.cut(from.u, 1.0);
                }
                parts.push(own.cut(0.0, from.u));
                parts.retain(|part| part.curve.long() > NEAR);
            }
            return Self {
                parts,
                closed: false,
            };
        }
        self.between(from, to)
    }

    pub(in crate::change) fn without(&self, gone: &[(Stop, Stop)]) -> Vec<Self> {
        let bare = |piece: &Self| piece.long() > NEAR;
        if self.closed {
            let next = gone.iter().skip(1).chain(gone.first());
            let kept = gone
                .iter()
                .zip(next)
                .map(|((_, b), (a, _))| self.between(*b, *a));
            return kept.filter(bare).collect();
        }
        let (from, to) = self.ends();
        let starts = [from].into_iter().chain(gone.iter().map(|(_, b)| *b));
        let stops = gone.iter().map(|(a, _)| *a).chain([to]);
        starts
            .zip(stops)
            .filter(|(a, b)| a.order(b) == Ordering::Less)
            .map(|(a, b)| self.between(a, b))
            .filter(bare)
            .collect()
    }

    pub(in crate::change) fn reached(&self, stop: Stop) -> Self {
        let mut out = self.clone();
        if let Some(part) = out.parts.get_mut(stop.part) {
            *part = if stop.u < 0.0 {
                part.cut(stop.u, 1.0)
            } else {
                part.cut(0.0, stop.u)
            };
        }
        out
    }
}
