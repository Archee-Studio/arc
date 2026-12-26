use std::f64::consts::{PI, TAU};

use acadrust::entities::{
    Arc, BoundaryEdge, Circle, Ellipse, EllipticArcEdge, EntityType, Line, LwPolyline, LwVertex,
};
use acadrust::types::{Transform, Vector2};
use acadrust::{CadDocument, Vector3};

use super::curve::{Curve, Round, Spot};
use super::path::{Part, Path};
use crate::change::facts::kind;
use crate::change::text::callout::Held;
use crate::change::want::Done;

const FAR: f64 = 1e8;

pub(in crate::change) const fn flat(at: Vector3) -> Spot {
    Spot::new(at.x, at.y)
}

pub(in crate::change) const fn tall(at: Spot, z: f64) -> Vector3 {
    Vector3::new(at.x, at.y, z)
}

pub(in crate::change) fn bulged(a: Spot, b: Spot, bulge: f64) -> Curve {
    if bulge.abs() < 1e-12 {
        return Curve::Line(a, b);
    }
    let way = b - a;
    let square = bulge * bulge;
    let at = (a + b) * 0.5 + way.left() * ((1.0 - square) / (4.0 * bulge));
    let r = way.long() * (1.0 + square) / (4.0 * bulge.abs());
    Curve::Round(Round::circle(at, r, (a - at).angle(), 4.0 * bulge.atan()))
}

type Knot = (Spot, f64, (f64, f64));

fn chain(spots: &[Knot], back: Option<&Knot>) -> Option<Path> {
    let closed = back.is_some();
    let next = spots.iter().skip(1).chain(back);
    let parts: Vec<Part> = spots
        .iter()
        .zip(next)
        .filter(|(a, b)| a.0.far(b.0) > 1e-9)
        .map(|(a, b)| Part {
            curve: bulged(a.0, b.0, a.1),
            wide: a.2,
        })
        .collect();
    (!parts.is_empty()).then_some(Path { parts, closed })
}

pub(in crate::change) fn outline(entity: &EntityType) -> Option<Path> {
    let side = |normal: Vector3| if normal.z < 0.0 { -1.0 } else { 1.0 };
    let turned = |at: Vector3, side: f64| Spot::new(at.x * side, at.y);
    let ring = |at: Vector3, r: f64, normal: Vector3, from: f64, sweep: f64| {
        let side = side(normal);
        let from = if side < 0.0 { PI - from - sweep } else { from };
        Path::of(Curve::Round(Round::circle(
            turned(at, side),
            r,
            from,
            sweep,
        )))
    };
    let reach = |at: Vector3, way: Vector3, back: f64| {
        let (at, way) = (flat(at), flat(way));
        Path::of(Curve::Line(at - way * back, at + way * FAR))
    };
    Some(match entity {
        EntityType::XLine(own) => reach(own.base_point, own.direction, FAR),
        EntityType::Ray(own) => reach(own.base_point, own.direction, 0.0),
        EntityType::Line(own) => {
            let (a, b) = (flat(own.start), flat(own.end));
            if a.far(b) < 1e-9 {
                return None;
            }
            Path::of(Curve::Line(a, b))
        }
        EntityType::Circle(own) => ring(own.center, own.radius, own.normal, 0.0, TAU),
        EntityType::Arc(own) => {
            let sweep = (own.end_angle - own.start_angle).rem_euclid(TAU);
            let sweep = if sweep < 1e-12 { TAU } else { sweep };
            ring(own.center, own.radius, own.normal, own.start_angle, sweep)
        }
        EntityType::Ellipse(own) => {
            let major = flat(own.major_axis);
            let sweep = (own.end_parameter - own.start_parameter).rem_euclid(TAU);
            let sweep = if sweep < 1e-9 { TAU } else { sweep };
            let side = side(own.normal);
            Path::of(Curve::Round(Round {
                at: flat(own.center),
                major,
                minor: major.left() * own.minor_axis_ratio,
                from: if side < 0.0 {
                    -own.start_parameter - sweep
                } else {
                    own.start_parameter
                },
                sweep,
            }))
        }
        EntityType::LwPolyline(own) => {
            let side = side(own.normal);
            let spots: Vec<_> = own
                .vertices
                .iter()
                .map(|one| {
                    (
                        Spot::new(one.location.x * side, one.location.y),
                        one.bulge * side,
                        (one.start_width, one.end_width),
                    )
                })
                .collect();
            chain(&spots, spots.first().filter(|_| own.is_closed))?
        }
        EntityType::Polyline2D(own) => {
            let side = side(own.normal);
            let spots: Vec<_> = own
                .vertices
                .iter()
                .map(|one| (turned(one.location, side), one.bulge * side, (0.0, 0.0)))
                .collect();
            chain(&spots, spots.first().filter(|_| own.is_closed()))?
        }
        _ => return None,
    })
}

