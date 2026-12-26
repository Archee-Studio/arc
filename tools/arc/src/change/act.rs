use acadrust::entities::{Arc, Circle, EntityType, Insert, Line, LwPolyline, Text};
use acadrust::objects::ObjectType;
use acadrust::types::{Transform, Vector2};
use acadrust::{BlockRecord, CadDocument, Handle, Vector3};
use arc_design::Value;

use super::find::Target;
use super::give::{Given, dress};
use super::want::{Done, block, plain, point, points, size, text, turn};
use crate::change::line::edge::{axis, beside};
use crate::change::line::shape::{tall, turn as turned};
use crate::change::sizes::resize::shift;

pub(super) fn taken<'v>(given: &'v Given, name: &str) -> Option<&'v Value> {
    let held = given.iter().find(|(own, _)| own == name);
    held.map(|(_, value)| value)
}

pub(super) fn only(given: &Given, known: &[&str], act: &str) -> Done<()> {
    let odd = given
        .iter()
        .find(|(name, _)| !known.contains(&name.as_str()));
    odd.map_or(Ok(()), |(name, _)| {
        Err(format!(
            "`{act}` has no `{name}`; it takes {}",
            known.join(", ")
        ))
    })
}

fn way(given: &Given, times: f64) -> Done<Transform> {
    let by = taken(given, "by").map(|own| point("by", own)).transpose()?;
    let angle = taken(given, "turn")
        .map(|own| turn("turn", own))
        .transpose()?;
    let scale = taken(given, "scale")
        .map(|own| plain("scale", own))
        .transpose()?;
    let about = taken(given, "about")
        .map(|own| point("about", own))
        .transpose()?;
    if about.is_none() && (angle.is_some() || scale.is_some()) {
        return Err(
            "`turn` and `scale` need `about`, the point that stays, as in `about = c.at`"
                .to_owned(),
        );
    }
    if scale.is_some_and(|scale| scale <= 0.0) {
        return Err("`scale` must be more than 0".to_owned());
    }
    let about = about.unwrap_or(Vector3::ZERO);
    let mut transform = Transform::identity();
    if let Some(scale) = scale {
        let grow = scale.powf(times);
        let grow = Vector3::new(grow, grow, grow);
        transform = transform.compose(&Transform::from_scaling_with_origin(grow, about));
    }
    if let Some(angle) = angle {
        let turned = Transform::from_rotation_with_origin(Vector3::UNIT_Z, angle * times, about);
        transform = turned.compose(&transform);
    }
    if let Some(by) = by {
        transform = Transform::from_translation(by * times).compose(&transform);
    }
    Ok(transform)
}

pub(super) fn bodily(target: &Target) -> Done<Handle> {
    match target {
        Target::Drawn(handle) => Ok(*handle),
        Target::Attribute(..) => Err(
            "an attribute goes where its insert goes; `set` its `at`, or move the insert"
                .to_owned(),
        ),
        Target::Cell(..) => Err("a cell stays in its table".to_owned()),
        _ => Err("a layer, a style or a block has no place".to_owned()),
    }
}

fn known(entity: &EntityType) -> Done<()> {
    let EntityType::Unknown(own) = entity else {
        return Ok(());
    };
    let name = own.dxf_name.to_lowercase();
    Err(format!(
        "this {name} stays as it is: Arc cannot read where it lies, so it cannot move or copy it; leave such objects out with `where` and kind != \"other\""
    ))
}

pub(super) fn carry(doc: &mut CadDocument, handle: Handle, way: &Transform) {
    if matches!(doc.get_entity(handle), Some(EntityType::Dimension(_))) {
        shift(doc, handle, way);
    } else if let Some(entity) = doc.get_entity_mut(handle) {
        turned(entity, way);
    }
}

