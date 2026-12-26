use crate::arc::Arc;
use crate::error::GeomError;
use crate::path::Path;
use crate::piece::Piece;
use crate::segment::{Point, Segment};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    pub center: Point,
    pub radius: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vertex {
    pub at: Point,
    pub bulge: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Polyline {
    pub vertices: Vec<Vertex>,
    pub closed: bool,
}

impl Polyline {
    #[must_use]
    pub fn segments(&self) -> Vec<(Vertex, Point)> {
        let n = self.vertices.len();
        if n < 2 {
            return Vec::new();
        }
        let count = if self.closed { n } else { n - 1 };
        (0..count)
            .filter_map(|i| {
                let a = self.vertices.get(i)?;
                let b = self.vertices.get((i + 1) % n)?;
                Some((*a, b.at))
            })
            .collect()
    }

    #[must_use]
    pub fn flattened(&self, max_step_deg: f64) -> Vec<Point> {
        if !max_step_deg.is_finite() || max_step_deg <= 0.0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (a, b) in self.segments() {
            out.push(a.at);
            if a.bulge.abs() > crate::EPSILON
                && let Some(Piece::Round {
                    center,
                    radius,
                    start,
                    sweep,
                }) = Piece::bulged(a.at, b, a.bulge)
            {
                let steps = (sweep.abs().to_degrees() / max_step_deg)
                    .ceil()
                    .clamp(1.0, 1_000_000.0);
                let mut k = 1.0;
                while k < steps {
                    let angle = start + sweep * k / steps;
                    let (sin, cos) = angle.sin_cos();
                    out.push(Point::new(center.x + radius * cos, center.y + radius * sin));
                    k += 1.0;
                }
            }
        }
        if !self.closed
            && let Some(last) = self.vertices.last()
        {
            out.push(last.at);
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Line(Segment),
    Circle(Circle),
    Arc(Arc),
    Polyline(Polyline),
}

fn finite(point: Point) -> bool {
    point.x.is_finite() && point.y.is_finite()
}

impl Shape {
    pub fn validate(&self) -> Result<(), GeomError> {
        match self {
            Self::Line(s) if !finite(s.a) || !finite(s.b) => Err(GeomError::BadShape("line")),
            Self::Line(s) if s.a.distance_sq(s.b) <= crate::EPSILON * crate::EPSILON => {
                Err(GeomError::BadShape("zero-length line"))
            }
            Self::Circle(c) if !finite(c.center) || !(c.radius.is_finite() && c.radius > 0.0) => {
                Err(GeomError::BadShape("circle"))
            }
            Self::Arc(a)
                if !finite(a.center)
                    || !(a.radius.is_finite() && a.radius > 0.0)
                    || !a.start.is_finite()
                    || !a.end.is_finite() =>
            {
                Err(GeomError::BadShape("arc"))
            }
            Self::Polyline(p)
                if p.vertices.len() < 2
                    || p.vertices
                        .iter()
                        .any(|v| !finite(v.at) || !v.bulge.is_finite()) =>
            {
                Err(GeomError::BadShape("polyline"))
            }
            _ => Ok(()),
        }
    }

    pub(crate) fn path(&self) -> Path {
        Path::of(self)
    }
}
