use acadrust::entities::{
    Arc, AttributeDefinition, AttributeEntity, Circle, EntityType, Insert, Leader,
    LeaderCreationType, Line, Solid, Tolerance,
};
use acadrust::{BlockRecord, CadDocument, Handle, Vector3};
use arc_cad::{Item, P2, Path2, Sign, Stand, TEXT, coded, stamp};
use arc_design::Value;

use crate::change::find::Target;
use crate::change::give::{Given, dress};
use crate::change::want::{Done, point, size};

const WORDS: [&str; 18] = [
    "taper",
    "slope",
    "edge",
    "target",
    "datum",
    "tolerance",
    "value",
    "to",
    "round",
    "material",
    "ra",
    "rz",
    "machined",
    "around",
    "process",
    "weld",
    "size",
    "length",
];
const SIDES: [&str; 3] = ["both", "other", "site"];
const CLOSE: f64 = 1e-3;

struct Pen {
    style: String,
    font: String,
    layer: String,
    height: Option<f64>,
}

fn pen(doc: &CadDocument, beside: &EntityType) -> Pen {
    let owner = beside.common().owner_handle;
    let mut sizes = doc.entities().filter_map(|held| match held {
        EntityType::Dimension(own) if held.common().owner_handle == owner => Some(own),
        _ => None,
    });
    let held = sizes.next();
    let style = held.map_or("Standard", |own| own.base().style_name.as_str());
    let found = doc.dim_styles.get(style);
    let scale = found.map_or(1.0, |own| {
        if own.dimscale > 0.0 {
            own.dimscale
        } else {
            1.0
        }
    });
    Pen {
        style: style.to_owned(),
        font: found
            .map(|own| own.dimtxsty.clone())
            .filter(|name| doc.text_styles.contains(name))
            .unwrap_or_else(|| "Standard".to_owned()),
        layer: held.map_or_else(
            || beside.common().layer.clone(),
            |own| own.base().common.layer.clone(),
        ),
        height: held.and(found).map(|own| own.dimtxt * scale),
    }
}

const fn flat(at: Vector3) -> P2 {
    P2::new(at.x, at.y)
}

fn touched(entity: &EntityType, place: P2) -> Option<P2> {
    match entity {
        EntityType::Line(own) => Some(flat(own.start).mix(flat(own.end), 0.5)),
        EntityType::Circle(own) => {
            let at = flat(own.center);
            Some(at.along(at.way(place), own.radius))
        }
        EntityType::Arc(own) => {
            let at = flat(own.center);
            let sweep = (own.end_angle - own.start_angle).rem_euclid(std::f64::consts::TAU);
            Some(at.polar(own.radius, own.start_angle + sweep / 2.0))
        }
        _ => None,
    }
}

fn normal(entity: &EntityType, tip: P2, place: P2) -> Option<P2> {
    let way = match entity {
        EntityType::Line(own) => flat(own.start).way(flat(own.end)).left(),
        EntityType::Circle(own) => flat(own.center).way(tip),
        EntityType::Arc(own) => flat(own.center).way(tip),
        _ => return None,
    };
    let side = P2::new(place.x - tip.x, place.y - tip.y).dot(way);
    Some(if side < 0.0 {
        P2::new(-way.x, -way.y)
    } else {
        way
    })
}

fn leaning(a: P2, b: P2) -> Done<(P2, P2, bool)> {
    let (dx, dy) = ((b.x - a.x).abs(), (b.y - a.y).abs());
    if dx.min(dy) < 1e-9 {
        return Err("this line is level or upright, so it has no taper or slope".to_owned());
    }
    let level = dx >= dy;
    let swap = if level { a.x > b.x } else { a.y > b.y };
    Ok(if swap { (b, a, level) } else { (a, b, level) })
}

fn slope(line: &Line) -> Done<(f64, P2)> {
    let (a, b, level) = leaning(flat(line.start), flat(line.end))?;
    if !level {
        return Err("a slope is read from a line nearer to level than to upright".to_owned());
    }
    let way = if b.y < a.y { 1.0 } else { -1.0 };
    Ok(((b.y - a.y).abs() / (b.x - a.x), P2::new(way, 0.0)))
}