fn reflected(doc: &CadDocument, given: &Given) -> Done<Option<Transform>> {
    let axis = axis(doc, given)?;
    Ok(axis.map(|(a, b)| Transform::from_mirror_line(tall(a, 0.0), tall(b, 0.0))))
}

pub(super) fn shove(doc: &mut CadDocument, target: &Target, given: &Given) -> Done<()> {
    let words = ["by", "turn", "scale", "about", "mirror", "offset", "toward"];
    only(given, &words, "move")?;
    if let Target::Drawn(handle) = target {
        let entity = doc.get_entity(*handle).cloned();
        let entity = entity.ok_or("it was deleted before")?;
        known(&entity)?;
        if let Some(made) = beside(&entity, given, 1.0)? {
            if let Some(held) = doc.get_entity_mut(*handle) {
                *held = made;
            }
            return Ok(());
        }
    }
    let mirrored = reflected(doc, given)?;
    if mirrored.is_some() && !matches!(target, Target::Drawn(_)) {
        return Err("`mirror` works on whole objects; mirror the insert".to_owned());
    }
    let way = mirrored.map_or_else(|| way(given, 1.0), Ok)?;
    if let Target::Attribute(handle, at) = target {
        if let Some(EntityType::Insert(own)) = doc.get_entity_mut(*handle)
            && let Some(held) = own.attributes.get_mut(*at)
        {
            acadrust::Entity::apply_transform(held, &way);
        }
        return Ok(());
    }
    let handle = bodily(target)?;
    carry(doc, handle, &way);
    Ok(())
}

pub(super) fn bare(entity: &mut EntityType, doc: &mut CadDocument) {
    let common = entity.common_mut();
    common.handle = Handle::NULL;
    common.reactors.clear();
    common.xdictionary_handle = None;
    common.raw_record = None;
    match entity {
        EntityType::Insert(own) => {
            for held in &mut own.attributes {
                held.common.handle = doc.allocate_handle();
                held.common.reactors.clear();
                held.common.xdictionary_handle = None;
                held.common.raw_record = None;
            }
            own.seqend_handle = (!own.attributes.is_empty()).then(|| doc.allocate_handle());
        }
        EntityType::Leader(own) => own.annotation_handle = Handle::NULL,
        EntityType::Hatch(own) => {
            own.is_associative = false;
            for path in &mut own.paths {
                path.boundary_handles.clear();
            }
        }
        _ => {}
    }
}

pub(super) fn put(doc: &mut CadDocument, entity: EntityType) -> Done<Handle> {
    doc.add_entity(entity).map_err(|err| err.to_string())
}

pub(super) fn picture(doc: &mut CadDocument, name: &str, letter: char) -> Done<String> {
    let Some(old) = doc.block_records.get(name).cloned() else {
        return Ok(String::new());
    };
    let fresh = (1..100_000_u32)
        .map(|at| format!("*{letter}{at}"))
        .find(|name| !doc.block_records.contains(name))
        .ok_or("the drawing has no free name for this picture")?;
    let mut record = BlockRecord::new(&fresh);
    record.handle = doc.allocate_handle();
    record.flags = old.flags;
    record.units = old.units;
    record.explodable = old.explodable;
    record.scale_uniformly = old.scale_uniformly;
    let (begin, end) = (doc.allocate_handle(), doc.allocate_handle());
    (record.block_entity_handle, record.block_end_handle) = (begin, end);
    let owner = record.handle;
    doc.block_records
        .add(record)
        .map_err(|err| err.to_string())?;
    for (from, to) in [
        (old.block_entity_handle, begin),
        (old.block_end_handle, end),
    ] {
        let Some(mut entity) = doc.get_entity(from).cloned() else {
            continue;
        };
        if let EntityType::Block(own) = &mut entity {
            own.name.clone_from(&fresh);
        }
        let common = entity.common_mut();
        (common.handle, common.owner_handle) = (to, owner);
        put(doc, entity)?;
    }
    for handle in old.entity_handles {
        let Some(mut entity) = doc.get_entity(handle).cloned() else {
            continue;
        };
        bare(&mut entity, doc);
        entity.common_mut().owner_handle = owner;
        put(doc, entity)?;
    }
    Ok(fresh)
}

