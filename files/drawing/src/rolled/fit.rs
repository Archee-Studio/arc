use arc_geom::Point;

use super::flat::Flat;
use super::mate::{Axis, Edge, Lie};
use super::near;

const SHARE: f64 = 0.2;
pub(super) const ALONG: f64 = 0.6;
const OVER: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Ring {
    pub(super) inner: f64,
    pub(super) outer: f64,
    pub(super) half: f64,
    pub(super) grooved: bool,
}

impl Ring {
    pub(super) const fn size(&self) -> [f64; 3] {
        [2.0 * self.inner, 2.0 * self.outer, 2.0 * self.half]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    pub(super) at: Point,
    out: Point,
    half: f64,
    radius: f64,
}

#[derive(Clone, Copy)]
struct Run {
    level: f64,
    low: f64,
    high: f64,
}

fn at_level(runs: &[Run], level: f64) -> Vec<Run> {
    let held = runs.iter().filter(|own| near(own.level, level));
    held.copied().collect()
}

fn covered(runs: &[Run], spots: &[f64]) -> bool {
    let held = |spot: &f64| runs.iter().any(|own| own.low <= *spot && *spot <= own.high);
    spots.iter().all(held)
}

fn levels(runs: &[Run], from: f64, to: f64) -> Vec<f64> {
    let mut out: Vec<f64> = runs
        .iter()
        .map(|own| own.level)
        .filter(|level| (from..=to).contains(level))
        .collect();
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| near(*a, *b));
    out
}

