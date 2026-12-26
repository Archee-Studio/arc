use std::f64::consts::FRAC_PI_2;

use crate::arc::Arc;
use crate::piece::Piece;
use crate::segment::{Point, Segment};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BBox {
    pub min: Point,
    pub max: Point,
}

impl BBox {
    #[must_use]
    pub fn of_segment(segment: Segment) -> Self {
        let a_ok = segment.a.x.is_finite() && segment.a.y.is_finite();
        let b_ok = segment.b.x.is_finite() && segment.b.y.is_finite();
        match (a_ok, b_ok) {
            (true, true) => Self {
                min: Point::new(segment.a.x.min(segment.b.x), segment.a.y.min(segment.b.y)),
                max: Point::new(segment.a.x.max(segment.b.x), segment.a.y.max(segment.b.y)),
            },
            (true, false) => Self {
                min: segment.a,
                max: segment.a,
            },
            (false, true) => Self {
                min: segment.b,
                max: segment.b,
            },
            (false, false) => Self {
                min: segment.a,
                max: segment.a,
            },
        }
    }

    #[must_use]
    pub fn of_arc(arc: Arc) -> Self {
        let mut out: Option<Self> = None;
        let mut add = |p: Point| {
            if p.x.is_finite() && p.y.is_finite() {
                out = Some(out.map_or(Self { min: p, max: p }, |b| b.including(p)));
            }
        };
        add(arc.point_at(arc.start));
        add(arc.point_at(arc.end));
        let quarters = [
            (0.0, Point::new(arc.center.x + arc.radius, arc.center.y)),
            (
                FRAC_PI_2,
                Point::new(arc.center.x, arc.center.y + arc.radius),
            ),
            (
                std::f64::consts::PI,
                Point::new(arc.center.x - arc.radius, arc.center.y),
            ),
            (
                3.0 * FRAC_PI_2,
                Point::new(arc.center.x, arc.center.y - arc.radius),
            ),
        ];
        for (angle, pt) in quarters {
            if arc.contains_angle(angle) {
                add(pt);
            }
        }
        out.unwrap_or(Self {
            min: arc.center,
            max: arc.center,
        })
    }

    #[must_use]
    pub(crate) fn of_piece(piece: Piece) -> Self {
        match piece {
            Piece::Line(s) => Self::of_segment(s),
            Piece::Round {
                center,
                radius,
                start,
                sweep,
            } => {
                if sweep.abs() >= std::f64::consts::TAU - crate::EPSILON {
                    Self {
                        min: Point::new(center.x - radius, center.y - radius),
                        max: Point::new(center.x + radius, center.y + radius),
                    }
                } else {
                    let (a_start, a_end) = if sweep > 0.0 {
                        (start, start + sweep)
                    } else {
                        (start + sweep, start)
                    };
                    Self::of_arc(Arc {
                        center,
                        radius,
                        start: a_start,
                        end: a_end,
                    })
                }
            }
        }
    }

    #[must_use]
    pub(crate) const fn grown(self, margin: f64) -> Self {
        Self {
            min: Point::new(self.min.x - margin, self.min.y - margin),
            max: Point::new(self.max.x + margin, self.max.y + margin),
        }
    }

    #[must_use]
    pub const fn including(self, p: Point) -> Self {
        Self {
            min: Point::new(self.min.x.min(p.x), self.min.y.min(p.y)),
            max: Point::new(self.max.x.max(p.x), self.max.y.max(p.y)),
        }
    }

    #[must_use]
    pub fn union(self, other: Self) -> Self {
        self.including(other.min).including(other.max)
    }

    #[must_use]
    pub fn intersects(self, other: Self) -> bool {
        self.min.x <= other.max.x
            && other.min.x <= self.max.x
            && self.min.y <= other.max.y
            && other.min.y <= self.max.y
    }

    #[must_use]
    pub fn contains(self, p: Point) -> bool {
        (self.min.x..=self.max.x).contains(&p.x) && (self.min.y..=self.max.y).contains(&p.y)
    }
}
