use acadrust::entities::EntityType;
use acadrust::types::{Transform, Vector2};
use acadrust::{CadDocument, Handle, Vector3};
use arc_design::Value;

use super::find::Target;
use super::want::{
    Done, block, colour, flag, layer, linetype, long, plain, point, points, size, style, text,
    turn, weight,
};
use crate::change::line::shape::flat;
use crate::change::sizes::resize::{Wish, resize};
use crate::change::sizes::size::drawn;

pub(super) type Given = Vec<(String, Value)>;

pub(super) fn spot(entity: &EntityType) -> Option<Vector3> {
    Some(match entity {
        EntityType::Circle(own) => own.center,
        EntityType::Arc(own) => own.center,
        EntityType::Ellipse(own) => own.center,
        EntityType::Text(own) => anchored(own),
        EntityType::MText(own) => own.insertion_point,
        EntityType::AttributeEntity(own) => own.insertion_point,
        EntityType::AttributeDefinition(own) => own.insertion_point,
        EntityType::Tolerance(own) => own.insertion_point,
        EntityType::Insert(own) => own.insert_point,
        EntityType::Point(own) => own.location,
        EntityType::Viewport(own) => own.center,
        EntityType::XLine(own) => own.base_point,
        EntityType::Ray(own) => own.base_point,
        _ => return None,
    })
}

fn angle(entity: &EntityType) -> Option<f64> {
    Some(match entity {
        EntityType::Text(own) => own.rotation,
        EntityType::MText(own) => own.rotation,
        EntityType::AttributeEntity(own) => own.rotation,
        EntityType::AttributeDefinition(own) => own.rotation,
        EntityType::Insert(own) => own.rotation,
        EntityType::XLine(own) => flat(own.direction).angle(),
        EntityType::Ray(own) => flat(own.direction).angle(),
        _ => return None,
    })
}

