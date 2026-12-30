use std::f64::consts::TAU;

use arc_kernel::solid::{Body, Box3, Curve, Leaf, Pose, V3};

use super::super::elem::{P, Wedge, add, sorted, turn, unit};
use super::{Corner, Edge, End, Run, Track};

const EPS: f64 = 2e-4;
const LEAST: f64 = 2e-3;
const THIN: f64 = 0.03;
const AROUND: i32 = 144;
const HALVES: i32 = 40;
const SNAP: f64 = 0.1;
const FAR: f64 = 2.0;

impl Edge {
    pub(in crate::place::blend) const fn k(&self) -> P {
        match self.track {
            Track::Line { .. } => (0.0, 0.0),
            Track::Ring { r, .. } => (0.0, r),
        }
    }

    fn radial(&self, t: f64) -> V3 {
        match self.track {
            Track::Line { .. } => self.side,
            Track::Ring { axis, .. } => {
                let (sin, cos) = t.sin_cos();
                self.side * cos + axis.cross(self.side) * sin
            }
        }
    }

    pub(in crate::place::blend) fn way(&self, t: f64, q: P) -> V3 {
        match self.track {
            Track::Line { way, .. } => self.side * q.0 + way.cross(self.side) * q.1,
            Track::Ring { axis, .. } => axis * q.0 + self.radial(t) * q.1,
        }
    }

    pub(in crate::place::blend) fn point(&self, t: f64, q: P) -> V3 {
        match self.track {
            Track::Line { at, way } => at + way * t + self.way(t, q),
            Track::Ring { at, .. } => at + self.way(t, q),
        }
    }

    pub(in crate::place::blend) fn spot(&self, t: f64) -> V3 {
        self.point(t, self.k())
    }

    pub(in crate::place::blend) fn tangent(&self, t: f64) -> V3 {
        match self.track {
            Track::Line { way, .. } => way,
            Track::Ring { axis, .. } => axis.cross(self.radial(t)),
        }
    }

    pub(in crate::place::blend) const fn long(&self, by: f64) -> f64 {
        match self.track {
            Track::Line { .. } => by,
            Track::Ring { r, .. } => by / r,
        }
    }

    pub(in crate::place::blend) fn pose(&self, t: f64) -> Pose {
        match self.track {
            Track::Line { at, way } => Pose::new(at + way * t, way, self.side),
            Track::Ring { at, axis, .. } => Pose::new(at, axis, self.radial(t)),
        }
    }

    pub(in crate::place::blend) fn corner(&self, solid: &Body, t: f64) -> Option<Corner> {
        let k = self.k();
        let rays = sorted(self.a.way(k), self.b.way(k));
        let next = rays.iter().cycle().skip(1);
        let mut held = Vec::new();
        for ((from, first), (to, _)) in rays.iter().zip(next) {
            let start = turn(*from);
            let wide = (turn(*to) - start).rem_euclid(TAU);
            if wide < THIN {
                return None;
            }
            let at = |part: f64| {
                let (sin, cos) = wide.mul_add(part, start).sin_cos();
                (cos, sin)
            };
            let inside = |part: f64| solid.contains(self.point(t, add(k, at(part), EPS)));
            let found = inside(0.5);
            if inside(0.12) != found || inside(0.88) != found {
                return None;
            }
            held.push((found, (*from, *to, at(0.5), *first)));
        }
        let count = held.iter().filter(|(found, _)| *found).count();
        let hollow = match count {
            1 => false,
            3 => true,
            _ => return None,
        };
        let (_, (from, to, into, first)) = *held.iter().find(|(found, _)| *found != hollow)?;
        let toward = if first == 0 { (from, to) } else { (to, from) };
        Some(Corner {
            wedge: Wedge {
                k,
                a: self.a,
                b: self.b,
                toward,
                into,
            },
            hollow,
        })
    }

    pub(in crate::place::blend) fn beside(&self, leaf: &Leaf, t: f64) -> bool {
        let spots = (0..12).map(|step| {
            let (sin, cos) = (f64::from(step) + 0.31).mul_add(TAU / 12.0, 0.0).sin_cos();
            leaf.contains(self.point(t, add(self.k(), (cos, sin), EPS)))
        });
        let found = spots.filter(|inside| *inside).count();
        (1..12).contains(&found)
    }

