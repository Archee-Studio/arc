use std::f64::consts::{PI, TAU};

use super::curve::{Curve, NEAR, Round, Spot, crossings, halved};
use super::path::{Part, Path};

#[derive(Clone, Copy, Debug)]
pub(in crate::change) enum Bend {
    Round(f64),
    Cut(f64, f64),
    Slant(f64, f64),
}

#[derive(Clone, Copy, Debug)]
pub(in crate::change) struct Leg {
    pub(in crate::change) curve: Curve,
    pub(in crate::change) from: f64,
    pub(in crate::change) to: f64,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::change) struct Joint {
    pub(in crate::change) a: f64,
    pub(in crate::change) b: f64,
    pub(in crate::change) piece: Option<Curve>,
}

impl Leg {
    fn held(&self, u: f64) -> Option<f64> {
        let slack = NEAR / self.curve.long().max(NEAR);
        let (low, high) = (self.from.min(self.to), self.from.max(self.to));
        let all = self.curve.shares(u).into_iter();
        all.filter(|u| (low - slack..=high + slack).contains(u))
            .min_by(|a, b| (a - self.from).abs().total_cmp(&(b - self.from).abs()))
    }

    fn at(&self, far: f64) -> Option<f64> {
        let ring = Curve::Round(Round::circle(self.curve.at(self.from), far, 0.0, TAU));
        let all = crossings(&self.curve, &ring).into_iter();
        all.filter_map(|(u, _)| self.held(u))
            .min_by(|a, b| (a - self.from).abs().total_cmp(&(b - self.from).abs()))
    }

    fn away(&self) -> Spot {
        self.curve.way(self.from) * (self.to - self.from).signum()
    }
}

fn arc(centre: Spot, r: f64, from: Spot, to: Spot) -> Curve {
    let start = (from - centre).angle();
    let sweep = ((to - centre).angle() - start + PI).rem_euclid(TAU) - PI;
    Curve::Round(Round::circle(centre, r, start, sweep))
}

fn centres(a: &Leg, b: &Leg, r: f64) -> Vec<(f64, Spot)> {
    let sides = [(r, r), (r, -r), (-r, r), (-r, -r)];
    if a.curve.plain() && b.curve.plain() {
        let pairs = sides.into_iter().filter_map(|(s, t)| {
            let one = a.curve.beside(s)?;
            Some((one, crossings(&one, &b.curve.beside(t)?)))
        });
        return pairs
            .flat_map(|(one, found)| {
                let each = found.into_iter();
                each.map(|(u, _)| (u, one.at(u))).collect::<Vec<_>>()
            })
            .collect();
    }
    let mut out = Vec::new();
    for side in [r, -r] {
        let centre = |u: f64| a.curve.at(u) + a.curve.way(u).left() * side;
        let off = |u: f64| b.curve.gap(centre(u)) - r;
        let step = (a.to - a.from) / 400.0;
        for at in 0..400_u32 {
            let from = step.mul_add(f64::from(at), a.from);
            let found = halved(from, from + step, &off);
            let found = found.filter(|u| off(*u).abs() < 1e-6);
            out.extend(found.map(|u| (u, centre(u))));
        }
    }
    out
}

fn rounded(a: &Leg, b: &Leg, r: f64) -> Option<Joint> {
    if r <= NEAR {
        return Some(Joint {
            a: a.from,
            b: b.from,
            piece: None,
        });
    }
    let corner = a.curve.at(a.from);
    let found = centres(a, b, r).into_iter().filter_map(|(u, centre)| {
        let (u, v) = (a.held(u)?, b.held(b.curve.foot(centre))?);
        let (p, q) = (a.curve.at(u), b.curve.at(v));
        let near = 1e-6f64.max(r * 1e-9);
        let touches = (p.far(centre) - r).abs() < near && (q.far(centre) - r).abs() < near;
        (touches && p.far(q) > NEAR).then(|| {
            let piece = Some(arc(centre, r, p, q));
            (centre.far(corner), Joint { a: u, b: v, piece })
        })
    });
    found
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, joint)| joint)
}

