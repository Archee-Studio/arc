use std::f64::consts::TAU;

use acadrust::entities::{
    Arc as Bow, Circle as Ring, EntityType, Line, LwPolyline, LwVertex, Polyline2D, PolylineFlags,
};
use acadrust::types::Vector2;
use acadrust::{CadDocument, Handle, Vector3};
use arc_geom::sheet::ops::Replacement;
use arc_geom::{
    Arc, Circle, Point, Polyline, Segment, Shape, Vertex, bevel_corner, chamfer, extend, fillet,
    offset, round_corner, trim,
};

use crate::change::act::{bare, delete, put};
use crate::change::find::Target;

type Done<T> = Result<T, String>;

pub(in crate::change) struct Picked<'a> {
    pub(in crate::change) targets: &'a [Handle],
    pub(in crate::change) edges: &'a [Handle],
}

pub(in crate::change) fn reshaped(
    doc: &mut CadDocument,
    picked: &Picked<'_>,
    replacement: &Replacement,
) -> Done<Vec<Handle>> {
    let [first, rest @ ..] = picked.targets else {
        return Err("this edit needs the entity it changes".to_owned());
    };
    let first = *first;
    let one = || {
        rest.is_empty()
            .then_some(())
            .ok_or_else(|| "this edit changes one entity".to_owned())
    };
    let shape = shape_of(doc, first)?;
    let mut grown = Vec::new();
    match replacement {
        Replacement::Geometry { .. } | Replacement::SetDim(_) | Replacement::SetNote(_) => {
            return Err("geometry is placed item by item".to_owned());
        }
        Replacement::Trim { x, y, .. } => {
            one()?;
            let edges = shapes(doc, picked.edges)?;
            let out = trim(&shape, &edges, pick(*x, *y)?).map_err(told)?;
            place(doc, first, out, &mut grown)?;
        }
        Replacement::Extend { x, y, .. } => {
            one()?;
            let bounds = shapes(doc, picked.edges)?;
            let out = extend(&shape, &bounds, pick(*x, *y)?).map_err(told)?;
            place(doc, first, vec![out], &mut grown)?;
        }
        Replacement::Offset { distance, .. } => {
            one()?;
            let out = offset(&shape, *distance).map_err(told)?;
            grown.push(fresh(doc, first, &out)?);
        }
        Replacement::Fillet {
            ax,
            ay,
            bx,
            by,
            radius,
            ..
        } => {
            let second = paired(first, rest)?;
            let other = shape_of(doc, second)?;
            let out =
                fillet(&shape, &other, *radius, pick(*ax, *ay)?, pick(*bx, *by)?).map_err(told)?;
            place(doc, first, vec![out.first], &mut grown)?;
            place(doc, second, vec![out.second], &mut grown)?;
            if let Some(arc) = out.arc {
                grown.push(fresh(doc, first, &Shape::Arc(arc))?);
            }
        }
        Replacement::Chamfer {
            ax,
            ay,
            bx,
            by,
            d1,
            d2,
            ..
        } => {
            let second = paired(first, rest)?;
            let other = shape_of(doc, second)?;
            let out = chamfer(&shape, &other, *d1, *d2, pick(*ax, *ay)?, pick(*bx, *by)?)
                .map_err(told)?;
            place(doc, first, vec![Shape::Line(out.first)], &mut grown)?;
            place(doc, second, vec![Shape::Line(out.second)], &mut grown)?;
            grown.push(fresh(doc, first, &Shape::Line(out.cut))?);
        }
        Replacement::RoundVertex { index, radius } => {
            one()?;
            let out = round_corner(&polyline(shape)?, *index, *radius).map_err(told)?;
            place(doc, first, vec![Shape::Polyline(out)], &mut grown)?;
        }
        Replacement::BevelVertex { index, d1, d2 } => {
            one()?;
            let out = bevel_corner(&polyline(shape)?, *index, *d1, *d2).map_err(told)?;
            place(doc, first, vec![Shape::Polyline(out)], &mut grown)?;
        }
    }
    Ok(grown)
}

pub(in crate::change) fn names(replacement: &Replacement) -> &[String] {
    match replacement {
        Replacement::Trim { new_handles, .. }
        | Replacement::Offset { new_handles, .. }
        | Replacement::Fillet { new_handles, .. }
        | Replacement::Chamfer { new_handles, .. } => new_handles,
        Replacement::Geometry { .. }
        | Replacement::Extend { .. }
        | Replacement::RoundVertex { .. }
        | Replacement::BevelVertex { .. }
        | Replacement::SetDim(_)
        | Replacement::SetNote(_) => &[],
    }
}

pub(in crate::change) fn edges(replacement: &Replacement) -> &[String] {
    match replacement {
        Replacement::Trim { edges, .. } => edges,
        Replacement::Extend { bounds, .. } => bounds,
        _ => &[],
    }
}

fn told(err: arc_geom::GeomError) -> String {
    err.to_string()
}

