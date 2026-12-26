use acadrust::entities::{
    Arc as Bow, BoundaryEdge, BoundaryPath, BoundaryPathFlags, Circle, EntityType, Hatch,
    HatchPattern, HatchPatternLine, HatchPatternType, Line as Segment, LwPolyline, LwVertex,
    PolylineEdge, Text,
};
use acadrust::types::Vector2;
use acadrust::{CadDocument, Vector3};
use arc_geom::sheet::ops::Item;

use super::super::patterns::iso;
use super::Done;
use super::finite;
use super::more::drawn;
use super::style::{layer_named, looked};
use crate::change::sizes::dimension;

const TEXT_WIDTH: f64 = 0.8;
const TEXT_LEAN: f64 = 15.0;

pub(super) fn pairs(flat: &[f64]) -> Done<Vec<Vector2>> {
    finite(flat)?;
    let (pairs, rest) = flat.as_chunks::<2>();
    if !rest.is_empty() {
        return Err("points come as x, y pairs".to_owned());
    }
    Ok(pairs.iter().map(|[x, y]| Vector2::new(*x, *y)).collect())
}

pub(super) fn spot_of(flat: &[f64]) -> Done<Vector3> {
    match pairs(flat)?.as_slice() {
        [at] => Ok(Vector3::new(at.x, at.y, 0.0)),
        _ => Err("a centre or a place is one x, y pair".to_owned()),
    }
}

fn polyline(points: &[Vector2], bulges: Option<&[f64]>) -> Done<LwPolyline> {
    if points.len() < 2 {
        return Err("a polyline needs two points or more".to_owned());
    }
    if let Some(bulges) = bulges {
        finite(bulges)?;
        if bulges.len() != points.len() {
            return Err("a polyline has one bulge per point".to_owned());
        }
    }
    let mut made = LwPolyline::new();
    for (at, point) in points.iter().enumerate() {
        let mut vertex = LwVertex::new(*point);
        vertex.bulge = bulges
            .and_then(|bulges| bulges.get(at))
            .copied()
            .unwrap_or(0.0);
        made.add_vertex(vertex);
    }
    Ok(made)
}

fn pattern(name: &str, angle: f64, scale: f64) -> Done<HatchPattern> {
    let upper = name.trim().to_uppercase();
    let strokes = iso(&upper).ok_or_else(|| format!("hatch pattern {name} is unknown"))?;
    let (sin, cos) = angle.to_radians().sin_cos();
    let turn = |[x, y]: [f64; 2]| {
        Vector2::new(
            cos.mul_add(x, -sin * y) * scale,
            sin.mul_add(x, cos * y) * scale,
        )
    };
    let mut made = HatchPattern::new(upper);
    for stroke in strokes {
        made.add_line(HatchPatternLine {
            angle: (stroke.angle + angle).to_radians(),
            base_point: turn(stroke.base),
            offset: turn(stroke.offset),
            dash_lengths: stroke.dashes.iter().map(|dash| dash * scale).collect(),
        });
    }
    Ok(made)
}

fn filled(loops: &[Vec<f64>], name: &str, angle: Option<f64>, scale: Option<f64>) -> Done<Hatch> {
    let (angle, scale) = (angle.unwrap_or(0.0), scale.unwrap_or(1.0));
    finite(&[angle, scale])?;
    if scale <= 0.0 {
        return Err("a hatch scale must be more than 0".to_owned());
    }
    let mut hatch = if name.trim().eq_ignore_ascii_case("SOLID") {
        Hatch::solid()
    } else {
        let mut own = Hatch::with_pattern(pattern(name, angle, scale)?);
        own.is_solid = false;
        own.pattern_type = HatchPatternType::Predefined;
        own.pattern_angle = angle.to_radians();
        own.pattern_scale = scale;
        own
    };
    if loops.is_empty() {
        return Err("a hatch needs a boundary".to_owned());
    }
    for (at, ring) in loops.iter().enumerate() {
        let mut points = pairs(ring)?;
        let closing = points.len() > 1
            && points
                .first()
                .zip(points.last())
                .is_some_and(|(a, b)| (a.x - b.x).abs() <= 1e-9 && (a.y - b.y).abs() <= 1e-9);
        if closing {
            points.pop();
        }
        let twice: f64 = points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .map(|(a, b)| a.x.mul_add(b.y, -(b.x * a.y)))
            .sum();
        if points.len() < 3 || twice.abs() <= 1e-12 {
            return Err("a hatch boundary needs three corners that enclose an area".to_owned());
        }
        let bits = if at == 0 { 1 | 2 } else { 2 };
        let mut path = BoundaryPath::new();
        path.flags = BoundaryPathFlags::from_bits(bits);
        path.edges
            .push(BoundaryEdge::Polyline(PolylineEdge::new(points, true)));
        hatch.add_path(path);
    }
    hatch.is_associative = false;
    Ok(hatch)
}