fn flat(a: &Leg, b: &Leg, (u, v): (Option<f64>, Option<f64>)) -> Option<Joint> {
    let (u, v) = (u?, v?);
    Some(Joint {
        a: u,
        b: v,
        piece: Some(Curve::Line(a.curve.at(u), b.curve.at(v))),
    })
}

fn slanted(a: &Leg, b: &Leg, along: f64, angle: f64) -> Option<Joint> {
    let u = a.at(along)?;
    let from = a.curve.at(u);
    let back = (a.curve.at(a.from) - from).unit();
    let side = back.cross(b.away()).signum();
    let ray = Curve::Line(from, from + back.turned(angle * side));
    let found = crossings(&ray, &b.curve).into_iter();
    let v = found
        .filter(|(t, _)| *t > 0.0)
        .filter_map(|(t, v)| Some((t, b.held(v)?)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, v)| v);
    flat(a, b, (Some(u), v))
}

impl Bend {
    fn scaled(self, by: f64) -> Self {
        match self {
            Self::Round(r) => Self::Round(r * by),
            Self::Cut(a, b) => Self::Cut(a * by, b * by),
            Self::Slant(a, angle) => Self::Slant(a * by, angle),
        }
    }

    const fn size(self) -> f64 {
        match self {
            Self::Round(r) => r,
            Self::Cut(a, _) | Self::Slant(a, _) => a,
        }
    }

    const fn word(self) -> &'static str {
        match self {
            Self::Round(_) => "round",
            Self::Cut(..) | Self::Slant(..) => "chamfer",
        }
    }

    fn tried(self, a: &Leg, b: &Leg) -> Option<Joint> {
        match self {
            Self::Round(r) => rounded(a, b, r),
            Self::Cut(one, two) => flat(a, b, (a.at(one), b.at(two))),
            Self::Slant(along, angle) => slanted(a, b, along, angle),
        }
    }

    pub(in crate::change) fn most(self, fits: &dyn Fn(Self) -> bool) -> Option<f64> {
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..40 {
            let middle = f64::midpoint(low, high);
            if fits(self.scaled(middle)) {
                low = middle;
            } else {
                high = middle;
            }
        }
        let most = ((low * self.size() + 1e-6) * 1000.0).floor() / 1000.0;
        (most > 0.0).then_some(most)
    }

    pub(in crate::change) fn wrong(self, fits: &dyn Fn(Self) -> bool) -> String {
        let (word, size) = (self.word(), self.size());
        self.most(fits).map_or_else(
            || format!("no {word} fits in this corner"),
            |most| format!("a {word} of {size} mm does not fit; up to {most} mm does"),
        )
    }

    pub(in crate::change) fn join(self, a: &Leg, b: &Leg) -> Result<Joint, String> {
        self.tried(a, b)
            .ok_or_else(|| self.wrong(&|own| own.tried(a, b).is_some()))
    }
}

fn smooth(a: &Curve, b: &Curve) -> bool {
    let (p, q) = (a.way(1.0), b.way(0.0));
    p.cross(q).abs() < 1e-6 && p.dot(q) > 0.0
}

impl Path {
    fn bent(&self, at: usize, bend: Bend) -> Option<Self> {
        let next = (at + 1) % self.parts.len();
        let (a, b) = (self.parts.get(at)?, self.parts.get(next)?);
        let leg = |curve: Curve, from: f64, to: f64| Leg { curve, from, to };
        let joint = bend.tried(&leg(a.curve, 1.0, 0.0), &leg(b.curve, 0.0, 1.0))?;
        let mut out = self.clone();
        if let Some(part) = out.parts.get_mut(next) {
            *part = b.cut(joint.b, 1.0);
        }
        if let Some(part) = out.parts.get_mut(at) {
            *part = a.cut(0.0, joint.a);
        }
        if let Some(curve) = joint.piece {
            let wide = (a.wide.1, b.wide.0);
            out.parts.insert(at + 1, Part { curve, wide });
        }
        out.parts.retain(|part| part.curve.long() > NEAR);
        Some(out)
    }