fn common(entity: &mut EntityType, name: &str, value: &Value, doc: &CadDocument) -> Done<bool> {
    let own = entity.common_mut();
    match name {
        "layer" => {
            own.layer = layer(doc, text(name, value)?)?;
            own.layer_handle = None;
        }
        "color" => {
            own.color = colour(value)?;
            (own.color_name, own.color_book_handle) = (None, None);
        }
        "linetype" => {
            own.linetype = linetype(doc, text(name, value)?)?;
            own.linetype_handle = None;
        }
        "weight" => own.line_weight = weight(value)?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn place(entity: &mut EntityType, name: &str, value: &Value) -> Done<bool> {
    let Some(at) = spot(entity) else {
        return Ok(false);
    };
    let to = match name {
        "at" => point(name, value)?,
        "x" => Vector3::new(long(name, value)?, at.y, 0.0),
        "y" => Vector3::new(at.x, long(name, value)?, 0.0),
        _ => return Ok(false),
    };
    let by = Vector3::new(to.x - at.x, to.y - at.y, 0.0);
    entity.as_entity_mut().translate(by);
    Ok(true)
}

fn write(entity: &mut EntityType, value: &str) -> bool {
    let held = match entity {
        EntityType::Text(own) => &mut own.value,
        EntityType::MText(own) => &mut own.value,
        EntityType::AttributeEntity(own) => {
            if let Some(inner) = &mut own.embedded_mtext {
                value.clone_into(&mut inner.value);
            }
            &mut own.value
        }
        EntityType::AttributeDefinition(own) => &mut own.default_value,
        EntityType::Tolerance(own) => &mut own.text,
        EntityType::MultiLeader(own) => &mut own.context.text_string,
        _ => return false,
    };
    value.clone_into(held);
    true
}

fn own(entity: &mut EntityType, name: &str, value: &Value, doc: &CadDocument) -> Done<bool> {
    if name == "text" {
        return Ok(write(entity, text(name, value)?));
    }
    if let ("angle", Some(now), Some(at)) = (name, angle(entity), spot(entity)) {
        let by = turn(name, value)? - now;
        let way = Transform::from_rotation_with_origin(Vector3::UNIT_Z, by, at);
        entity.as_entity_mut().apply_transform(&way);
        return Ok(true);
    }
    match (entity, name) {
        (EntityType::Line(own), "from") => own.start = point(name, value)?,
        (EntityType::Line(own), "to") => own.end = point(name, value)?,
        (EntityType::Circle(own), "d") => own.radius = size(name, value)? / 2.0,
        (EntityType::Circle(own), "r") => own.radius = size(name, value)?,
        (EntityType::Arc(own), "d") => own.radius = size(name, value)? / 2.0,
        (EntityType::Arc(own), "r") => own.radius = size(name, value)?,
        (EntityType::Arc(own), "start") => own.start_angle = turn(name, value)?,
        (EntityType::Arc(own), "end") => own.end_angle = turn(name, value)?,
        (EntityType::Text(own), "height") => own.height = size(name, value)?,
        (EntityType::MText(own), "height") => own.height = size(name, value)?,
        (EntityType::AttributeEntity(own), "height") => own.height = size(name, value)?,
        (EntityType::AttributeDefinition(own), "height") => own.height = size(name, value)?,
        (EntityType::MText(own), "width") => own.rectangle_width = long(name, value)?,
        (EntityType::Text(own), "style") => own.style = style(doc, text(name, value)?)?,
        (EntityType::MText(own), "style") => own.style = style(doc, text(name, value)?)?,
        (EntityType::LwPolyline(own), "closed") => own.is_closed = flag(name, value)?,
        (EntityType::LwPolyline(own), "width") => own.constant_width = long(name, value)?,
        (EntityType::LwPolyline(own), "points") => {
            let spots = points(name, value)?;
            let level = |at: &Vector3| Vector2::new(at.x, at.y);
            if spots.len() == own.vertices.len() {
                for (vertex, at) in own.vertices.iter_mut().zip(&spots) {
                    vertex.location = level(at);
                }
            } else {
                let fresh = spots
                    .iter()
                    .map(level)
                    .map(acadrust::entities::LwVertex::new);
                own.vertices = fresh.collect();
            }
        }
        (EntityType::Leader(own), "points") => own.vertices = points(name, value)?,
        (EntityType::Insert(own), "block") => own.block_name = block(doc, text(name, value)?)?,
        (EntityType::Insert(own), "scale") => {
            let by = plain(name, value)? / own.x_scale();
            if !by.is_finite() || by <= 0.0 {
                return Err("`scale` must be more than 0".to_owned());
            }
            let grow = Vector3::new(by, by, by);
            let grow = Transform::from_scaling_with_origin(grow, own.insert_point);
            acadrust::Entity::apply_transform(own, &grow);
        }
        (EntityType::Hatch(own), "angle") => own.set_pattern_angle(turn(name, value)?),
        (EntityType::Hatch(own), "scale") => {
            let by = plain(name, value)?;
            if by <= 0.0 {
                return Err("`scale` must be more than 0".to_owned());
            }
            own.set_pattern_scale(by);
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn fixed(kind: &str, name: &str) -> String {
    let why = match (kind, name) {
        ("line", "length" | "angle") => "; set `from` and `to`, or use `move` with `turn`",
        ("size", "style") => "; its picture would have to be drawn again by a CAD program",
        (_, "shown") => "; set `text`",
        _ => "",
    };
    format!("`{name}` of a {kind} cannot be set{why}")
}

pub(super) fn dress(
    entity: &mut EntityType,
    name: &str,
    value: &Value,
    doc: &CadDocument,
) -> Done<()> {
    let set = common(entity, name, value, doc)?
        || place(entity, name, value)?
        || own(entity, name, value, doc)?;
    if set {
        Ok(())
    } else {
        Err(fixed(super::facts::kind(entity), name))
    }
}

fn drawing(doc: &mut CadDocument, handle: Handle, given: &Given) -> Done<()> {
    let Some(mut entity) = doc.get_entity(handle).cloned() else {
        return Err("it was deleted before".to_owned());
    };
    let sized = matches!(entity, EntityType::Dimension(_));
    let mut wish = Wish::default();
    for (name, value) in given {
        match name.as_str() {
            "from" if sized => wish.from = Some(point(name, value)?),
            "to" if sized => wish.to = Some(point(name, value)?),
            "line" if sized => wish.line = Some(point(name, value)?),
            "value" if sized => wish.value = Some(size(name, value)?),
            "text" if sized => wish.text = Some(text(name, value)?.to_owned()),
            _ => dress(&mut entity, name, value, doc)?,
        }
    }
    if let Some(held) = doc.get_entity_mut(handle) {
        *held = entity;
    }
    if wish.any() {
        resize(doc, handle, wish)?;
    }
    Ok(())
}

fn inner(doc: &mut CadDocument, target: &Target, given: &Given) -> Done<()> {
    let (Target::Attribute(handle, _) | Target::Cell(handle, ..)) = target else {
        return Ok(());
    };
    let Some(mut entity) = doc.get_entity(*handle).cloned() else {
        return Err("it was deleted before".to_owned());
    };
    let mut picture: Option<(Handle, String, String)> = None;
    match (&mut entity, target) {
        (EntityType::Insert(insert), Target::Attribute(_, at)) => {
            if let Some(held) = insert.attributes.get_mut(*at) {
                let mut own = EntityType::AttributeEntity(held.clone());
                for (name, value) in given {
                    dress(&mut own, name, value, doc)?;
                }
                if let EntityType::AttributeEntity(own) = own {
                    *held = own;
                }
            }
        }
        (EntityType::Table(table), Target::Cell(_, row, column)) => {
            let record = table.block_record_handle;
            let held = table.rows.get_mut(*row);
            let held = held.and_then(|row| row.cells.get_mut(*column));
            let held = held.and_then(|cell| cell.contents.first_mut());
            for (name, value) in given {
                if name != "text" {
                    return Err(fixed("cell", name));
                }
                let new = text(name, value)?.to_owned();
                if let Some(content) = held.as_deref() {
                    let old = super::facts::bare(&content.value.text);
                    picture = record.map(|record| (record, old, new));
                }
            }
            if let (Some(content), Some((_, _, new))) = (held, &picture) {
                content.value.text.clone_from(new);
                content.value.formatted_value.clone_from(new);
            }
        }
        _ => {}
    }
    if let Some(held) = doc.get_entity_mut(*handle) {
        *held = entity;
    }
    if let Some((record, old, new)) = picture {
        let drawn: Vec<Handle> = doc
            .entities()
            .filter(|own| own.common().owner_handle == record)
            .filter(|own| drawn(own).is_some_and(|text| super::facts::bare(text) == old))
            .map(|own| own.common().handle)
            .collect();
        let [only] = drawn.as_slice() else {
            return Err("the picture of this table holds that text more than once, or not at all, so the cell cannot be changed safely".to_owned());
        };
        if let Some(held) = doc.get_entity_mut(*only) {
            crate::change::sizes::size::write(held, new);
        }
    }
    Ok(())
}

pub(super) fn set(doc: &mut CadDocument, target: &Target, given: &Given) -> Done<()> {
    match target {
        Target::Drawn(handle) => drawing(doc, *handle, given),
        Target::Balloon(key) => crate::change::text::balloon::dress(doc, *key, given),
        Target::Attribute(..) | Target::Cell(..) => inner(doc, target, given),
        Target::Layer(_) | Target::Style(_) | Target::Block(_) => {
            super::rename::set(doc, target, given)
        }
    }
}

pub(super) fn anchored(text: &acadrust::entities::Text) -> Vector3 {
    use acadrust::entities::{TextHorizontalAlignment, TextVerticalAlignment};
    let plain = text.horizontal_alignment == TextHorizontalAlignment::Left
        && text.vertical_alignment == TextVerticalAlignment::Baseline;
    match text.alignment_point {
        Some(aligned) if !plain => aligned,
        _ => text.insertion_point,
    }
}