pub(in crate::change) fn editable(entity: &EntityType, act: &str) -> Done<Path> {
    let path = match entity {
        EntityType::Polyline2D(_) | EntityType::XLine(_) | EntityType::Ray(_) => None,
        _ => outline(entity),
    };
    path.ok_or_else(|| {
        let word = kind(entity);
        format!("`{act}` works on a line, arc, circle, ellipse or polyline, not on this {word}")
    })
}

fn wrapped(angle: f64) -> f64 {
    let own = angle.rem_euclid(TAU);
    if TAU - own < 1e-12 { 0.0 } else { own }
}

fn bent(curve: &Curve, like: &EntityType) -> EntityType {
    let common = like.common().clone();
    match curve {
        Curve::Line(a, b) => {
            let z = height(like);
            let mut own = Line::from_points(tall(*a, z), tall(*b, z));
            own.common = common;
            EntityType::Line(own)
        }
        Curve::Round(round) => {
            let (from, sweep) = if round.sweep < 0.0 {
                (round.from + round.sweep, -round.sweep)
            } else {
                (round.from, round.sweep)
            };
            let at = tall(round.at, height(like));
            let Some(r) = round.radius() else {
                let mut own = Ellipse::from_center_axes(
                    at,
                    tall(round.major, 0.0),
                    round.minor.long() / round.major.long(),
                );
                own.common = common;
                if !round.full() {
                    own.start_parameter = wrapped(from);
                    own.end_parameter = own.start_parameter + sweep;
                }
                return EntityType::Ellipse(own);
            };
            if round.full() {
                let mut own = Circle::from_center_radius(at, r);
                own.common = common;
                return EntityType::Circle(own);
            }
            let lead = round.major.angle();
            let start = wrapped(from + lead);
            let end = wrapped(from + lead + sweep);
            let mut own = Arc::from_center_radius_angles(at, r, start, end);
            own.common = common;
            EntityType::Arc(own)
        }
    }
}

fn height(entity: &EntityType) -> f64 {
    let side = |z: f64, normal: Vector3| if normal.z < 0.0 { -z } else { z };
    match entity {
        EntityType::Line(own) => own.start.z,
        EntityType::Circle(own) => side(own.center.z, own.normal),
        EntityType::Arc(own) => side(own.center.z, own.normal),
        EntityType::Ellipse(own) => own.center.z,
        EntityType::LwPolyline(own) => side(own.elevation, own.normal),
        _ => 0.0,
    }
}

pub(in crate::change) fn single(curve: &Curve, like: &EntityType) -> EntityType {
    bent(curve, like)
}

pub(in crate::change) fn drawn(path: &Path, like: &EntityType) -> Option<EntityType> {
    let EntityType::LwPolyline(old) = like else {
        return path.parts.first().map(|part| bent(&part.curve, like));
    };
    let vertex = |at: Spot, bulge: f64, wide: (f64, f64)| LwVertex {
        start_width: wide.0,
        end_width: wide.1,
        ..LwVertex::with_bulge(Vector2::new(at.x, at.y), bulge)
    };
    let mut vertices: Vec<LwVertex> = path
        .parts
        .iter()
        .map(|part| {
            let bulge = match &part.curve {
                Curve::Line(..) => 0.0,
                Curve::Round(round) => (round.sweep / 4.0).tan(),
            };
            vertex(part.curve.at(0.0), bulge, part.wide)
        })
        .collect();
    if !path.closed {
        let last = path.parts.last()?;
        vertices.push(vertex(last.curve.at(1.0), 0.0, (last.wide.1, last.wide.1)));
    }
    Some(EntityType::LwPolyline(LwPolyline {
        vertices,
        is_closed: path.closed,
        elevation: height(like),
        normal: Vector3::UNIT_Z,
        ..old.clone()
    }))
}

