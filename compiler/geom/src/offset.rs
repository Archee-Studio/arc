use crate::EPSILON;
use crate::arc::Arc;
use crate::error::GeomError;
use crate::intersect::curve_points;
use crate::piece::{MERGE, Piece};
use crate::segment::{Point, Segment};
use crate::shape::{Circle, Shape};

pub(crate) fn offset_piece(piece: Piece, distance: f64) -> Option<Piece> {
    match piece {
        Piece::Line(s) => {
            let length = s.length();
            let (nx, ny) = (-(s.b.y - s.a.y) / length, (s.b.x - s.a.x) / length);
            let (dx, dy) = (nx * distance, ny * distance);
            Some(Piece::Line(Segment::new(
                Point::new(s.a.x + dx, s.a.y + dy),
                Point::new(s.b.x + dx, s.b.y + dy),
            )))
        }
        Piece::Round {
            center,
            radius,
            start,
            sweep,
        } => {
            let radius = if sweep > 0.0 {
                radius - distance
            } else {
                radius + distance
            };
            (radius > EPSILON).then_some(Piece::Round {
                center,
                radius,
                start,
                sweep,
            })
        }
    }
}

fn signed_distance_piece(piece: Piece, point: Point) -> f64 {
    match piece {
        Piece::Line(s) => {
            let cross = (s.b.x - s.a.x) * (point.y - s.a.y) - (s.b.y - s.a.y) * (point.x - s.a.x);
            cross / s.length()
        }
        Piece::Round {
            center,
            radius,
            sweep,
            ..
        } => {
            let outside = point.distance(center) - radius;
            if sweep > 0.0 { -outside } else { outside }
        }
    }
}

pub fn signed_distance(shape: &Shape, point: Point) -> Result<f64, GeomError> {
    shape.validate()?;
    if !point.x.is_finite() || !point.y.is_finite() {
        return Err(GeomError::BadShape("point"));
    }
    match shape {
        Shape::Line(s) => Ok(signed_distance_piece(Piece::Line(*s), point)),
        Shape::Circle(c) => Ok(c.radius - point.distance(c.center)),
        Shape::Arc(a) => Ok(a.radius - point.distance(a.center)),
        Shape::Polyline(p) => {
            let n = p.vertices.len();
            let spans = if p.closed { n } else { n.saturating_sub(1) };
            let mut best: Option<(f64, f64)> = None;
            for i in 0..spans {
                if let (Some(a), Some(b)) = (p.vertices.get(i), p.vertices.get((i + 1) % n))
                    && let Some(piece) = Piece::bulged(a.at, b.at, a.bulge)
                {
                    let (_, q) = piece.nearest(point);
                    let away = point.distance(q);
                    let side = signed_distance_piece(piece, point);
                    if best.is_none_or(|(least, kept)| {
                        if (away - least).abs() <= EPSILON {
                            side.abs() > kept.abs()
                        } else {
                            away < least
                        }
                    }) {
                        best = Some((away, side));
                    }
                }
            }
            best.map(|(_, side)| side)
                .ok_or(GeomError::BadShape("empty shape"))
        }
    }
}

pub fn offset(shape: &Shape, distance: f64) -> Result<Shape, GeomError> {
    shape.validate()?;
    if !distance.is_finite() {
        return Err(GeomError::BadShape("distance"));
    }
    match shape {
        Shape::Line(s) => Ok(Shape::Line(match offset_piece(Piece::Line(*s), distance) {
            Some(Piece::Line(moved)) => moved,
            _ => return Err(GeomError::BadShape("line")),
        })),
        Shape::Circle(c) => {
            let radius = c.radius - distance;
            if radius <= EPSILON {
                return Err(GeomError::NoSolution("the offset circle collapses"));
            }
            Ok(Shape::Circle(Circle {
                center: c.center,
                radius,
            }))
        }
        Shape::Arc(a) => {
            let radius = a.radius - distance;
            if radius <= EPSILON {
                return Err(GeomError::NoSolution("the offset arc collapses"));
            }
            Ok(Shape::Arc(Arc { radius, ..*a }))
        }
        Shape::Polyline(_) => offset_path(shape, distance),
    }
}

fn on_piece(piece: Piece, join: Point, hint: f64) -> f64 {
    let t = piece.param(join, hint);
    let period = piece.period();
    if !period.is_finite() {
        return t;
    }
    let slack = piece.slack();
    for shifted in [t, t - period, t + period] {
        if (-slack..=1.0 + slack).contains(&shifted) {
            return shifted;
        }
    }
    t
}

fn offset_path(shape: &Shape, distance: f64) -> Result<Shape, GeomError> {
    let path = shape.path();
    let mut moved: Vec<Piece> = path
        .pieces
        .iter()
        .map(|p| offset_piece(*p, distance))
        .collect::<Option<_>>()
        .ok_or(GeomError::NoSolution("an offset arc collapses"))?;
    let n = moved.len();
    let mut ranges = vec![(0.0_f64, 1.0_f64); n];
    let joins = if path.closed { n } else { n.saturating_sub(1) };
    let merge_sq = MERGE * MERGE;
    for i in 0..joins {
        let j = (i + 1) % n;
        let (Some(left), Some(right), Some(original)) =
            (moved.get(i), moved.get(j), path.pieces.get(i))
        else {
            continue;
        };
        if left.end_point().distance_sq(right.start_point()) <= merge_sq {
            continue;
        }
        let corner = original.end_point();
        let join = curve_points(left, right)
            .into_iter()
            .min_by(|a, b| a.distance_sq(corner).total_cmp(&b.distance_sq(corner)))
            .ok_or(GeomError::NoSolution("an offset corner has no join"))?;
        if let Some(range) = ranges.get_mut(i) {
            range.1 = on_piece(*left, join, 1.0);
        }
        if let Some(range) = ranges.get_mut(j) {
            range.0 = on_piece(*right, join, 0.0);
        }
    }
    for (piece, &(t0, t1)) in moved.iter_mut().zip(&ranges) {
        if t1 - t0 <= piece.slack() {
            return Err(GeomError::NoSolution("an offset piece vanishes"));
        }
        *piece = piece.slice(t0, t1);
    }
    path.shape_of(&moved, path.closure())
        .ok_or(GeomError::NoSolution("nothing is left"))
}