fn taper(doc: &CadDocument, line: &Line) -> Done<(f64, P2)> {
    let (a, b, level) = leaning(flat(line.start), flat(line.end))?;
    let along = |p: P2| if level { p.x } else { p.y };
    let out = |p: P2| if level { p.y } else { p.x };
    let long = along(b) - along(a);
    let mates = doc.entities().filter_map(|held| {
        let EntityType::Line(own) = held else {
            return None;
        };
        if own.common.handle == line.common.handle
            || own.common.owner_handle != line.common.owner_handle
        {
            return None;
        }
        let (c, d, same) = leaning(flat(own.start), flat(own.end)).ok()?;
        let ends = (along(a) - along(c)).abs() < CLOSE && (along(b) - along(d)).abs() < CLOSE;
        let turned = (out(b) - out(a) + out(d) - out(c)).abs() < CLOSE;
        let (start, end) = (out(a) - out(c), out(b) - out(d));
        (same == level && ends && turned && start * end > 0.0).then(|| (start.abs(), end.abs()))
    });
    let mate = mates.min_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
    let (start, end) = mate.ok_or(
        "no line on the other side of the axis mirrors this one, so its taper is not known; for a flat face use slope",
    )?;
    let way = if end < start { 1.0 } else { -1.0 };
    let way = if level {
        P2::new(way, 0.0)
    } else {
        P2::new(0.0, way)
    };
    Ok(((end - start).abs() / long, way))
}

fn put(doc: &mut CadDocument, owner: Handle, mut entity: EntityType) -> Done<Handle> {
    entity.common_mut().owner_handle = owner;
    doc.add_entity(entity).map_err(|err| err.to_string())
}

fn v3(at: P2) -> Vector3 {
    Vector3::new(at.x, at.y, 0.0)
}