fn pick(x: f64, y: f64) -> Done<Point> {
    if x.is_finite() && y.is_finite() {
        Ok(Point::new(x, y))
    } else {
        Err("a picked point is not a number".to_owned())
    }
}

fn paired(first: Handle, rest: &[Handle]) -> Done<Handle> {
    match rest {
        [second] if *second != first => Ok(*second),
        _ => Err("this edit joins two different entities".to_owned()),
    }
}

fn polyline(shape: Shape) -> Done<Polyline> {
    match shape {
        Shape::Polyline(own) => Ok(own),
        _ => Err("only a polyline has corners to round or bevel".to_owned()),
    }
}

fn level(normal: Vector3) -> bool {
    normal.x.abs() <= 1e-9 && normal.y.abs() <= 1e-9 && normal.z > 0.0
}

fn at(point: Vector3) -> Point {
    Point::new(point.x, point.y)
}

fn shape_of(doc: &CadDocument, handle: Handle) -> Done<Shape> {
    let entity = doc
        .get_entity(handle)
        .ok_or_else(|| format!("handle {:X} is not on the sheet", handle.value()))?;
    let tilted = || {
        format!(
            "{:X} lies on a tilted plane, which this edit cannot change yet",
            handle.value()
        )
    };
    match entity {
        EntityType::Line(own) if level(own.normal) => {
            Ok(Shape::Line(Segment::new(at(own.start), at(own.end))))
        }
        EntityType::Circle(own) if level(own.normal) => Ok(Shape::Circle(Circle {
            center: at(own.center),
            radius: own.radius,
        })),
        EntityType::Arc(own) if level(own.normal) => Ok(Shape::Arc(Arc {
            center: at(own.center),
            radius: own.radius,
            start: own.start_angle,
            end: own.end_angle,
        })),
        EntityType::LwPolyline(own) if level(own.normal) => Ok(Shape::Polyline(Polyline {
            vertices: own
                .vertices
                .iter()
                .map(|vertex| Vertex {
                    at: Point::new(vertex.location.x, vertex.location.y),
                    bulge: vertex.bulge,
                })
                .collect(),
            closed: own.is_closed,
        })),
        EntityType::Polyline2D(own) if fitted(own) => Err(format!(
            "{:X} is a fitted polyline of the old kind, whose drawn curve this edit cannot follow yet",
            handle.value()
        )),
        EntityType::Polyline2D(own) if level(own.normal) => Ok(Shape::Polyline(Polyline {
            vertices: own
                .vertices
                .iter()
                .map(|vertex| Vertex {
                    at: Point::new(vertex.location.x, vertex.location.y),
                    bulge: vertex.bulge,
                })
                .collect(),
            closed: own.flags.is_closed(),
        })),
        EntityType::Line(_)
        | EntityType::Circle(_)
        | EntityType::Arc(_)
        | EntityType::LwPolyline(_)
        | EntityType::Polyline2D(_) => Err(tilted()),
        _ => Err(format!(
            "{:X} is a {}; only lines, circles, arcs and polylines take this edit",
            handle.value(),
            crate::change::facts::kind(entity)
        )),
    }
}

fn shapes(doc: &CadDocument, handles: &[Handle]) -> Done<Vec<Shape>> {
    if handles.is_empty() {
        return Err("this edit needs the edges it stops at".to_owned());
    }
    handles
        .iter()
        .map(|handle| shape_of(doc, *handle))
        .collect()
}

fn same(entity: &EntityType, shape: &Shape) -> bool {
    matches!(
        (entity, shape),
        (EntityType::Line(_), Shape::Line(_))
            | (EntityType::Circle(_), Shape::Circle(_))
            | (EntityType::Arc(_), Shape::Arc(_))
            | (
                EntityType::LwPolyline(_) | EntityType::Polyline2D(_),
                Shape::Polyline(_)
            )
    )
}

fn turn(angle: f64) -> f64 {
    let turned = angle.rem_euclid(TAU);
    if (TAU - turned).abs() <= 1e-12 {
        0.0
    } else {
        turned
    }
}

fn height(entity: &EntityType) -> f64 {
    match entity {
        EntityType::Line(own) => own.start.z,
        EntityType::Circle(own) => own.center.z,
        EntityType::Arc(own) => own.center.z,
        EntityType::LwPolyline(own) => own.elevation,
        EntityType::Polyline2D(own) => own.elevation,
        _ => 0.0,
    }
}

pub(in crate::change) fn fitted(own: &Polyline2D) -> bool {
    let fit = PolylineFlags::CURVE_FIT.bits() | PolylineFlags::SPLINE_FIT.bits();
    own.flags.bits() & fit != 0
}

