use std::f64::consts::TAU;
use std::ops::{Add, Mul, Sub};

pub(in crate::change) const NEAR: f64 = 1e-7;
const FINE: u32 = 720;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::change) struct Spot {
    pub(in crate::change) x: f64,
    pub(in crate::change) y: f64,
}

impl Add for Spot {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl Sub for Spot {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

impl Mul<f64> for Spot {
    type Output = Self;
    fn mul(self, by: f64) -> Self {
        Self::new(self.x * by, self.y * by)
    }
}

impl Spot {
    pub(in crate::change) const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub(in crate::change) fn dot(self, other: Self) -> f64 {
        self.x.mul_add(other.x, self.y * other.y)
    }

    pub(in crate::change) fn cross(self, other: Self) -> f64 {
        self.x.mul_add(other.y, -(self.y * other.x))
    }

    pub(in crate::change) fn long(self) -> f64 {
        self.x.hypot(self.y)
    }

    pub(in crate::change) fn far(self, other: Self) -> f64 {
        (self - other).long()
    }

    pub(in crate::change) fn left(self) -> Self {
        Self::new(-self.y, self.x)
    }

    pub(in crate::change) fn unit(self) -> Self {
        let long = self.long();
        if long > 0.0 {
            self * (1.0 / long)
        } else {
            self
        }
    }

    pub(in crate::change) fn turned(self, angle: f64) -> Self {
        let (sin, cos) = angle.sin_cos();
        self * cos + self.left() * sin
    }

    pub(in crate::change) fn angle(self) -> f64 {
        self.y.atan2(self.x)
    }
}

#[derive(Clone, Copy, Debug)]
pub(in crate::change) struct Round {
    pub(in crate::change) at: Spot,
    pub(in crate::change) major: Spot,
    pub(in crate::change) minor: Spot,
    pub(in crate::change) from: f64,
    pub(in crate::change) sweep: f64,
}

impl Round {
    pub(in crate::change) fn circle(at: Spot, r: f64, from: f64, sweep: f64) -> Self {
        Self {
            at,
            major: Spot::new(r, 0.0),
            minor: Spot::new(0.0, r),
            from,
            sweep,
        }
    }

    pub(in crate::change) fn radius(&self) -> Option<f64> {
        let (a, b) = (self.major.long(), self.minor.long());
        if !a.is_finite() || !b.is_finite() || a <= NEAR {
            return None;
        }
        let even = (a - b).abs() <= 1e-9 * a && self.major.dot(self.minor).abs() <= 1e-9 * a * a;
        even.then_some(a)
    }

    pub(in crate::change) fn full(&self) -> bool {
        self.sweep.abs() > TAU - 1e-9
    }

    fn on(&self, angle: f64) -> Spot {
        let (sin, cos) = angle.sin_cos();
        self.at + self.major * cos + self.minor * sin
    }

    fn inside(&self, way: Spot) -> Spot {
        let whole = self.major.cross(self.minor);
        Spot::new(way.cross(self.minor) / whole, self.major.cross(way) / whole)
    }

    fn share(&self, angle: f64) -> f64 {
        let lap = TAU / self.sweep.abs();
        let u = ((angle - self.from) / self.sweep).rem_euclid(lap);
        if u > 1.0 && u - 1.0 > lap - u || lap - u < 1e-12 {
            u - lap
        } else {
            u
        }
    }