pub(super) fn copy(doc: &mut CadDocument, target: &Target, given: &Given) -> Done<Vec<Handle>> {
    let words = [
        "by", "turn", "scale", "about", "count", "mirror", "offset", "toward",
    ];
    only(given, &words, "copy")?;
    let handle = bodily(target)?;
    let count = taken(given, "count").map_or(Ok(1.0), |own| plain("count", own))?;
    let steps = (1..=10_000_u32).take_while(|step| f64::from(*step) <= count);
    if count.fract() != 0.0 || !(1.0..=10_000.0).contains(&count) {
        return Err("`count` is a whole number from 1 to 10000".to_owned());
    }
    let mirrored = reflected(doc, given)?;
    let mut out = Vec::new();
    for step in steps {
        let Some(mut entity) = doc.get_entity(handle).cloned() else {
            return Err("it was deleted before".to_owned());
        };
        known(&entity)?;
        if let Some(mut made) = beside(&entity, given, f64::from(step))? {
            bare(&mut made, doc);
            out.push(put(doc, made)?);
            continue;
        }
        let way = mirrored.map_or_else(|| way(given, f64::from(step)), Ok)?;
        bare(&mut entity, doc);
        if let EntityType::Dimension(own) = &mut entity {
            let name = picture(doc, &own.base().block_name, 'D')?;
            own.base_mut().block_name = name;
        }
        let fresh = put(doc, entity)?;
        carry(doc, fresh, &way);
        out.push(fresh);
    }
    Ok(out)
}

fn purge(doc: &mut CadDocument, root: Option<Handle>) {
    let mut queue: Vec<Handle> = root.into_iter().collect();
    while let Some(handle) = queue.pop() {
        if let Some(ObjectType::Dictionary(own)) = doc.objects.remove(&handle) {
            queue.extend(own.entries.iter().map(|(_, held)| *held));
        }
    }
}

pub(super) fn delete(doc: &mut CadDocument, target: &Target) -> Done<()> {
    let handle = match target {
        Target::Drawn(handle) => *handle,
        Target::Layer(_) | Target::Style(_) | Target::Block(_) => {
            return Err("a layer, a style or a block may still be in use; delete what is drawn and purge in a CAD program".to_owned());
        }
        _ => {
            return Err(
                "only a whole insert or table can be deleted; set its text to \"\" to empty it"
                    .to_owned(),
            );
        }
    };
    if matches!(doc.get_entity(handle), Some(EntityType::Viewport(_))) {
        return Err("a viewport belongs to its layout; delete it in a CAD program".to_owned());
    }
    let Some(gone) = doc.remove_entity(handle) else {
        return Err("it was deleted before".to_owned());
    };
    crate::change::layout::bunch::leave(doc, handle);
    purge(doc, gone.common().xdictionary_handle);
    let shown = |own: &EntityType| match own {
        EntityType::Insert(own) => Some(own.block_name.clone()),
        EntityType::Table(own) => Some(own.block_name.clone()),
        EntityType::Dimension(own) => Some(own.base().block_name.clone()),
        _ => None,
    };
    if let Some(name) = shown(&gone) {
        let used = doc
            .entities()
            .filter_map(shown)
            .any(|own| own.eq_ignore_ascii_case(&name));
        let word = name.to_uppercase();
        if (word.starts_with("*D") || word.starts_with("*T"))
            && !used
            && let Some(record) = doc.block_records.remove(&name)
        {
            let ends = [record.block_entity_handle, record.block_end_handle];
            for held in record.entity_handles.into_iter().chain(ends) {
                doc.remove_entity(held);
            }
        }
    }
    let tied: Vec<Handle> = doc
        .entities()
        .filter(|own| matches!(own, EntityType::Leader(own) if own.annotation_handle == handle))
        .map(|own| own.common().handle)
        .collect();
    for leader in tied {
        if let Some(EntityType::Leader(own)) = doc.get_entity_mut(leader) {
            own.annotation_handle = Handle::NULL;
        }
    }
    Ok(())
}

