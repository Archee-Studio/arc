use std::f64::consts::TAU;

use crate::EPSILON;
use crate::intersect::piece_hits;
use crate::piece::Piece;
use crate::segment::{Point, Segment};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arc {
    pub center: Point,
    pub radius: f64,
    pub start: f64,
    pub end: f64,
}

impl Arc {
    #[must_use]
    pub fn sweep(self) -> f64 {
        let sweep = (self.end - self.start).rem_euclid(TAU);
        if sweep == 0.0 { TAU } else { sweep }
    }

    #[must_use]
    pub fn contains_angle(self, angle: f64) -> bool {
        let from_start = (angle - self.start).rem_euclid(TAU);
        let slack = EPSILON / self.radius.max(EPSILON);
        from_start <= self.sweep() + slack || from_start >= TAU - slack
    }

    #[must_use]
    pub fn point_at(self, angle: f64) -> Point {
        let (sin, cos) = angle.sin_cos();
        Point::new(
            self.center.x + self.radius * cos,
            self.center.y + self.radius * sin,
        )
    }
}

fn finite_point(point: Point) -> bool {
    point.x.is_finite() && point.y.is_finite()
}

#[must_use]
pub fn arc_segment_intersections(arc: Arc, segment: Segment) -> Vec<Point> {
    if arc.radius <= 0.0
        || !arc.radius.is_finite()
        || !finite_point(arc.center)
        || !arc.start.is_finite()
        || !arc.end.is_finite()
        || !finite_point(segment.a)
        || !finite_point(segment.b)
    {
        return Vec::new();
    }
    let round = Piece::Round {
        center: arc.center,
        radius: arc.radius,
        start: arc.start,
        sweep: arc.sweep(),
    };
    piece_hits(&Piece::Line(segment), &round)
        .into_iter()
        .filter(|point| finite_point(*point))
        .collect()
}

#[cfg(test)]
#[path = "arc.test.rs"]
mod tests;