    fn reach(&self, (one, two): (&Box3, &Box3)) -> Option<(f64, f64)> {
        let common = one.overlap(two, 1e-6)?;
        match self.track {
            Track::Line { at, way } => {
                let (mut near, mut far) = (f64::NEG_INFINITY, f64::INFINITY);
                for axis in [V3::X, V3::Y, V3::Z] {
                    let (from, rate) = (at.dot(axis), way.dot(axis));
                    let (low, high) = (common.low.dot(axis), common.high.dot(axis));
                    if rate.abs() < 1e-9 {
                        if from < low || from > high {
                            return None;
                        }
                        continue;
                    }
                    let (a, b) = ((low - from) / rate, (high - from) / rate);
                    near = near.max(a.min(b));
                    far = far.min(a.max(b));
                }
                (far - near > LEAST).then_some((near, far))
            }
            Track::Ring { at, r, axis } => {
                let wide = |way: V3| r * way.dot(axis).mul_add(-way.dot(axis), 1.0).max(0.0).sqrt();
                let half = V3::new(wide(V3::X), wide(V3::Y), wide(V3::Z));
                let own = Box3 {
                    low: at - half,
                    high: at + half,
                };
                (own.meets(one, 1e-6) && own.meets(two, 1e-6)).then_some((0.0, TAU))
            }
        }
    }

    fn stops(&self, solid: &Body, pair: (&Leaf, &Leaf), (low, high): (f64, f64)) -> Vec<f64> {
        let Track::Line { way, .. } = self.track else {
            return Vec::new();
        };
        let k = self.k();
        let rays = sorted(self.a.way(k), self.b.way(k));
        let next = rays.iter().cycle().skip(1);
        let mut out = vec![low, high];
        let alone = [pair.0, pair.1].map(|leaf| Body {
            path: String::new(),
            leaves: vec![leaf.clone().solid()],
        });
        for (from, to) in rays.iter().zip(next) {
            let middle = unit(add(unit(from.0), unit(to.0), 1.0));
            let at = self.point(0.0, add(k, middle, EPS));
            for body in alone.iter().chain([solid]) {
                let spans = body.spans(at, way).into_iter();
                out.extend(spans.flat_map(|(a, b)| [a, b]));
            }
        }
        out.retain(|t| (low..=high).contains(t));
        out.sort_by(f64::total_cmp);
        out.dedup_by(|b, a| *b - *a < LEAST);
        out
    }

    fn spot_of(&self, p: V3) -> Option<f64> {
        let (t, on) = match self.track {
            Track::Line { at, way } => {
                let t = (p - at).dot(way);
                (t, at + way * t)
            }
            Track::Ring { at, axis, r } => {
                let out = p - at;
                let t = out.dot(axis.cross(self.side)).atan2(out.dot(self.side));
                (t, at + self.radial(t) * r)
            }
        };
        ((on - p).size() < 1e-6).then_some(t)
    }

    fn slack(&self, curve: &Curve, t: f64) -> [f64; 2] {
        let Curve::Arc { u, v, sweep, .. } = curve else {
            return [SNAP; 2];
        };
        let (sin, cos) = sweep.sin_cos();
        let over = 1.5 * (2.0 * u.size() * EPS).sqrt();
        [*v, *v * cos - *u * sin].map(|way| {
            let along = way.unit().dot(self.tangent(t)).abs() > 1.0 - 1e-6;
            if along { SNAP.max(over).min(FAR) } else { SNAP }
        })
    }

    fn snapped(&self, solid: &Body, t: f64) -> f64 {
        let p = self.spot(t);
        let near = solid.leaves.iter();
        let near = near.filter(|leaf| leaf.bounds.holds(p, FAR));
        let ends = near.flat_map(|leaf| {
            let curves = leaf.edges().into_iter();
            curves.flat_map(|curve| {
                let (a, b) = (curve.at(0.0), curve.at(1.0));
                let way = (b - a).unit();
                let cross = matches!(curve, Curve::Line { .. })
                    && way.dot(self.tangent(t)).abs() < 1.0 - 1e-6;
                let foot = a + way * (p - a).dot(way);
                let [first, last] = self.slack(&curve, t);
                [(a, first), (b, last), (if cross { foot } else { a }, SNAP)]
            })
        });
        let gap = |q: &V3| (*q - p).size();
        let best = ends
            .filter(|(q, slack)| gap(q) < *slack && self.spot_of(*q).is_some())
            .map(|(q, _)| q)
            .min_by(|a, b| gap(a).total_cmp(&gap(b)));
        let Some(found) = best.and_then(|q| self.spot_of(q)) else {
            return t;
        };
        match self.track {
            Track::Line { .. } => found,
            Track::Ring { .. } => found + ((t - found) / TAU).round() * TAU,
        }
    }