impl Frame {
    pub(super) fn between(a: Point, b: Point, radius: f64) -> Self {
        let gap = (b.x - a.x).hypot(b.y - a.y);
        Self {
            at: Point::new(f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y)),
            out: Point::new((b.x - a.x) / gap, (b.y - a.y) / gap),
            half: gap / 2.0,
            radius,
        }
    }

    pub(super) fn reach(&self) -> [f64; 4] {
        let far = 3.0 * self.half;
        [
            self.at.x - far,
            self.at.y - far,
            self.at.x + far,
            self.at.y + far,
        ]
    }

    pub(super) fn flanks(&self) -> [[f64; 4]; 2] {
        [-1.0, 1.0].map(|side| {
            let spot = |far: f64| {
                let u = side * far;
                [
                    u.mul_add(self.out.x, self.at.x),
                    u.mul_add(self.out.y, self.at.y),
                ]
            };
            let ([ax, ay], [bx, by]) = (spot(self.half + self.radius), spot(2.0 * self.half));
            [
                ax.min(bx) - super::CLOSE,
                ay.min(by) - super::CLOSE,
                ax.max(bx) + super::CLOSE,
                ay.max(by) + super::CLOSE,
            ]
        })
    }

    pub(super) fn walls(&self, own: &Flat) -> bool {
        own.ends().is_some_and(|(a, b)| {
            let ((au, av), (bu, bv)) = (self.local(a), self.local(b));
            near(au, bu) && av.min(bv) <= 0.0 && av.max(bv) >= 0.0
        })
    }

    pub(super) fn area(&self, ring: &Ring) -> [f64; 4] {
        let wide = ring
            .outer
            .mul_add(self.out.x.abs(), ring.half * self.out.y.abs());
        let high = ring
            .outer
            .mul_add(self.out.y.abs(), ring.half * self.out.x.abs());
        [
            self.at.x - wide,
            self.at.y - high,
            self.at.x + wide,
            self.at.y + high,
        ]
    }

    pub(super) fn edges(&self, ring: &Ring) -> Vec<Edge> {
        let spot = |u: f64, v: f64| {
            [
                u.mul_add(self.out.x, self.at.x) - v * self.out.y,
                u.mul_add(self.out.y, self.at.y) + v * self.out.x,
            ]
        };
        let half = |side: f64| {
            let (inner, outer) = (ring.inner * side, ring.outer * side);
            let corners = [
                spot(inner, -ring.half),
                spot(outer, -ring.half),
                spot(outer, ring.half),
                spot(inner, ring.half),
            ];
            let [a, b, c, d] = corners;
            [[a, b], [b, c], [c, d], [d, a]]
        };
        [half(-1.0), half(1.0)].concat()
    }

    pub(super) fn axis(&self) -> Option<Axis> {
        if self.out.y.abs() <= 1e-3 {
            Some(Axis {
                lies: Lie::Upright,
                at: self.at.x,
            })
        } else if self.out.x.abs() <= 1e-3 {
            Some(Axis {
                lies: Lie::Level,
                at: self.at.y,
            })
        } else {
            None
        }
    }

    fn local(&self, p: Point) -> (f64, f64) {
        let (x, y) = (p.x - self.at.x, p.y - self.at.y);
        (
            x.mul_add(self.out.x, y * self.out.y),
            y.mul_add(self.out.x, -(x * self.out.y)),
        )
    }

    fn runs(&self, all: &[&Flat]) -> (Vec<Run>, Vec<Run>) {
        let (mut along, mut across) = (Vec::new(), Vec::new());
        for (a, b) in all.iter().filter_map(|own| own.ends()) {
            let ((au, av), (bu, bv)) = (self.local(a), self.local(b));
            if near(au, bu) && !near(av, bv) {
                along.push(Run {
                    level: f64::midpoint(au, bu),
                    low: av.min(bv),
                    high: av.max(bv),
                });
            } else if near(av, bv) && !near(au, bu) {
                across.push(Run {
                    level: f64::midpoint(av, bv),
                    low: au.min(bu),
                    high: au.max(bu),
                });
            }
        }
        (along, across)
    }

    fn grooved(&self, along: &[Run], inner: f64, outer: f64) -> bool {
        let touches = |side: f64, from: f64, to: f64| {
            along.iter().any(|own| {
                let level = own.level * side;
                level > from
                    && level < to
                    && !near(level, from)
                    && !near(level, to)
                    && !near(level, self.half)
                    && [own.low, own.high].iter().any(|end| {
                        let gap = (level - self.half).hypot(*end);
                        (gap - self.radius).abs() <= self.radius * 0.02
                    })
            })
        };
        [-1.0, 1.0]
            .into_iter()
            .all(|side| touches(side, inner, self.half) && touches(side, self.half, outer))
    }

    pub(super) fn rings(&self, all: &[&Flat]) -> Vec<Ring> {
        let (along, across) = self.runs(all);
        let mut out = Vec::new();
        let sides: Vec<(f64, [Vec<Run>; 2])> = levels(&across, self.radius, 2.0 * self.half)
            .into_iter()
            .map(|half| (half, [-half, half].map(|level| at_level(&across, level))))
            .filter(|(_, sides)| sides.iter().all(|own| !own.is_empty()))
            .collect();
        for outer in levels(&along, self.half + self.radius, 2.0 * self.half) {
            let inner = 2.0f64.mul_add(self.half, -outer);
            if inner <= 0.0 {
                continue;
            }
            let rims = [-outer, -inner, inner, outer].map(|level| at_level(&along, level));
            if rims.iter().any(Vec::is_empty) {
                continue;
            }
            let wall = (outer - inner) * SHARE;
            let spots = [inner + wall, outer - wall];
            for (half, sides) in sides.iter().filter(|(half, _)| *half <= outer) {
                let half = *half;
                let faced = sides
                    .iter()
                    .all(|own| covered(own, &spots) && covered(own, &spots.map(|spot| -spot)));
                let ends = [-half * ALONG, 0.0, half * ALONG];
                if faced && rims.iter().all(|own| covered(own, &ends)) {
                    out.push(Ring {
                        inner,
                        outer,
                        half,
                        grooved: self.grooved(&along, inner, outer),
                    });
                }
            }
        }
        out
    }

    pub(super) fn holds(&self, ring: &Ring, spot: [f64; 2]) -> bool {
        let (u, v) = self.local(Point::new(spot[0], spot[1]));
        (ring.inner..=ring.outer).contains(&u.abs()) && v.abs() <= ring.half
    }

    fn all(&self, own: &Flat, test: impl Fn(f64, f64) -> bool) -> bool {
        own.points.iter().all(|p| {
            let (u, v) = self.local(*p);
            test(u, v)
        })
    }

    pub(super) fn about(&self, ring: &Ring, own: &Flat) -> bool {
        let over = ring.outer * OVER;
        self.all(own, |u, v| {
            u.abs() <= ring.outer + over && v.abs() <= ring.half + over
        })
    }

    fn on_edge(&self, ring: &Ring, own: &Flat) -> bool {
        let edge = |side: f64| self.all(own, |_, v| near(v, side * ring.half));
        let wall = |level: f64| self.all(own, |u, _| near(u.abs(), level));
        edge(1.0) || edge(-1.0) || wall(ring.inner) || wall(ring.outer)
    }

    fn walled(&self, ring: &Ring, own: &Flat) -> bool {
        let slack = super::CLOSE;
        let side = |sign: f64| {
            self.all(own, |u, v| {
                (ring.inner - slack..=ring.outer + slack).contains(&(u * sign))
                    && v.abs() <= ring.half + slack
            })
        };
        side(1.0) || side(-1.0)
    }

    pub(super) fn within(&self, ring: &Ring, own: &Flat) -> bool {
        self.walled(ring, own) && !self.on_edge(ring, own)
    }

    pub(super) fn outline(&self, ring: &Ring, own: &Flat) -> bool {
        let slack = super::CLOSE;
        let whole = self.all(own, |u, v| {
            u.abs() <= ring.outer + slack && v.abs() <= ring.half + slack
        });
        let core = self.all(own, |u, _| u.abs() < ring.inner - slack);
        let across = own.ends().is_some_and(|(a, b)| {
            let (a, b) = (self.local(a).0, self.local(b).0);
            let middle = a.min(b) <= slack && a.max(b) >= -slack;
            middle && a.abs().max(b.abs()) <= ring.inner + slack
        });
        whole && !core && !across
    }
}
