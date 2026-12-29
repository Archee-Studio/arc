mod ring;

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use crate::solid::kind::FeatureKind;
pub(crate) use ring::{Ring, RingKind, batch};

pub type Point = (f64, f64);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    pub x: f64,
    pub y: f64,
    pub bulge: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outline {
    pub vertices: Vec<Vertex>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub a: Point,
    pub b: Point,
    pub bulge: f64,
    pub kind: FeatureKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub center: Point,
    pub radius: f64,
    pub from: f64,
    pub sweep: f64,
}

impl Edge {
    pub(crate) fn disc(&self) -> Option<(Point, f64)> {
        if self.bulge.abs() < 1e-9 {
            return None;
        }
        let (dx, dy) = (self.b.0 - self.a.0, self.b.1 - self.a.1);
        let lift = self.bulge.mul_add(-self.bulge, 1.0) / (4.0 * self.bulge);
        let center = (
            dy.mul_add(-lift, f64::midpoint(self.a.0, self.b.0)),
            dx.mul_add(lift, f64::midpoint(self.a.1, self.b.1)),
        );
        let dx = self.a.0 - center.0;
        let dy = self.a.1 - center.1;
        Some((center, dx.mul_add(dx, dy * dy).sqrt()))
    }

    pub(crate) fn flips(&self, disc: Option<(Point, f64)>, x: f64, y: f64) -> bool {
        let ((ax, ay), (bx, by)) = (self.a, self.b);
        let side = (bx - ax).mul_add(y - ay, -((by - ay) * (x - ax)));
        let side = if side.abs() > 0.0 {
            side
        } else if (by - ay).abs() > 0.0 {
            ay - by
        } else {
            bx - ax
        };
        let crossed = (ay > y) != (by > y) && (side > 0.0) == (by > ay);
        let bowed = (side < 0.0) == (self.bulge > 0.0)
            && disc.is_some_and(|(center, radius)| {
                let dx = x - center.0;
                let dy = y - center.1;
                dx.mul_add(dx, dy * dy) < radius * radius
            });
        crossed != bowed
    }

    fn area(&self) -> (Point, Point) {
        let mut low = (self.a.0.min(self.b.0), self.a.1.min(self.b.1));
        let mut high = (self.a.0.max(self.b.0), self.a.1.max(self.b.1));
        if let Some(round) = self.round() {
            for way in [(1.0, 0.0), (0.0, 1.0)] {
                for s in facing_round(round, way).into_iter().flatten() {
                    let (x, y) = self.at(s);
                    low = (low.0.min(x), low.1.min(y));
                    high = (high.0.max(x), high.1.max(y));
                }
            }
        }
        (low, high)
    }

    #[must_use]
    pub fn round(&self) -> Option<Round> {
        let (center, radius) = self.disc()?;
        Some(Round {
            center,
            radius,
            from: (self.a.1 - center.1).atan2(self.a.0 - center.0),
            sweep: 4.0 * self.bulge.atan(),
        })
    }

    #[must_use]
    pub fn at(&self, s: f64) -> Point {
        self.round().map_or_else(
            || {
                (
                    (self.b.0 - self.a.0).mul_add(s, self.a.0),
                    (self.b.1 - self.a.1).mul_add(s, self.a.1),
                )
            },
            |round| {
                let angle = round.sweep.mul_add(s, round.from);
                (
                    round.radius.mul_add(angle.cos(), round.center.0),
                    round.radius.mul_add(angle.sin(), round.center.1),
                )
            },
        )
    }

    #[must_use]
    pub fn normal(&self, s: f64) -> Point {
        let (x, y) = self
            .round()
            .map_or((self.b.1 - self.a.1, self.a.0 - self.b.0), |round| {
                let angle = round.sweep.mul_add(s, round.from);
                (angle.cos(), angle.sin())
            });
        let size = x.mul_add(x, y * y).sqrt();
        if size > 1e-15 {
            (x / size, y / size)
        } else {
            (0.0, 0.0)
        }
    }

    #[must_use]
    pub fn length(&self) -> f64 {
        self.round().map_or_else(
            || {
                let dx = self.b.0 - self.a.0;
                let dy = self.b.1 - self.a.1;
                dx.mul_add(dx, dy * dy).sqrt()
            },
            |round| round.radius * round.sweep.abs(),
        )
    }

