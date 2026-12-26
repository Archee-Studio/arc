use crate::path::count;
use crate::{
    Arc, Circle, GeomError, Point, Polyline, Segment, Shape, SnapKind, Vertex, bevel_corner,
    chamfer, extend, fillet, intersections, offset, round_corner, signed_distance, snap_points,
    trim,
};

const MAX_VERTICES: f64 = 1_000_000.0;

fn whole(value: f64) -> Option<usize> {
    #[expect(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the value was checked to be a whole number from 0 to a million"
    )]
    let n = (value.is_finite() && (0.0..=MAX_VERTICES).contains(&value) && value.fract() == 0.0)
        .then_some(value as usize);
    n
}

fn point(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn decode_one(data: &[f64]) -> Result<(Shape, &[f64]), GeomError> {
    const SHORT: GeomError = GeomError::BadShape("too few numbers");
    let (kind, rest) = data.split_first().ok_or(SHORT)?;
    match whole(*kind) {
        Some(1) => {
            let (v, rest) = rest.split_first_chunk::<4>().ok_or(SHORT)?;
            let [x0, y0, x1, y1] = *v;
            Ok((
                Shape::Line(Segment::new(point(x0, y0), point(x1, y1))),
                rest,
            ))
        }
        Some(2) => {
            let (v, rest) = rest.split_first_chunk::<3>().ok_or(SHORT)?;
            let [x, y, radius] = *v;
            let circle = Circle {
                center: point(x, y),
                radius,
            };
            Ok((Shape::Circle(circle), rest))
        }
        Some(3) => {
            let (v, rest) = rest.split_first_chunk::<5>().ok_or(SHORT)?;
            let [x, y, radius, start, end] = *v;
            let arc = Arc {
                center: point(x, y),
                radius,
                start,
                end,
            };
            Ok((Shape::Arc(arc), rest))
        }
        Some(4) => {
            let (head, rest) = rest.split_first_chunk::<2>().ok_or(SHORT)?;
            let closed = match head[0] {
                0.0 => false,
                1.0 => true,
                _ => return Err(GeomError::BadShape("the closed flag is not 0 or 1")),
            };
            let n = whole(head[1]).ok_or(GeomError::BadShape("vertex count"))?;
            let (body, rest) = rest.split_at_checked(3 * n).ok_or(SHORT)?;
            let vertices = body
                .as_chunks::<3>()
                .0
                .iter()
                .map(|[x, y, bulge]| Vertex {
                    at: point(*x, *y),
                    bulge: *bulge,
                })
                .collect();
            Ok((Shape::Polyline(Polyline { vertices, closed }), rest))
        }
        _ => Err(GeomError::BadShape("unknown kind")),
    }
}

pub fn decode(data: &[f64]) -> Result<Shape, GeomError> {
    let (shape, rest) = decode_one(data)?;
    if !rest.is_empty() {
        return Err(GeomError::BadShape("trailing numbers"));
    }
    shape.validate()?;
    Ok(shape)
}

pub fn decode_all(mut data: &[f64]) -> Result<Vec<Shape>, GeomError> {
    let mut shapes = Vec::new();
    while !data.is_empty() {
        let (shape, rest) = decode_one(data)?;
        shape.validate()?;
        shapes.push(shape);
        data = rest;
    }
    Ok(shapes)
}

fn encoded_len(shape: &Shape) -> usize {
    match shape {
        Shape::Line(_) => 5,
        Shape::Circle(_) => 4,
        Shape::Arc(_) => 6,
        Shape::Polyline(p) => 3 + 3 * p.vertices.len(),
    }
}

pub fn encode_into(shape: &Shape, out: &mut Vec<f64>) {
    out.reserve(encoded_len(shape));
    match shape {
        Shape::Line(s) => out.extend([1.0, s.a.x, s.a.y, s.b.x, s.b.y]),
        Shape::Circle(c) => out.extend([2.0, c.center.x, c.center.y, c.radius]),
        Shape::Arc(a) => out.extend([3.0, a.center.x, a.center.y, a.radius, a.start, a.end]),
        Shape::Polyline(p) => {
            out.extend([
                4.0,
                if p.closed { 1.0 } else { 0.0 },
                count(p.vertices.len()),
            ]);
            for v in &p.vertices {
                out.extend([v.at.x, v.at.y, v.bulge]);
            }
        }
    }
}

fn encode(shapes: &[Shape]) -> Vec<f64> {
    let total: usize = shapes.iter().map(encoded_len).sum();
    let mut out = Vec::with_capacity(total);
    for shape in shapes {
        encode_into(shape, &mut out);
    }
    out
}

fn pairs(points: Vec<Point>) -> Vec<f64> {
    let mut out = Vec::with_capacity(points.len() * 2);
    for p in points {
        out.push(p.x);
        out.push(p.y);
    }
    out
}

fn polyline(data: &[f64]) -> Result<Polyline, GeomError> {
    match decode(data)? {
        Shape::Polyline(p) => Ok(p),
        _ => Err(GeomError::Unsupported("a polyline is needed")),
    }
}

pub fn intersect(a: &[f64], b: &[f64]) -> Result<Vec<f64>, GeomError> {
    Ok(pairs(intersections(&decode(a)?, &decode(b)?)))
}

fn snap(kind: SnapKind, shape: &[f64], x: f64, y: f64) -> Result<Vec<f64>, GeomError> {
    Ok(pairs(snap_points(kind, &decode(shape)?, point(x, y))))
}

pub fn snap_perpendicular(shape: &[f64], x: f64, y: f64) -> Result<Vec<f64>, GeomError> {
    snap(SnapKind::Perpendicular, shape, x, y)
}

pub fn snap_tangent(shape: &[f64], x: f64, y: f64) -> Result<Vec<f64>, GeomError> {
    snap(SnapKind::Tangent, shape, x, y)
}

pub fn snap_quadrant(shape: &[f64]) -> Result<Vec<f64>, GeomError> {
    snap(SnapKind::Quadrant, shape, 0.0, 0.0)
}

pub fn snap_nearest(shape: &[f64], x: f64, y: f64) -> Result<Vec<f64>, GeomError> {
    snap(SnapKind::Nearest, shape, x, y)
}

pub fn offset_shape(shape: &[f64], distance: f64) -> Result<Vec<f64>, GeomError> {
    Ok(encode(&[offset(&decode(shape)?, distance)?]))
}

pub fn side_distance(shape: &[f64], x: f64, y: f64) -> Result<Vec<f64>, GeomError> {
    Ok(vec![signed_distance(&decode(shape)?, point(x, y))?])
}

pub fn trim_shape(target: &[f64], edges: &[f64], x: f64, y: f64) -> Result<Vec<f64>, GeomError> {
    Ok(encode(&trim(
        &decode(target)?,
        &decode_all(edges)?,
        point(x, y),
    )?))
}

pub fn extend_shape(target: &[f64], bounds: &[f64], x: f64, y: f64) -> Result<Vec<f64>, GeomError> {
    Ok(encode(&[extend(
        &decode(target)?,
        &decode_all(bounds)?,
        point(x, y),
    )?]))
}

fn arguments<const N: usize>(params: &[f64]) -> Result<[f64; N], GeomError> {
    params
        .first_chunk::<N>()
        .copied()
        .ok_or(GeomError::BadShape("too few parameters"))
}

pub fn fillet_shapes(a: &[f64], b: &[f64], params: &[f64]) -> Result<Vec<f64>, GeomError> {
    let [radius, ax, ay, bx, by] = arguments(params)?;
    let result = fillet(
        &decode(a)?,
        &decode(b)?,
        radius,
        point(ax, ay),
        point(bx, by),
    )?;
    let extra = if result.arc.is_some() { 6 } else { 0 };
    let mut out =
        Vec::with_capacity(encoded_len(&result.first) + encoded_len(&result.second) + extra);
    encode_into(&result.first, &mut out);
    encode_into(&result.second, &mut out);
    if let Some(arc) = result.arc {
        encode_into(&Shape::Arc(arc), &mut out);
    }
    Ok(out)
}

pub fn chamfer_lines(a: &[f64], b: &[f64], params: &[f64]) -> Result<Vec<f64>, GeomError> {
    let [d1, d2, ax, ay, bx, by] = arguments(params)?;
    let r = chamfer(
        &decode(a)?,
        &decode(b)?,
        d1,
        d2,
        point(ax, ay),
        point(bx, by),
    )?;
    Ok(encode(&[
        Shape::Line(r.first),
        Shape::Line(r.second),
        Shape::Line(r.cut),
    ]))
}

pub fn round_vertex(poly: &[f64], params: &[f64]) -> Result<Vec<f64>, GeomError> {
    let [index, radius] = arguments(params)?;
    let index = whole(index).ok_or(GeomError::BadShape("vertex index"))?;
    Ok(encode(&[Shape::Polyline(round_corner(
        &polyline(poly)?,
        index,
        radius,
    )?)]))
}

pub fn bevel_vertex(poly: &[f64], params: &[f64]) -> Result<Vec<f64>, GeomError> {
    let [index, d1, d2] = arguments(params)?;
    let index = whole(index).ok_or(GeomError::BadShape("vertex index"))?;
    Ok(encode(&[Shape::Polyline(bevel_corner(
        &polyline(poly)?,
        index,
        d1,
        d2,
    )?)]))
}

pub fn project_ortho_view(
    angle_mode: u32,
    side_k_mm: f64,
    view_mode: u32,
    x: f64,
    y: f64,
    z: f64,
) -> Result<Vec<f64>, GeomError> {
    let angle = crate::decode_angle(angle_mode)?;
    let view = crate::decode_view(view_mode)?;
    Ok(crate::project_ortho(angle, side_k_mm, view, [x, y, z]).to_vec())
}

pub fn unproject_view_drag(
    angle_mode: u32,
    view_mode: u32,
    dx: f64,
    dy: f64,
) -> Result<Vec<f64>, GeomError> {
    let angle = crate::decode_angle(angle_mode)?;
    let view = crate::decode_view(view_mode)?;
    Ok(crate::unproject_drag(angle, view, [dx, dy]).to_vec())
}

#[expect(
    clippy::too_many_arguments,
    reason = "flat scalars match wasm and pyo3 boundaries"
)]
pub fn sync_three_view_drag(
    angle_mode: u32,
    side_k_mm: f64,
    view_mode: u32,
    cx: f64,
    cy: f64,
    cz: f64,
    dx: f64,
    dy: f64,
) -> Result<Vec<f64>, GeomError> {
    let angle = crate::decode_angle(angle_mode)?;
    let view = crate::decode_view(view_mode)?;
    Ok(crate::sync_three_view_drag(angle, side_k_mm, view, [cx, cy, cz], [dx, dy]).to_vec())
}