fn shapes(item: &Item) -> Vec<EntityType> {
    match item {
        Item::Stroke(stroke) => match &stroke.path {
            Path2::Arc {
                center,
                radius,
                sweep,
                ..
            } if sweep.abs() > std::f64::consts::TAU - 1e-9 => {
                vec![EntityType::Circle(Circle::from_center_radius(
                    v3(*center),
                    *radius,
                ))]
            }
            Path2::Arc {
                center,
                radius,
                from,
                sweep,
            } => {
                let (start, end) = (from.min(from + sweep), from.max(from + sweep));
                vec![EntityType::Arc(Arc::from_center_radius_angles(
                    v3(*center),
                    *radius,
                    start,
                    end,
                ))]
            }
            Path2::Line(a, b) => vec![EntityType::Line(Line::from_points(v3(*a), v3(*b)))],
            other => {
                let steps = (0..16_u8).map(|at| {
                    let part = |at: u8| v3(other.at(f64::from(at) / 16.0));
                    EntityType::Line(Line::from_points(part(at), part(at + 1)))
                });
                steps.collect()
            }
        },
        Item::Fill(points) => match *points.as_slice() {
            [a, b, c] => vec![EntityType::Solid(Solid::triangle(v3(a), v3(b), v3(c)))],
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

fn block(doc: &mut CadDocument, sign: &Sign, pen: &Pen) -> Done<String> {
    let name = (1..100_000_u32)
        .map(|at| format!("{}_{at}", sign.name))
        .find(|name| !doc.block_records.contains(name))
        .ok_or("the drawing has no free name for the block of a mark")?;
    let mut record = BlockRecord::new(&name);
    record.flags.has_attributes = !sign.tags.is_empty();
    record.handle = doc.allocate_handle();
    record.block_entity_handle = doc.allocate_handle();
    record.block_end_handle = doc.allocate_handle();
    let owner = record.handle;
    doc.block_records
        .add(record)
        .map_err(|err| err.to_string())?;
    for mut entity in sign.parts.iter().flat_map(shapes) {
        pen.layer.clone_into(&mut entity.common_mut().layer);
        put(doc, owner, entity)?;
    }
    for tag in &sign.tags {
        let text = coded(&tag.words.text);
        let mut made = AttributeDefinition::new(tag.name.to_owned(), tag.name.to_owned(), text);
        made.insertion_point = v3(tag.start());
        made.height = tag.words.height;
        pen.font.clone_into(&mut made.text_style);
        pen.layer.clone_into(&mut made.common.layer);
        put(doc, owner, EntityType::AttributeDefinition(made))?;
    }
    Ok(name)
}

fn body(doc: &mut CadDocument, sign: &Sign, pen: &Pen, times: f64) -> Done<EntityType> {
    let real = |p: P2| Vector3::new(p.x * times, p.y * times, 0.0);
    if let Some(code) = &sign.code {
        let middle = sign.at.shift(0.0, arc_cad::CELL / 2.0);
        let way = Vector3::new(1.0, 0.0, 0.0);
        let mut made = Tolerance::new_full(real(middle), code.clone(), way, &pen.style);
        made.text_height = TEXT * times;
        return Ok(EntityType::Tolerance(made));
    }
    let name = block(doc, sign, pen)?;
    let mut made = Insert::new(name, real(sign.at))
        .with_uniform_scale(times)
        .with_rotation(sign.turn);
    for tag in &sign.tags {
        let mut value = AttributeEntity::new(tag.name.to_owned(), coded(&tag.words.text));
        value.insertion_point = real(tag.start().shift(sign.at.x, sign.at.y));
        value.height = tag.words.height * times;
        value.rotation = tag.words.turn;
        pen.font.clone_into(&mut value.text_style);
        pen.layer.clone_into(&mut value.common.layer);
        value.common.handle = doc.allocate_handle();
        made.attributes.push(value);
    }
    made.seqend_handle = (!made.attributes.is_empty()).then(|| doc.allocate_handle());
    Ok(EntityType::Insert(made))
}

fn cross(doc: &mut CadDocument, owner: Handle, at: P2, pen: &Pen, times: f64) -> Done<()> {
    let arm = 1.2 * times;
    for up in [arm, -arm] {
        let ends = (at.shift(-arm, -up), at.shift(arm, up));
        let mut line = Line::from_points(v3(ends.0), v3(ends.1));
        pen.layer.clone_into(&mut line.common.layer);
        put(doc, owner, EntityType::Line(line))?;
    }
    Ok(())
}

pub(in crate::change) fn add(
    doc: &mut CadDocument,
    given: &Given,
    beside: Option<&Target>,
) -> Done<Handle> {
    let Some(Target::Drawn(handle)) = beside else {
        return Err("`add mark` needs a `for` that finds the line or circle it sits on".to_owned());
    };
    let entity = doc.get_entity(*handle).cloned();
    let entity = entity.ok_or("it was deleted before")?;
    let held = |name: &str| given.iter().find(|one| one.0 == name).map(|one| &one.1);
    let place = held("place").ok_or("`add mark` needs `place`, where the sign stands")?;
    let place = flat(point("place", place)?);
    let tip = match held("at") {
        Some(at) => flat(point("at", at)?),
        None => {
            touched(&entity, place).ok_or("give `at`, the point of this object the mark touches")?
        }
    };
    let pen = pen(doc, &entity);
    let height = match held("height") {
        Some(height) => size("height", height)?,
        None => pen
            .height
            .ok_or("no size stands beside it to copy the text height from; give `height`")?,
    };
    let lean = match (&entity, held("taper"), held("slope")) {
        (EntityType::Line(line), Some(_), _) => Some(taper(doc, line)?),
        (EntityType::Line(line), _, Some(_)) => Some(slope(line)?),
        _ => None,
    };
    let times = height / TEXT;
    let paper = |p: P2| P2::new(p.x / times, p.y / times);
    let stand = Stand {
        tip: paper(tip),
        end: paper(place),
        normal: normal(&entity, tip, place),
        lean,
    };
    let own = |name: &str| WORDS.contains(&name) || SIDES.contains(&name);
    let words = given.iter().filter(|one| own(&one.0)).cloned().collect();
    let sign = stamp(&Value::Record(words), &stand)?;
    let owner = entity.common().owner_handle;
    let mut made = body(doc, &sign, &pen, times)?;
    pen.layer.clone_into(&mut made.common_mut().layer);
    for (name, value) in given {
        if !own(name) && !["at", "place", "height"].contains(&name.as_str()) {
            dress(&mut made, name, value, doc)?;
        }
    }
    let layer = made.common().layer.clone();
    let kind = if sign.code.is_some() {
        LeaderCreationType::WithTolerance
    } else {
        LeaderCreationType::WithBlock
    };
    let name = match &made {
        EntityType::Insert(own) => Some(own.block_name.clone()),
        _ => None,
    };
    let main = put(doc, owner, made)?;
    if let Some(record) = name.and_then(|name| doc.block_records.get_mut(&name)) {
        record.insert_handles.push(main);
    }
    for lead in &sign.leads {
        let real = |p: &P2| Vector3::new(p.x * times, p.y * times, 0.0);
        let mut leader = Leader::from_vertices(lead.points.iter().map(real).collect());
        leader.creation_type = kind;
        leader.arrow_enabled = lead.arrow > 0.0;
        leader.annotation_handle = main;
        leader.dimension_style.clone_from(&pen.style);
        leader.common.layer.clone_from(&layer);
        let tied = put(doc, owner, EntityType::Leader(leader))?;
        if let Some(entity) = doc.get_entity_mut(main) {
            entity.common_mut().reactors.push(tied);
        }
    }
    if held("target").is_some() {
        cross(doc, owner, tip, &pen, times)?;
    }
    Ok(main)
}