fn flattened(entity: &mut EntityType) {
    if let EntityType::Polyline2D(old) = entity {
        let mut own = LwPolyline::new();
        own.common = old.common.clone();
        own.elevation = old.elevation;
        own.thickness = old.thickness;
        own.normal = old.normal;
        own.is_closed = old.flags.is_closed();
        own.plinegen = old.flags.bits() & PolylineFlags::LINETYPE_CONTINUOUS.bits() != 0;
        own.vertices = old
            .vertices
            .iter()
            .map(|vertex| {
                let mut made = LwVertex::new(Vector2::new(vertex.location.x, vertex.location.y));
                made.bulge = vertex.bulge;
                made.start_width = vertex.start_width;
                made.end_width = vertex.end_width;
                made
            })
            .collect();
        *entity = EntityType::LwPolyline(own);
    }
}

fn reshape(entity: &mut EntityType, shape: &Shape) {
    flattened(entity);
    let z = height(entity);
    let lifted = |point: Point| Vector3::new(point.x, point.y, z);
    match (entity, shape) {
        (EntityType::Line(own), Shape::Line(line)) => {
            own.start = lifted(line.a);
            own.end = Vector3::new(line.b.x, line.b.y, own.end.z);
        }
        (EntityType::Circle(own), Shape::Circle(circle)) => {
            own.center = lifted(circle.center);
            own.radius = circle.radius;
        }
        (EntityType::Arc(own), Shape::Arc(arc)) => {
            own.center = lifted(arc.center);
            own.radius = arc.radius;
            own.start_angle = turn(arc.start);
            own.end_angle = turn(arc.end);
        }
        (EntityType::LwPolyline(own), Shape::Polyline(poly)) => {
            let was = std::mem::take(&mut own.vertices);
            let mut width = was
                .first()
                .map_or((0.0, 0.0), |vertex| (vertex.start_width, vertex.end_width));
            own.vertices = poly
                .vertices
                .iter()
                .map(|vertex| {
                    let mut made = LwVertex::new(Vector2::new(vertex.at.x, vertex.at.y));
                    made.bulge = vertex.bulge;
                    if let Some(held) = was.iter().find(|old| {
                        (old.location.x - vertex.at.x).hypot(old.location.y - vertex.at.y) <= 1e-9
                    }) {
                        width = (held.start_width, held.end_width);
                    }
                    (made.start_width, made.end_width) = width;
                    made
                })
                .collect();
            own.is_closed = poly.closed;
        }
        _ => {}
    }
}

fn drawn(shape: &Shape) -> EntityType {
    let flat = |point: Point| Vector3::new(point.x, point.y, 0.0);
    match shape {
        Shape::Line(line) => EntityType::Line(Line::from_points(flat(line.a), flat(line.b))),
        Shape::Circle(circle) => {
            EntityType::Circle(Ring::from_center_radius(flat(circle.center), circle.radius))
        }
        Shape::Arc(arc) => EntityType::Arc(Bow::from_center_radius_angles(
            flat(arc.center),
            arc.radius,
            turn(arc.start),
            turn(arc.end),
        )),
        Shape::Polyline(_) => EntityType::LwPolyline(LwPolyline::new()),
    }
}

fn fresh(doc: &mut CadDocument, like: Handle, shape: &Shape) -> Done<Handle> {
    let model = doc
        .get_entity(like)
        .cloned()
        .ok_or_else(|| format!("handle {:X} is not on the sheet", like.value()))?;
    let mut made = match (&model, shape) {
        (EntityType::LwPolyline(_) | EntityType::Polyline2D(_), Shape::Polyline(_)) => {
            let mut like = model.clone();
            flattened(&mut like);
            like
        }
        _ => drawn(shape),
    };
    let mut common = model.common().clone();
    let z = height(&model);
    reshape(&mut made, shape);
    if z != 0.0 && !matches!(made, EntityType::LwPolyline(_)) {
        let lift = |point: &mut Vector3| point.z = z;
        match &mut made {
            EntityType::Line(own) => {
                lift(&mut own.start);
                lift(&mut own.end);
            }
            EntityType::Circle(own) => lift(&mut own.center),
            EntityType::Arc(own) => lift(&mut own.center),
            _ => {}
        }
    }
    common.extended_data = acadrust::xdata::ExtendedData::default();
    *made.common_mut() = common;
    bare(&mut made, doc);
    put(doc, made)
}

fn place(
    doc: &mut CadDocument,
    handle: Handle,
    results: Vec<Shape>,
    grown: &mut Vec<Handle>,
) -> Done<()> {
    let mut results = results.into_iter();
    let first = results.next();
    let kept = first.as_ref().is_some_and(|shape| {
        doc.get_entity(handle)
            .is_some_and(|entity| same(entity, shape))
    });
    match first {
        Some(shape) if kept => {
            if let Some(entity) = doc.get_entity_mut(handle) {
                reshape(entity, &shape);
                entity.common_mut().raw_record = None;
            }
        }
        Some(shape) => {
            grown.push(fresh(doc, handle, &shape)?);
            delete(doc, &Target::Drawn(handle))?;
        }
        None => delete(doc, &Target::Drawn(handle))?,
    }
    for shape in results {
        grown.push(fresh(doc, handle, &shape)?);
    }
    Ok(())
}