    #[must_use]
    pub fn facing(&self, way: Point) -> Vec<f64> {
        self.round().map_or_else(Vec::new, |round| {
            facing_round(round, way).into_iter().flatten().collect()
        })
    }

    fn chords(&self, sag: f64, out: &mut Vec<(Point, Point)>) {
        let Some(round) = self.round() else {
            out.push((self.a, self.b));
            return;
        };
        if !sag.is_finite() || sag <= 0.0 || !round.radius.is_finite() || round.radius <= 0.0 {
            out.push((self.a, self.b));
            return;
        }
        let ratio = (sag / round.radius).min(0.5);
        let step = 2.0 * (1.0 - ratio).acos();
        if !step.is_finite() || step <= 0.0 {
            out.push((self.a, self.b));
            return;
        }
        let count = (round.sweep.abs() / step).ceil().max(1.0);
        let mut index = 0.0;
        let mut last = self.a;
        while index < count {
            index += 1.0;
            let next = self.at(index / count);
            out.push((last, next));
            last = next;
        }
    }
}

impl Outline {
    #[must_use]
    pub fn polygon(points: &[Point]) -> Self {
        Self {
            vertices: points
                .iter()
                .map(|(x, y)| Vertex {
                    x: *x,
                    y: *y,
                    bulge: 0.0,
                })
                .collect(),
        }
    }

    #[must_use]
    pub fn circle(x: f64, y: f64, radius: f64) -> Self {
        let vertex = |x| Vertex { x, y, bulge: 1.0 };
        Self {
            vertices: vec![vertex(x + radius), vertex(x - radius)],
        }
    }

    pub fn edges(&self) -> impl Iterator<Item = Edge> + '_ {
        self.edges_with_kinds(&[])
    }

    pub fn edges_with_kinds<'a>(
        &'a self,
        kinds: &'a [FeatureKind],
    ) -> impl Iterator<Item = Edge> + 'a {
        let next = self.vertices.iter().cycle().skip(1);
        self.vertices
            .iter()
            .zip(next)
            .enumerate()
            .map(|(index, (a, b))| Edge {
                a: (a.x, a.y),
                b: (b.x, b.y),
                bulge: a.bulge,
                kind: kinds.get(index).copied().unwrap_or(FeatureKind::Plain),
            })
    }

    #[must_use]
    pub fn contains(&self, x: f64, y: f64) -> bool {
        self.edges()
            .filter(|edge| edge.flips(edge.disc(), x, y))
            .count()
            % 2
            == 1
    }

    #[must_use]
    pub fn chords(&self, sag: f64) -> Vec<(Point, Point)> {
        let mut out = Vec::new();
        for edge in self.edges() {
            edge.chords(sag, &mut out);
        }
        out
    }

    #[must_use]
    pub fn band(&self) -> Option<(Point, Point)> {
        self.edges()
            .filter(|edge| edge.bulge.abs() < 1e-9 && (edge.a.1 - edge.b.1).abs() < 1e-9)
            .map(|edge| (edge.a, edge.b))
            .filter(|(a, _)| a.1 > 1e-9)
            .max_by(|one, two| one.0.1.total_cmp(&two.0.1))
            .map(|(a, b)| if a.0 < b.0 { (a, b) } else { (b, a) })
    }

    #[must_use]
    pub fn bounds(&self) -> (Point, Point) {
        let mut low = (f64::INFINITY, f64::INFINITY);
        let mut high = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for edge in self.edges() {
            low = (low.0.min(edge.a.0), low.1.min(edge.a.1));
            high = (high.0.max(edge.a.0), high.1.max(edge.a.1));
            if let Some(round) = edge.round() {
                for way in [(1.0, 0.0), (0.0, 1.0)] {
                    for s in facing_round(round, way).into_iter().flatten() {
                        let (x, y) = edge.at(s);
                        low = (low.0.min(x), low.1.min(y));
                        high = (high.0.max(x), high.1.max(y));
                    }
                }
            }
        }
        (low, high)
    }
}

fn facing_round(round: Round, way: Point) -> [Option<f64>; 2] {
    let angle = way.1.atan2(way.0);
    let eval = |target: f64| {
        let turn = if round.sweep > 0.0 {
            (target - round.from).rem_euclid(TAU)
        } else {
            -(round.from - target).rem_euclid(TAU)
        };
        let s = turn / round.sweep;
        (s < 1.0 + 1e-9).then_some(s)
    };
    [eval(angle), eval(angle + TAU / 2.0)]
}