fn ovals(entity: &mut EntityType) -> impl Iterator<Item = &mut EllipticArcEdge> {
    let paths = match entity {
        EntityType::Hatch(own) => own.paths.as_mut_slice(),
        _ => &mut [],
    };
    let edges = paths.iter_mut().flat_map(|path| &mut path.edges);
    edges.filter_map(|edge| match edge {
        BoundaryEdge::EllipticArc(own) => Some(own),
        _ => None,
    })
}

pub(in crate::change) fn turn(entity: &mut EntityType, way: &Transform) {
    let x = way.apply_rotation(Vector3::UNIT_X);
    let y = way.apply_rotation(Vector3::UNIT_Y);
    if x.cross(&y).z < 0.0 {
        let spans: Vec<(f64, f64)> = ovals(entity)
            .map(|own| (own.start_angle, own.end_angle))
            .collect();
        let held = match entity {
            EntityType::MultiLeader(own) => Some(Held::of(own)),
            _ => None,
        };
        entity.apply_mirror(way);
        if let (Some(held), EntityType::MultiLeader(own)) = (held, &mut *entity) {
            held.keep_readable(own);
        }
        for (own, (start, end)) in ovals(entity).zip(spans) {
            (own.start_angle, own.end_angle) = (start, end);
        }
    } else {
        entity.as_entity_mut().apply_transform(way);
    }
}

fn boxed(entity: &EntityType) -> Vec<Path> {
    let area = entity.as_entity().bounding_box();
    let (low, high) = (flat(area.min), flat(area.max));
    let ring = [
        low,
        Spot::new(high.x, low.y),
        high,
        Spot::new(low.x, high.y),
    ];
    let ring: Vec<_> = ring.iter().map(|at| (*at, 0.0, (0.0, 0.0))).collect();
    chain(&ring, ring.first()).into_iter().collect()
}

pub(in crate::change) fn traced(entity: &EntityType, doc: &CadDocument, deep: u8) -> Vec<Path> {
    if let Some(path) = outline(entity) {
        return vec![path];
    }
    match entity {
        EntityType::Dimension(own) => {
            let drawn = doc.entities_in_block(&own.base().block_name);
            let drawn = drawn.flat_map(|held| traced(held, doc, deep.saturating_sub(1)));
            let drawn: Vec<Path> = drawn.collect();
            if !drawn.is_empty() {
                return drawn;
            }
            let line = flat(own.definition_point());
            let Some((from, to)) = crate::change::facts::ends(own) else {
                return Vec::new();
            };
            let spots = [flat(from), line, flat(to)].map(|at| (at, 0.0, (0.0, 0.0)));
            chain(&spots, None).into_iter().collect()
        }
        EntityType::Insert(own) if deep > 0 => {
            let record = doc.block_records.get(&own.block_name);
            let head = record.and_then(|record| doc.get_entity(record.block_entity_handle));
            let base = match head {
                Some(EntityType::Block(head)) => head.base_point,
                _ => Vector3::ZERO,
            };
            let size = Vector3::new(own.x_scale(), own.y_scale(), own.z_scale());
            let way = Transform::from_translation(own.insert_point)
                .compose(&Transform::from_rotation(Vector3::UNIT_Z, own.rotation))
                .compose(&Transform::from_scaling(size))
                .compose(&Transform::from_translation(base * -1.0));
            let held = doc.entities_in_block(&own.block_name).filter(|held| {
                !crate::change::facts::marker(held)
                    && !matches!(held, EntityType::AttributeDefinition(_))
            });
            let words = own.attributes.iter().cloned();
            let words = words.flat_map(|own| boxed(&EntityType::AttributeEntity(own)));
            held.flat_map(|held| {
                let mut held = held.clone();
                turn(&mut held, &way);
                traced(&held, doc, deep - 1)
            })
            .chain(words)
            .collect()
        }
        EntityType::Text(_)
        | EntityType::MText(_)
        | EntityType::AttributeEntity(_)
        | EntityType::AttributeDefinition(_)
        | EntityType::Tolerance(_)
        | EntityType::Viewport(_)
        | EntityType::Table(_) => boxed(entity),
        EntityType::Insert(_) => Vec::new(),
        _ => {
            let parts = entity.flatten();
            parts.iter().filter_map(outline).collect()
        }
    }
}