pub(super) fn shaped(doc: &CadDocument, item: &Item) -> Done<EntityType> {
    Ok(match item {
        Item::Line { p, .. } => match pairs(p)?.as_slice() {
            [a, b] => EntityType::Line(Segment::from_points(
                Vector3::new(a.x, a.y, 0.0),
                Vector3::new(b.x, b.y, 0.0),
            )),
            _ => return Err("a line is two x, y pairs".to_owned()),
        },
        Item::Poly { p, b, z, .. } => {
            let mut made = polyline(&pairs(p)?, b.as_deref())?;
            made.is_closed = *z;
            EntityType::LwPolyline(made)
        }
        Item::Rect { p, .. } => match pairs(p)?.as_slice() {
            [a, b] => {
                let corners = [*a, Vector2::new(b.x, a.y), *b, Vector2::new(a.x, b.y)];
                {
                    let mut made = polyline(&corners, None)?;
                    made.is_closed = true;
                    EntityType::LwPolyline(made)
                }
            }
            _ => return Err("a rectangle is two corner pairs".to_owned()),
        },
        Item::Circle { p, r, .. } => {
            finite(&[*r])?;
            if *r <= 0.0 {
                return Err("a circle needs a radius more than 0".to_owned());
            }
            EntityType::Circle(Circle::from_center_radius(spot_of(p)?, *r))
        }
        Item::Arc { p, r, a, .. } => {
            finite(&[*r])?;
            finite(a)?;
            let [start, end] = a.as_slice() else {
                return Err("an arc has a start and an end angle".to_owned());
            };
            if *r <= 0.0 {
                return Err("an arc needs a radius more than 0".to_owned());
            }
            EntityType::Arc(Bow::from_center_radius_angles(
                spot_of(p)?,
                *r,
                start.to_radians(),
                end.to_radians(),
            ))
        }
        Item::Text { p, s, ht, ro, .. } => {
            let rotation = ro.unwrap_or(0.0);
            finite(&[*ht, rotation])?;
            if *ht <= 0.0 {
                return Err("text needs a height more than 0".to_owned());
            }
            if s.trim().is_empty() {
                return Err("text needs letters".to_owned());
            }
            let mut text = Text::with_value(s.clone(), spot_of(p)?).with_height(*ht);
            text.rotation = rotation.to_radians();
            text.width_factor = TEXT_WIDTH;
            text.oblique_angle = TEXT_LEAN.to_radians();
            doc.header
                .current_text_style_name
                .clone_into(&mut text.style);
            EntityType::Text(text)
        }
        Item::Hatch { ls, pn, an, sc, .. } => {
            EntityType::Hatch(Box::new(filled(ls, pn, *an, *sc)?))
        }
        Item::Dimension { .. }
        | Item::Ellipse { .. }
        | Item::Insert { .. }
        | Item::Words { .. }
        | Item::Leader { .. } => {
            return Err("this item is drawn in its own way".to_owned());
        }
    })
}

pub(super) struct Kept<'a> {
    pub(super) block: Option<&'a str>,
    pub(super) look: Option<&'a str>,
    pub(super) text: &'a str,
    pub(super) scale: f64,
}

pub(super) fn size_of(
    doc: &mut CadDocument,
    item: &Item,
    kept: &Kept<'_>,
) -> Done<Option<EntityType>> {
    let Item::Dimension {
        look,
        p,
        at,
        dm,
        ro,
    } = item
    else {
        return Ok(None);
    };
    let layer = layer_named(doc, &look.layer)?;
    let style = doc.header.current_text_style_name.clone();
    let dimstyle = dimension::look_for(doc, kept.look);
    let asked = dimension::Asked {
        p,
        at,
        measure: *dm,
        turn: *ro,
        layer: &layer,
        style: &style,
        look: &dimstyle,
        text: kept.text,
        scale: kept.scale,
    };
    dimension::sized(doc, &asked, kept.block).map(Some)
}

pub(super) fn made(doc: &mut CadDocument, item: &Item, scale: f64) -> Done<EntityType> {
    let kept = Kept {
        block: None,
        look: None,
        text: "",
        scale,
    };
    let mut entity = match size_of(doc, item, &kept)? {
        Some(size) => size,
        None => match drawn(doc, item, scale)? {
            Some(own) => own,
            None => shaped(doc, item)?,
        },
    };
    looked(doc, &mut entity, item.look())?;
    Ok(entity)
}

pub(super) fn points_of(item: &Item) -> Vec<[f64; 2]> {
    let flat: Vec<f64> = match item {
        Item::Hatch { ls, .. } => ls.iter().flatten().copied().collect(),
        Item::Dimension { p, at, .. } => p.iter().chain(at).copied().collect(),
        Item::Circle { p, r, .. } => match p.as_slice() {
            [x, y] => vec![x - r, *y, x + r, *y, *x, y - r, *x, y + r],
            _ => p.clone(),
        },
        Item::Arc { p, r, a, .. } => match (p.as_slice(), a.as_slice()) {
            ([x, y], [start, end]) => {
                let sweep = (end - start).rem_euclid(360.0);
                let inside = |angle: f64| (angle - start).rem_euclid(360.0) <= sweep;
                [*start, *end, 0.0, 90.0, 180.0, 270.0]
                    .into_iter()
                    .enumerate()
                    .filter(|(at, angle)| *at < 2 || inside(*angle))
                    .flat_map(|(_, angle)| {
                        let turn = angle.to_radians();
                        [r.mul_add(turn.cos(), *x), r.mul_add(turn.sin(), *y)]
                    })
                    .collect()
            }
            _ => p.clone(),
        },
        Item::Ellipse { p, m, q, .. } => match (p.as_slice(), m.as_slice()) {
            ([x, y], [mx, my]) => {
                let reach = [mx.hypot(my * q), my.hypot(mx * q)];
                vec![x - reach[0], y - reach[1], x + reach[0], y + reach[1]]
            }
            _ => p.clone(),
        },
        Item::Line { p, .. }
        | Item::Insert { p, .. }
        | Item::Words { p, .. }
        | Item::Leader { p, .. }
        | Item::Poly { p, .. }
        | Item::Rect { p, .. }
        | Item::Text { p, .. } => p.clone(),
    };
    flat.as_chunks::<2>().0.to_vec()
}

#[cfg(test)]
#[path = "shape.test.rs"]
mod tests;