    fn nearest(&self, to: Spot) -> f64 {
        let local = self.inside(to - self.at);
        if self.radius().is_some() {
            return local.angle();
        }
        let gap = |angle: f64| self.on(angle).far(to);
        let step = TAU / 90.0;
        let start = (0..90_u32)
            .map(|at| f64::from(at) * step)
            .min_by(|a, b| gap(*a).total_cmp(&gap(*b)))
            .unwrap_or(0.0);
        let slope = |angle: f64| {
            let way = self.minor * angle.cos() - self.major * angle.sin();
            (self.on(angle) - to).dot(way)
        };
        halved(start - step, start + step, &slope).unwrap_or(start)
    }
}

pub(in crate::change) fn halved(from: f64, to: f64, of: &dyn Fn(f64) -> f64) -> Option<f64> {
    let (mut low, mut high) = (from, to);
    let first = of(low);
    if first * of(high) > 0.0 {
        return None;
    }
    for _ in 0..80 {
        let middle = low.midpoint(high);
        if first * of(middle) > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some(low.midpoint(high))
}

#[derive(Clone, Copy, Debug)]
pub(in crate::change) enum Curve {
    Line(Spot, Spot),
    Round(Round),
}

impl Curve {
    pub(in crate::change) fn at(&self, u: f64) -> Spot {
        match self {
            Self::Line(a, b) => *a * (1.0 - u) + *b * u,
            Self::Round(own) => own.on(own.sweep.mul_add(u, own.from)),
        }
    }

    pub(in crate::change) fn way(&self, u: f64) -> Spot {
        match self {
            Self::Line(a, b) => (*b - *a).unit(),
            Self::Round(own) => {
                let (sin, cos) = own.sweep.mul_add(u, own.from).sin_cos();
                ((own.minor * cos - own.major * sin) * own.sweep.signum()).unit()
            }
        }
    }

    pub(in crate::change) fn part(&self, from: f64, to: f64) -> Self {
        match self {
            Self::Line(..) => Self::Line(self.at(from), self.at(to)),
            Self::Round(own) => Self::Round(Round {
                from: own.sweep.mul_add(from, own.from),
                sweep: own.sweep * (to - from),
                ..*own
            }),
        }
    }

    pub(in crate::change) fn plain(&self) -> bool {
        match self {
            Self::Line(..) => true,
            Self::Round(own) => own.radius().is_some(),
        }
    }

    pub(in crate::change) fn lap(&self) -> Option<f64> {
        match self {
            Self::Line(..) => None,
            Self::Round(own) => Some(TAU / own.sweep.abs()),
        }
    }

    pub(in crate::change) fn full(&self) -> bool {
        matches!(self, Self::Round(own) if own.full())
    }

    pub(in crate::change) fn shares(&self, u: f64) -> Vec<f64> {
        self.lap()
            .map_or_else(|| vec![u], |lap| vec![u, u - lap, u + lap])
    }

    pub(in crate::change) fn foot(&self, to: Spot) -> f64 {
        match self {
            Self::Line(a, b) => {
                let way = *b - *a;
                (to - *a).dot(way) / way.dot(way)
            }
            Self::Round(own) => own.share(own.nearest(to)),
        }
    }

    pub(in crate::change) fn gap(&self, to: Spot) -> f64 {
        self.at(self.foot(to)).far(to)
    }

    pub(in crate::change) fn near(&self, to: Spot) -> f64 {
        let foot = self.shares(self.foot(to)).into_iter();
        let all = foot.filter(|u| (0.0..=1.0).contains(u)).chain([0.0, 1.0]);
        all.min_by(|a, b| self.at(*a).far(to).total_cmp(&self.at(*b).far(to)))
            .unwrap_or(0.0)
    }

    fn run(&self, to: f64) -> f64 {
        match self {
            Self::Line(a, b) => a.far(*b) * to,
            Self::Round(own) => {
                let sweep = own.sweep.abs() * to;
                own.radius().map_or_else(
                    || {
                        let pace = |u: f64| {
                            let (sin, cos) = own.sweep.mul_add(u, own.from).sin_cos();
                            (own.minor * cos - own.major * sin).long()
                        };
                        let half = to / 400.0;
                        let sum: f64 = (0..200_u32)
                            .map(|at| {
                                let a = 2.0 * f64::from(at) * half;
                                let middle = pace(a + half);
                                4.0f64.mul_add(middle, pace(a) + pace(2.0f64.mul_add(half, a)))
                            })
                            .sum();
                        sum * sweep / 1200.0
                    },
                    |r| r * sweep,
                )
            }
        }
    }

    pub(in crate::change) fn long(&self) -> f64 {
        self.run(1.0)
    }

    pub(in crate::change) fn walk(&self, u: f64, by: f64) -> f64 {
        let whole = self.long();
        if whole <= 0.0 {
            return u;
        }
        if self.plain() {
            return u + by / whole;
        }
        let wanted = self.run(u) + by;
        halved(0.0, 1.0, &|to| self.run(to) - wanted).unwrap_or(if by > 0.0 { 1.0 } else { 0.0 })
    }

    pub(in crate::change) fn beside(&self, by: f64) -> Option<Self> {
        match self {
            Self::Line(a, b) => {
                let side = (*b - *a).unit().left() * by;
                Some(Self::Line(*a + side, *b + side))
            }
            Self::Round(own) => {
                let r = own.radius()?;
                let turn = own.sweep.signum() * own.major.cross(own.minor).signum();
                let grown = (r - by * turn) / r;
                (grown * r > NEAR).then(|| {
                    Self::Round(Round {
                        major: own.major * grown,
                        minor: own.minor * grown,
                        ..*own
                    })
                })
            }
        }
    }
}

fn straight(a: Spot, way: Spot, b: &Round) -> Vec<(f64, f64)> {
    let (p, q) = (b.inside(a - b.at), b.inside(way));
    let whole = q.dot(q);
    if whole <= 0.0 {
        return Vec::new();
    }
    let middle = -p.dot(q) / whole;
    let left = 1.0 - (p + q * middle).dot(p + q * middle);
    if left < -1e-9 {
        return Vec::new();
    }
    let half = if left < 1e-12 {
        0.0
    } else {
        (left / whole).sqrt()
    };
    let mut out = vec![middle - half];
    if half > 0.0 {
        out.push(middle + half);
    }
    out.into_iter()
        .map(|u| (u, b.share((p + q * u).angle())))
        .collect()
}

fn circles(a: &Round, b: &Round, (r, s): (f64, f64)) -> Vec<(f64, f64)> {
    let way = b.at - a.at;
    let far = way.long();
    if !r.is_finite() || !s.is_finite() || r <= NEAR || s <= NEAR || far <= NEAR {
        return Vec::new();
    }
    let along = (s.mul_add(-s, r.mul_add(r, far * far))) / (2.0 * far);
    let left = (along / r).mul_add(-(along / r), 1.0);
    if left < -1e-9 {
        return Vec::new();
    }
    let high = if left < 1e-12 { 0.0 } else { left.sqrt() * r };
    let foot = a.at + way.unit() * along;
    let side = way.unit().left() * high;
    let mut spots = vec![foot + side];
    if high > 0.0 {
        spots.push(foot - side);
    }
    let on = |own: &Round, spot: Spot| own.share(own.inside(spot - own.at).angle());
    spots
        .into_iter()
        .map(|spot| (on(a, spot), on(b, spot)))
        .collect()
}

fn ovals(a: &Round, b: &Round) -> Vec<(f64, f64)> {
    let off = |angle: f64| {
        let local = a.inside(b.on(angle) - a.at);
        local.dot(local) - 1.0
    };
    let step = TAU / f64::from(FINE);
    let mut found: Vec<f64> = Vec::new();
    for at in 0..FINE {
        let here = f64::from(at) * step;
        let (was, now, next) = (off(here - step), off(here), off(here + step));
        if now * next <= 0.0 {
            found.extend(halved(here, here + step, &off));
        } else if was * now > 0.0 && now.abs() <= was.abs() && now.abs() <= next.abs() {
            let slope = |angle: f64| off(angle + 1e-6) - off(angle - 1e-6);
            let lowest = halved(here - step, here + step, &slope);
            found.extend(lowest.filter(|angle| off(*angle).abs() < 1e-9));
        }
    }
    found.sort_by(f64::total_cmp);
    found.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
    if found.len() > 1
        && let (Some(first), Some(last)) = (found.first(), found.last())
        && first + TAU - last < 1e-7
    {
        found.pop();
    }
    found
        .into_iter()
        .map(|angle| {
            let local = a.inside(b.on(angle) - a.at);
            (a.share(local.angle()), b.share(angle))
        })
        .collect()
}

pub(in crate::change) fn crossings(a: &Curve, b: &Curve) -> Vec<(f64, f64)> {
    match (a, b) {
        (Curve::Line(a0, a1), Curve::Line(b0, b1)) => {
            let (d, e, gap) = (*a1 - *a0, *b1 - *b0, *b0 - *a0);
            let whole = d.cross(e);
            if whole.abs() <= 1e-10 * d.long() * e.long() {
                return Vec::new();
            }
            vec![(gap.cross(e) / whole, gap.cross(d) / whole)]
        }
        (Curve::Line(from, to), Curve::Round(own)) => straight(*from, *to - *from, own),
        (Curve::Round(own), Curve::Line(from, to)) => straight(*from, *to - *from, own)
            .into_iter()
            .map(|(u, v)| (v, u))
            .collect(),
        (Curve::Round(a), Curve::Round(b)) => match (a.radius(), b.radius()) {
            (Some(r), Some(s)) => circles(a, b, (r, s)),
            _ => ovals(a, b),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_radius_circle_returns_no_radius_and_no_nan_crossings() {
        let zero = Round {
            at: Spot::new(0.0, 0.0),
            major: Spot::new(0.0, 0.0),
            minor: Spot::new(0.0, 0.0),
            from: 0.0,
            sweep: TAU,
        };
        let unit = Round {
            at: Spot::new(5.0, 0.0),
            major: Spot::new(5.0, 0.0),
            minor: Spot::new(0.0, 5.0),
            from: 0.0,
            sweep: TAU,
        };
        assert_eq!(zero.radius(), None);
        assert!(circles(&zero, &unit, (0.0, 5.0)).is_empty());
        assert!(circles(&unit, &zero, (5.0, 0.0)).is_empty());
    }
}