    fn turned(&self, at: usize, bend: Bend) -> Result<Self, String> {
        self.bent(at, bend)
            .ok_or_else(|| bend.wrong(&|own| self.bent(at, own).is_some()))
    }

    fn opened(&self, at: usize) -> Option<Self> {
        let count = self.parts.len();
        let before = at
            .checked_sub(1)
            .or_else(|| self.closed.then_some(count - 1))?;
        let after = if at + 1 < count {
            at + 1
        } else {
            self.closed.then_some(0)?
        };
        let (one, own, two) = (
            self.parts.get(before)?,
            self.parts.get(at)?,
            self.parts.get(after)?,
        );
        let lines = matches!((one.curve, two.curve), (Curve::Line(..), Curve::Line(..)));
        let soft = smooth(&one.curve, &own.curve) && smooth(&own.curve, &two.curve);
        let flat = matches!(own.curve, Curve::Line(..));
        let (u, v) = crossings(&one.curve, &two.curve).first().copied()?;
        if !lines || before == after || flat || !soft || u < 1.0 || v > 0.0 {
            return None;
        }
        let mut out = self.clone();
        *out.parts.get_mut(before)? = one.cut(0.0, u);
        *out.parts.get_mut(after)? = two.cut(v, 1.0);
        out.parts.remove(at);
        Some(out)
    }

    pub(in crate::change) fn corner(&self, at: Spot, bend: Bend) -> Result<Self, String> {
        let stop = self.near(at);
        let arc = self.parts.get(stop.part).is_some_and(|part| {
            let curve = part.curve;
            matches!(curve, Curve::Round(_)) && self.spot(stop).far(at) < curve.long()
        });
        if let Some(open) = arc.then(|| self.opened(stop.part)).flatten() {
            let count = open.parts.len();
            let place = stop.part.checked_sub(1).unwrap_or(count - 1);
            return open.turned(place, bend);
        }
        let count = self.parts.len();
        let most = if self.closed { count } else { count - 1 };
        let gap = |part: &usize| {
            let own = self.parts.get(*part);
            own.map_or(f64::INFINITY, |own| own.curve.at(1.0).far(at))
        };
        let place = (0..most).min_by(|a, b| gap(a).total_cmp(&gap(b)));
        let place = place.ok_or("it has no corner")?;
        self.turned(place, bend)
    }

    pub(in crate::change) fn corners(&self, bend: Bend) -> Result<Self, String> {
        let (out, count) = self
            .eased(bend)
            .ok_or_else(|| bend.wrong(&|own| self.eased(own).is_some()))?;
        (count > 0)
            .then_some(out)
            .ok_or_else(|| "it has no corner".to_owned())
    }

    fn eased(&self, bend: Bend) -> Option<(Self, usize)> {
        let mut out = self.clone();
        let mut count = 0;
        let mut at = 0;
        let mut left = self.parts.len();
        if !self.closed {
            left = left.saturating_sub(1);
        }
        while left > 0 {
            left -= 1;
            let next = (at + 1) % out.parts.len();
            let (Some(a), Some(b)) = (out.parts.get(at), out.parts.get(next)) else {
                break;
            };
            if smooth(&a.curve, &b.curve) {
                at += 1;
                continue;
            }
            let was = out.parts.len();
            out = out.bent(at, bend)?;
            count += 1;
            at += 1 + out.parts.len().saturating_sub(was);
        }
        Some((out, count))
    }
}

pub(in crate::change) fn capped(a: &Curve, from: f64, b: &Curve) -> Option<(Curve, f64)> {
    let (Curve::Line(..), Curve::Line(..)) = (a, b) else {
        return None;
    };
    let start = a.at(from);
    let foot = b.foot(start);
    let end = b.at(foot);
    let out = a.way(from) * if from > 0.5 { 1.0 } else { -1.0 };
    let turn = if (end - start).cross(out) > 0.0 {
        -PI
    } else {
        PI
    };
    let centre = (start + end) * 0.5;
    let r = start.far(end) / 2.0;
    let piece = Round::circle(centre, r, (start - centre).angle(), turn);
    (r > NEAR).then_some((Curve::Round(piece), foot))
}