fn made(
    doc: &CadDocument,
    kind: &str,
    given: &Given,
) -> Done<(EntityType, &'static [&'static str])> {
    let need =
        |name: &str| taken(given, name).ok_or_else(|| format!("`add {kind}` needs `{name}`"));
    let at = |name: &str| point(name, need(name)?);
    let radius = || size("d", need("d")?).map(|d| d / 2.0);
    Ok(match kind {
        "line" => (
            EntityType::Line(Line::from_points(at("from")?, at("to")?)),
            &["from", "to"],
        ),
        "xline" | "ray" => (
            crate::change::line::endless::made(doc, kind, given)?,
            &crate::change::line::endless::FIELDS,
        ),
        "circle" => (
            EntityType::Circle(Circle::from_center_radius(at("at")?, radius()?)),
            &["at", "d"],
        ),
        "arc" => (
            EntityType::Arc(Arc::from_center_radius_angles(
                at("at")?,
                radius()?,
                turn("start", need("start")?)?,
                turn("end", need("end")?)?,
            )),
            &["at", "d", "start", "end"],
        ),
        "polyline" => {
            let spots = points("points", need("points")?)?;
            let flat = spots.iter().map(|at| Vector2::new(at.x, at.y)).collect();
            (
                EntityType::LwPolyline(LwPolyline::from_points(flat)),
                &["points"],
            )
        }
        "text" => {
            let own = Text::with_value(text("text", need("text")?)?, at("at")?)
                .with_height(size("height", need("height")?)?);
            (EntityType::Text(own), &["text", "at", "height"])
        }
        "insert" => {
            let name = block(doc, text("block", need("block")?)?)?;
            let fields = doc.entities_in_block(&name);
            if fields
                .into_iter()
                .any(|own| matches!(own, EntityType::AttributeDefinition(_)))
            {
                return Err(format!(
                    "block `{name}` has fields to fill in; `copy` an insert of it and `set` its attributes"
                ));
            }
            (
                EntityType::Insert(Insert::new(name, at("at")?)),
                &["block", "at"],
            )
        }
        _ => {
            return Err(format!(
                "`add` draws a line, xline, ray, circle, arc, polyline, text, insert or mark, not a {kind}; `copy` one that is there, or use ezdxf on a DXF"
            ));
        }
    })
}

pub(super) fn add(
    doc: &mut CadDocument,
    kind: &str,
    given: &Given,
    beside: Option<&Target>,
) -> Done<Handle> {
    if kind == "mark" {
        return crate::change::text::mark::add(doc, given, beside);
    }
    let (mut entity, used) = made(doc, kind, given)?;
    let owner = match beside {
        Some(Target::Drawn(handle)) => doc.get_entity(*handle).map(|own| own.common().owner_handle),
        Some(Target::Block(handle)) => Some(*handle),
        _ => None,
    };
    entity.common_mut().owner_handle = owner.unwrap_or(doc.header.model_space_block_handle);
    for (name, value) in given {
        if name == "within" {
            let name = text(name, value)?;
            let held = doc.block_records.get(name).map(|own| own.handle);
            entity.common_mut().owner_handle =
                held.ok_or_else(|| format!("the drawing has no block `{name}`"))?;
        } else if !used.contains(&name.as_str()) {
            dress(&mut entity, name, value, doc)?;
        }
    }
    if crate::change::line::endless::endless(&entity) && taken(given, "layer").is_none() {
        entity.common_mut().layer = crate::change::line::endless::layer(doc)?;
    }
    put(doc, entity)
}