    pub(in crate::place::blend) fn runs(&self, solid: &Body, pair: (&Leaf, &Leaf)) -> Vec<Run> {
        let mut out = self.found(solid, pair);
        for run in out.iter_mut().filter(|run| !run.full) {
            run.from = self.snapped(solid, run.from);
            run.to = self.snapped(solid, run.to);
        }
        out.retain(|run| run.length() > LEAST);
        out
    }

    fn found(&self, solid: &Body, pair: (&Leaf, &Leaf)) -> Vec<Run> {
        let Some((low, high)) = self.reach((&pair.0.bounds, &pair.1.bounds)) else {
            return Vec::new();
        };
        let state = |t: f64| {
            self.corner(solid, t)
                .filter(|_| self.beside(pair.0, t) && self.beside(pair.1, t))
        };
        let run = |corner: Corner, from: f64, to: f64, full: bool| Run {
            edge: *self,
            corner,
            from,
            to,
            full,
        };
        let mut out: Vec<Run> = Vec::new();
        if let Track::Line { .. } = self.track {
            for pair in self.stops(solid, pair, (low, high)).windows(2) {
                let [from, to] = *pair else { continue };
                let Some(corner) = state(f64::midpoint(from, to)) else {
                    continue;
                };
                match out.last_mut() {
                    Some(last) if last.to >= from && alike(&last.corner, &corner) => last.to = to,
                    _ => out.push(run(corner, from, to, false)),
                }
            }
            return out;
        }
        let step = TAU / f64::from(AROUND);
        let spots: Vec<(f64, Option<Corner>)> = (0..AROUND)
            .map(|index| (f64::from(index) + 0.37) * step)
            .map(|t| (t, state(t)))
            .collect();
        let same = |a: &Option<Corner>, b: &Option<Corner>| match (a, b) {
            (Some(a), Some(b)) => alike(a, b),
            (None, None) => true,
            _ => false,
        };
        let changes: Vec<usize> = (0..spots.len())
            .filter(|index| {
                let next = spots.get((index + 1) % spots.len());
                let own = spots.get(*index);
                !own.zip(next).is_some_and(|(a, b)| same(&a.1, &b.1))
            })
            .collect();
        if changes.is_empty() {
            let corner = spots.first().and_then(|(_, corner)| *corner);
            return corner
                .map(|corner| run(corner, 0.0, TAU, true))
                .into_iter()
                .collect();
        }
        let edges: Vec<(f64, Option<Corner>)> = changes
            .iter()
            .filter_map(|index| {
                let (from, own) = spots.get(*index)?;
                let (_, next) = spots.get((index + 1) % spots.len())?;
                let (mut low, mut high) = (*from, from + step);
                for _ in 0..HALVES {
                    let middle = f64::midpoint(low, high);
                    if same(&state(middle), own) {
                        low = middle;
                    } else {
                        high = middle;
                    }
                }
                Some((f64::midpoint(low, high), *next))
            })
            .collect();
        for (index, (from, corner)) in edges.iter().enumerate() {
            let (Some(corner), Some((to, _))) = (corner, edges.get((index + 1) % edges.len()))
            else {
                continue;
            };
            let to = if *to > *from { *to } else { *to + TAU };
            if to - from > self.long(LEAST) {
                out.push(run(*corner, *from, to, false));
            }
        }
        out
    }
}

fn alike(a: &Corner, b: &Corner) -> bool {
    a.hollow == b.hollow
        && a.wedge
            .into
            .0
            .mul_add(b.wedge.into.0, a.wedge.into.1 * b.wedge.into.1)
            > 0.999
}

impl Run {
    pub(in crate::place::blend) fn middle(&self) -> f64 {
        f64::midpoint(self.from, self.to)
    }

    pub(in crate::place::blend) fn length(&self) -> f64 {
        (self.to - self.from) / self.edge.long(1.0)
    }

    pub(in crate::place::blend) fn same(&self, other: &Self) -> bool {
        let p = self.edge.spot(self.middle());
        let q = other.edge.spot(other.middle());
        let tangent = self.edge.tangent(self.middle());
        (p - q).size() < 1e-3 && tangent.dot(other.edge.tangent(other.middle())).abs() > 1.0 - 1e-6
    }

    pub(in crate::place::blend) fn end(&self, end: End) -> (f64, f64) {
        match end {
            End::Last => (self.to, 1.0),
            End::First => (self.from, -1.0),
        }
    }

    pub(in crate::place::blend) fn tip(&self, end: End) -> (V3, V3) {
        let (t, sign) = self.end(end);
        (self.edge.spot(t), self.edge.tangent(t) * sign)
    }
}
