use std::f64::consts::{PI, TAU};

use crate::EPSILON;
use crate::arc::Arc;
use crate::error::GeomError;
use crate::intersect::curve_points;
use crate::offset::offset_piece;
use crate::piece::{MERGE, Piece};
use crate::segment::{Point, Segment};
use crate::shape::{Polyline, Shape, Vertex};

#[derive(Debug, Clone, PartialEq)]
pub struct Fillet {
    pub first: Shape,
    pub second: Shape,
    pub arc: Option<Arc>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Chamfer {
    pub first: Segment,
    pub second: Segment,
    pub cut: Segment,
}

fn tidy(radius: f64) -> Result<(), GeomError> {
    if radius.is_finite() && radius >= 0.0 {
        Ok(())
    } else {
        Err(GeomError::BadShape("distance"))
    }
}

fn single(shape: &Shape) -> Result<Piece, GeomError> {
    shape.validate()?;
    match shape {
        Shape::Line(s) => Ok(Piece::Line(*s)),
        Shape::Arc(a) => Ok(Piece::Round {
            center: a.center,
            radius: a.radius,
            start: a.start,
            sweep: a.sweep(),
        }),
        _ => Err(GeomError::Unsupported("only lines and arcs")),
    }
}

fn offsets(piece: Piece, radius: f64) -> [Option<Piece>; 2] {
    let map = |d| {
        offset_piece(piece, d).map(|moved| match moved {
            Piece::Round { center, radius, .. } => Piece::Round {
                center,
                radius,
                start: 0.0,
                sweep: TAU,
            },
            line => line,
        })
    };
    [map(radius), map(-radius)]
}

fn foot(piece: Piece, p: Point) -> Point {
    match piece {
        Piece::Line(_) => piece.at(piece.param(p, 0.5)),
        Piece::Round { center, radius, .. } => {
            let d = p.distance(center);
            Point::new(
                center.x + radius * (p.x - center.x) / d,
                center.y + radius * (p.y - center.y) / d,
            )
        }
    }
}

fn keep(shape: &Shape, piece: Piece, tangent: Point, pick: Point) -> Shape {
    match (shape, piece) {
        (Shape::Line(s), Piece::Line(_)) => {
            let reaches_end = piece.param(pick, 0.5) >= piece.param(tangent, 0.5);
            Shape::Line(if reaches_end {
                Segment::new(tangent, s.b)
            } else {
                Segment::new(s.a, tangent)
            })
        }
        (Shape::Arc(a), Piece::Round { center, .. }) => {
            let toward_end = piece.param(pick, 0.5) >= piece.param(tangent, 0.5);
            let angle = (tangent.y - center.y).atan2(tangent.x - center.x);
            Shape::Arc(if toward_end {
                Arc { start: angle, ..*a }
            } else {
                Arc { end: angle, ..*a }
            })
        }
        _ => shape.clone(),
    }
}

fn material_dir(shape: &Shape, at: Point) -> Option<Point> {
    match shape {
        Shape::Line(s) => {
            let merge_sq = MERGE * MERGE;
            let (from, to) = if at.distance_sq(s.a) <= merge_sq {
                (s.a, s.b)
            } else if at.distance_sq(s.b) <= merge_sq {
                (s.b, s.a)
            } else {
                return None;
            };
            Some(Point::new(to.x - from.x, to.y - from.y))
        }
        Shape::Arc(a) => {
            let t = Point::new(a.center.y - at.y, at.x - a.center.x);
            let nearer_start =
                a.point_at(a.start).distance_sq(at) <= a.point_at(a.end).distance_sq(at);
            Some(if nearer_start {
                t
            } else {
                Point::new(-t.x, -t.y)
            })
        }
        _ => None,
    }
}

pub fn fillet(
    first: &Shape,
    second: &Shape,
    radius: f64,
    pick_first: Point,
    pick_second: Point,
) -> Result<Fillet, GeomError> {
    let result = fillet_core(first, second, radius, pick_first, pick_second)?;
    if result.first.validate().is_err() || result.second.validate().is_err() {
        return Err(GeomError::NoSolution("the picks leave nothing of a shape"));
    }
    Ok(result)
}

fn fillet_core(
    first: &Shape,
    second: &Shape,
    radius: f64,
    pick_first: Point,
    pick_second: Point,
) -> Result<Fillet, GeomError> {
    tidy(radius)?;
    if !pick_first.x.is_finite()
        || !pick_first.y.is_finite()
        || !pick_second.x.is_finite()
        || !pick_second.y.is_finite()
    {
        return Err(GeomError::BadShape("pick"));
    }
    let (a, b) = (single(first)?, single(second)?);
    let (oas, obs) = (offsets(a, radius), offsets(b, radius));
    let mut best: Option<(Point, f64)> = None;
    for oa in oas.into_iter().flatten() {
        for ob in obs.into_iter().flatten() {
            for pt in curve_points(&oa, &ob) {
                let c = foot(a, pt).distance(pick_first) + foot(b, pt).distance(pick_second);
                if best.is_none_or(|(_, best_c)| c.total_cmp(&best_c).is_lt()) {
                    best = Some((pt, c));
                }
            }
        }
    }
    let (center, _) = best.ok_or(GeomError::NoSolution("no corner joins the two shapes"))?;
    let (ta, tb) = (foot(a, center), foot(b, center));
    let (first, second) = (
        keep(first, a, ta, pick_first),
        keep(second, b, tb, pick_second),
    );
    let arc = (radius > EPSILON).then(|| {
        let angle = |p: Point| (p.y - center.y).atan2(p.x - center.x);
        let (from, to) = (angle(ta), angle(tb));
        let minor = (to - from).rem_euclid(TAU) <= PI;
        let side = |kept: &Shape, at: Point| {
            material_dir(kept, at).map(|m| {
                let t = Point::new(center.y - at.y, at.x - center.x);
                t.x * m.x + t.y * m.y
            })
        };
        match (side(&first, ta), side(&second, tb)) {
            (Some(da), Some(db)) if da.is_sign_negative() && db.is_sign_positive() => Arc {
                center,
                radius,
                start: from,
                end: to,
            },
            (Some(da), Some(db)) if da.is_sign_positive() && db.is_sign_negative() => Arc {
                center,
                radius,
                start: to,
                end: from,
            },
            _ if minor => Arc {
                center,
                radius,
                start: from,
                end: to,
            },
            _ => Arc {
                center,
                radius,
                start: to,
                end: from,
            },
        }
    });
    Ok(Fillet { first, second, arc })
}

pub fn chamfer(
    first: &Shape,
    second: &Shape,
    first_distance: f64,
    second_distance: f64,
    pick_first: Point,
    pick_second: Point,
) -> Result<Chamfer, GeomError> {
    let (first, second, cut) = chamfer_core(
        first,
        second,
        first_distance,
        second_distance,
        pick_first,
        pick_second,
    )?;
    if first.length() <= EPSILON || second.length() <= EPSILON {
        return Err(GeomError::NoSolution(
            "the distance is longer than the line",
        ));
    }
    Ok(Chamfer { first, second, cut })
}

fn chamfer_core(
    first: &Shape,
    second: &Shape,
    first_distance: f64,
    second_distance: f64,
    pick_first: Point,
    pick_second: Point,
) -> Result<(Segment, Segment, Segment), GeomError> {
    for distance in [first_distance, second_distance] {
        if !(distance.is_finite() && distance > EPSILON) {
            return Err(GeomError::NoSolution("a chamfer distance must be positive"));
        }
    }
    if !pick_first.x.is_finite()
        || !pick_first.y.is_finite()
        || !pick_second.x.is_finite()
        || !pick_second.y.is_finite()
    {
        return Err(GeomError::BadShape("pick"));
    }
    let (Shape::Line(a), Shape::Line(b)) = (first, second) else {
        return Err(GeomError::Unsupported("a chamfer joins two lines"));
    };
    first.validate()?;
    second.validate()?;
    let corner = curve_points(&Piece::Line(*a), &Piece::Line(*b))
        .into_iter()
        .next()
        .ok_or(GeomError::NoSolution("parallel lines have no corner"))?;
    let (first, qa) = bevel_end(*a, corner, first_distance, pick_first)?;
    let (second, qb) = bevel_end(*b, corner, second_distance, pick_second)?;
    Ok((first, second, Segment::new(qa, qb)))
}

fn bevel_end(
    line: Segment,
    corner: Point,
    distance: f64,
    pick: Point,
) -> Result<(Segment, Point), GeomError> {
    let length = line.length();
    let (dx, dy) = (
        (line.b.x - line.a.x) / length,
        (line.b.y - line.a.y) / length,
    );
    let along = |p: Point| (p.x - corner.x) * dx + (p.y - corner.y) * dy;
    let sign = if along(pick) >= 0.0 { 1.0 } else { -1.0 };
    let (far, keeps_b) = if sign * along(line.b) >= sign * along(line.a) {
        (line.b, true)
    } else {
        (line.a, false)
    };
    if sign * along(far) < distance - EPSILON {
        return Err(GeomError::NoSolution(
            "the distance is longer than the line",
        ));
    }
    let point = Point::new(
        corner.x + sign * dx * distance,
        corner.y + sign * dy * distance,
    );
    let cut = if keeps_b {
        Segment::new(point, far)
    } else {
        Segment::new(far, point)
    };
    Ok((cut, point))
}

fn corner_of(poly: &Polyline, index: usize) -> Result<(Segment, Segment), GeomError> {
    let n = poly.vertices.len();
    if index >= n {
        return Err(GeomError::BadShape("vertex index"));
    }
    if !poly.closed && (index == 0 || index + 1 == n) {
        return Err(GeomError::NoSolution("an end vertex is not a corner"));
    }
    let at = |i: usize| poly.vertices.get(i % n).copied();
    let (Some(previous), Some(vertex), Some(next)) = (at(index + n - 1), at(index), at(index + 1))
    else {
        return Err(GeomError::BadShape("vertex index"));
    };
    if previous.bulge != 0.0 || vertex.bulge != 0.0 {
        return Err(GeomError::Unsupported("a corner of two straight pieces"));
    }
    Ok((
        Segment::new(previous.at, vertex.at),
        Segment::new(vertex.at, next.at),
    ))
}

fn replace_vertex(poly: &Polyline, index: usize, with: [Vertex; 2]) -> Polyline {
    let mut vertices: Vec<Vertex> = Vec::with_capacity(poly.vertices.len() + 1);
    let merge_sq = MERGE * MERGE;
    let mut push_merged = |v: Vertex| match vertices.last_mut() {
        Some(last) if last.at.distance_sq(v.at) <= merge_sq => last.bulge = v.bulge,
        _ => vertices.push(v),
    };
    for (i, &v) in poly.vertices.iter().enumerate() {
        if i == index {
            push_merged(with[0]);
            push_merged(with[1]);
        } else {
            push_merged(v);
        }
    }
    if poly.closed
        && vertices.len() > 2
        && let (Some(first), Some(last)) = (vertices.first(), vertices.last())
        && first.at.distance_sq(last.at) <= merge_sq
    {
        vertices.pop();
    }
    Polyline {
        vertices,
        closed: poly.closed,
    }
}

pub fn round_corner(poly: &Polyline, index: usize, radius: f64) -> Result<Polyline, GeomError> {
    let (a, b) = corner_of(poly, index)?;
    let result = fillet_core(&Shape::Line(a), &Shape::Line(b), radius, a.a, b.b)?;
    let Some(arc) = result.arc else {
        return Ok(poly.clone());
    };
    let (len_a, len_b) = (a.length(), b.length());
    let off_line = |s: &Segment, len: f64, p: Point| {
        ((s.b.x - s.a.x) * (p.y - s.a.y) - (s.b.y - s.a.y) * (p.x - s.a.x)).abs() / len
    };
    let ends = [arc.point_at(arc.start), arc.point_at(arc.end)];
    let [e1, e2] = ends;
    let (from, to) = if off_line(&a, len_a, e1) + off_line(&b, len_b, e2)
        <= off_line(&a, len_a, e2) + off_line(&b, len_b, e1)
    {
        (e1, e2)
    } else {
        (e2, e1)
    };
    let along = |s: &Segment, len: f64, p: Point| {
        ((p.x - s.a.x) * (s.b.x - s.a.x) + (p.y - s.a.y) * (s.b.y - s.a.y)) / len
    };
    let along_a = along(&a, len_a, from);
    let along_b = along(&b, len_b, to);
    if along_a < -EPSILON
        || along_b > len_b + EPSILON
        || along_a > len_a + EPSILON
        || along_b < -EPSILON
    {
        return Err(GeomError::NoSolution(
            "the radius does not fit the pieces on either side of this vertex",
        ));
    }
    let (cx, cy) = (arc.center.x, arc.center.y);
    let cross = (from.x - cx) * (to.y - cy) - (from.y - cy) * (to.x - cx);
    let dot = (from.x - cx) * (to.x - cx) + (from.y - cy) * (to.y - cy);
    let bulge = (cross.atan2(dot) / 4.0).tan();
    Ok(replace_vertex(
        poly,
        index,
        [Vertex { at: from, bulge }, Vertex { at: to, bulge: 0.0 }],
    ))
}

pub fn bevel_corner(
    poly: &Polyline,
    index: usize,
    first_distance: f64,
    second_distance: f64,
) -> Result<Polyline, GeomError> {
    let (a, b) = corner_of(poly, index)?;
    let (_, _, cut) = chamfer_core(
        &Shape::Line(a),
        &Shape::Line(b),
        first_distance,
        second_distance,
        a.a,
        b.b,
    )?;
    Ok(replace_vertex(
        poly,
        index,
        [
            Vertex {
                at: cut.a,
                bulge: 0.0,
            },
            Vertex {
                at: cut.b,
                bulge: 0.0,
            },
        ],
    ))
}
