use std::f64::consts::TAU;

use crate::EPSILON;
use crate::segment::{Point, Segment};

pub(crate) const MERGE: f64 = 10.0 * EPSILON;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Piece {
    Line(Segment),
    Round {
        center: Point,
        radius: f64,
        start: f64,
        sweep: f64,
    },
}

impl Piece {
    pub(crate) fn bulged(a: Point, b: Point, bulge: f64) -> Option<Self> {
        if !bulge.is_finite() {
            return None;
        }
        let chord = a.distance(b);
        if !chord.is_finite() || chord <= EPSILON {
            return None;
        }
        if bulge == 0.0 {
            return Some(Self::Line(Segment::new(a, b)));
        }
        let sweep = 4.0 * bulge.atan();
        let half_sin = (sweep.abs() / 2.0).sin();
        if !half_sin.is_finite() || half_sin == 0.0 {
            return None;
        }
        let radius = chord / (2.0 * half_sin);
        if !radius.is_finite() {
            return None;
        }
        let offset = radius * (sweep / 2.0).cos();
        let side = if bulge > 0.0 { 1.0 } else { -1.0 };
        let (nx, ny) = (-(b.y - a.y) / chord, (b.x - a.x) / chord);
        let center = Point::new(
            f64::midpoint(a.x, b.x) + side * offset * nx,
            f64::midpoint(a.y, b.y) + side * offset * ny,
        );
        if !center.x.is_finite() || !center.y.is_finite() {
            return None;
        }
        Some(Self::Round {
            center,
            radius,
            start: (a.y - center.y).atan2(a.x - center.x),
            sweep,
        })
    }

    pub(crate) fn at(self, t: f64) -> Point {
        match self {
            Self::Line(s) => Point::new(s.a.x + t * (s.b.x - s.a.x), s.a.y + t * (s.b.y - s.a.y)),
            Self::Round {
                center,
                radius,
                start,
                sweep,
            } => {
                let angle = start + sweep * t;
                let (sin, cos) = angle.sin_cos();
                Point::new(center.x + radius * cos, center.y + radius * sin)
            }
        }
    }

    pub(crate) fn start_point(self) -> Point {
        self.at(0.0)
    }

    pub(crate) fn end_point(self) -> Point {
        self.at(1.0)
    }

    pub(crate) fn length(self) -> f64 {
        match self {
            Self::Line(s) => s.length(),
            Self::Round { radius, sweep, .. } => radius * sweep.abs(),
        }
    }

    pub(crate) fn slice(self, t0: f64, t1: f64) -> Self {
        match self {
            Self::Line(_) => Self::Line(Segment::new(self.at(t0), self.at(t1))),
            Self::Round {
                center,
                radius,
                start,
                sweep,
            } => Self::Round {
                center,
                radius,
                start: start + sweep * t0,
                sweep: sweep * (t1 - t0),
            },
        }
    }

    pub(crate) fn reversed(self) -> Self {
        match self {
            Self::Line(s) => Self::Line(Segment::new(s.b, s.a)),
            Self::Round {
                center,
                radius,
                start,
                sweep,
            } => Self::Round {
                center,
                radius,
                start: start + sweep,
                sweep: -sweep,
            },
        }
    }

    pub(crate) fn period(self) -> f64 {
        match self {
            Self::Line(_) => f64::INFINITY,
            Self::Round { sweep, .. } => TAU / sweep.abs(),
        }
    }

    pub(crate) fn param(self, p: Point, near: f64) -> f64 {
        match self {
            Self::Line(s) => crate::segment::segment_param(p, s),
            Self::Round {
                center,
                start,
                sweep,
                ..
            } => {
                let angle = (p.y - center.y).atan2(p.x - center.x);
                let turned = if sweep > 0.0 {
                    angle - start
                } else {
                    start - angle
                };
                let fraction = turned.rem_euclid(TAU) / sweep.abs();
                let period = TAU / sweep.abs();
                fraction + ((near - fraction) / period).round() * period
            }
        }
    }

    pub(crate) fn slack(self) -> f64 {
        EPSILON / self.length().max(EPSILON)
    }

    pub(crate) fn contains(self, t: f64) -> bool {
        let slack = self.slack();
        (-slack..=1.0 + slack).contains(&t)
    }

    pub(crate) fn nearest(self, p: Point) -> (f64, Point) {
        match self {
            Self::Line(_) => {
                let t = self.param(p, 0.5).clamp(0.0, 1.0);
                (t, self.at(t))
            }
            Self::Round { .. } => {
                let t = self.param(p, 0.5);
                if (0.0..=1.0).contains(&t) {
                    return (t, self.at(t));
                }
                let (start, end) = (self.start_point(), self.end_point());
                if p.distance_sq(start) <= p.distance_sq(end) {
                    (0.0, start)
                } else {
                    (1.0, end)
                }
            }
        }
    }

    pub(crate) fn circle(self) -> Option<(Point, f64)> {
        match self {
            Self::Line(_) => None,
            Self::Round { center, radius, .. } => Some((center, radius)),
        }
    }
}
