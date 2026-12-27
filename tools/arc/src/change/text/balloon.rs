use acadrust::entities::EntityType;
use acadrust::types::Transform;
use acadrust::{CadDocument, Handle, Vector3};
use arc_cad::P2;
use arc_design::Value;
use arc_drawing::{Balloon, Hold, Labels, Wire, balloons};

use crate::change::act::{delete, only, taken};
use crate::change::doc::sheet::home;
use crate::change::facts::{long, plain, text};
use crate::change::find::{Found, Target};
use crate::change::give::{Given, set};
use crate::change::want::{self, Done};

pub(in crate::change) const KIND: &str = "balloon";

pub(in crate::change) fn counted(number: usize) -> Value {
    let number = u32::try_from(number).unwrap_or(u32::MAX);
    plain(f64::from(number))
}

fn spot(p: P2) -> Value {
    Value::List(vec![long(p.x), long(p.y)])
}

fn found(own: &Balloon, doc: &CadDocument) -> Found {
    let (space, within) = home(doc, own.owner);
    let form = if own.round { "circle" } else { "shelf" };
    let tip = own.tips.first().copied().unwrap_or(own.at);
    Found {
        target: Target::Balloon(own.key()),
        kind: KIND,
        facts: vec![
            ("handle", text(&format!("{:X}", own.key().value()))),
            ("number", counted(own.number)),
            ("at", spot(own.at)),
            ("x", long(own.at.x)),
            ("y", long(own.at.y)),
            ("to", spot(tip)),
            ("form", text(form)),
            ("height", long(own.height)),
            ("space", text(space)),
            ("within", text(&within)),
        ],
    }
}

pub(in crate::change) fn all(doc: &CadDocument) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    for own in balloons(doc) {
        let target = Target::Balloon(own.key());
        if !out.iter().any(|one| one.target == target) {
            out.push(found(&own, doc));
        }
    }
    out
}

pub(in crate::change) fn stack(all: &[Balloon], key: Handle) -> Vec<&Balloon> {
    let own: Vec<&Balloon> = all.iter().filter(|own| own.key() == key).collect();
    if own.len() > 1 { own } else { Vec::new() }
}

pub(in crate::change) fn one(doc: &CadDocument, key: Handle) -> Option<Balloon> {
    let mut all = balloons(doc).into_iter();
    all.find(|own| own.key() == key)
}

pub(in crate::change) fn tell(key: Handle, doc: &CadDocument) -> Option<Found> {
    one(doc, key).map(|own| found(&own, doc))
}

pub(in crate::change) fn closed(labels: &Labels) -> Option<String> {
    (labels.closed > 0).then(|| {
        format!(
            "{} part numbers or lists of AutoCAD Mechanical are objects only that program can read; save a copy with them exploded (EXPLODE) and change that",
            labels.closed
        )
    })
}

pub(in crate::change) fn write(doc: &mut CadDocument, hold: Hold, new: &str) -> Done<()> {
    let given = vec![("text".to_owned(), Value::Text(new.to_owned()))];
    match hold {
        Hold::Text(own) => set(doc, &Target::Drawn(own), &given),
        Hold::Field(own, at) => set(doc, &Target::Attribute(own, at), &given),
        Hold::Cell(own, row, column) => super::list::cell(doc, own, (row, column), new),
        Hold::Callout(own) => {
            let Some(EntityType::MultiLeader(held)) = doc.get_entity_mut(own) else {
                return Err("it was deleted before".to_owned());
            };
            let mut fields = held.block_attributes.iter_mut();
            match fields.find(|one| !one.text.trim().is_empty()) {
                Some(field) if held.context.has_block_contents => new.clone_into(&mut field.text),
                _ => new.clone_into(&mut held.context.text_string),
            }
            Ok(())
        }
    }
}

const fn tall(p: P2) -> Vector3 {
    Vector3::new(p.x, p.y, 0.0)
}

fn ends(own: &Balloon, at: P2, tip: P2) -> (P2, P2) {
    if own.round {
        let end = at.along(at.way(tip), own.half);
        return (end, end);
    }
    let side = if tip.x < at.x { -own.half } else { own.half };
    (at.shift(side, 0.0), at.shift(-side, 0.0))
}

fn rewired(doc: &mut CadDocument, own: &Balloon, wire: &Wire, at: P2) -> Done<()> {
    let Some(tip) = wire.spots.first().copied() else {
        return Ok(());
    };
    let (knee, far) = ends(own, at, tip);
    let mut spots = vec![knee];
    if wire.hook {
        spots.push(far);
    }
    let pose = match wire.within {
        None => (P2::default(), 1.0),
        Some(insert) => inner(doc, insert)?,
    };
    let local = |p: P2| {
        tall(P2::new(
            (p.x - pose.0.x) / pose.1,
            (p.y - pose.0.y) / pose.1,
        ))
    };
    let spots: Vec<Vector3> = spots.into_iter().map(local).collect();
    match doc.get_entity_mut(wire.handle) {
        Some(EntityType::Leader(held)) => {
            held.vertices = vec![local(tip)];
            held.vertices.extend(spots);
        }
        Some(EntityType::Line(held)) => {
            let near = P2::new(held.start.x, held.start.y).to(P2::new(local(tip).x, local(tip).y));
            let far = P2::new(held.end.x, held.end.y).to(P2::new(local(tip).x, local(tip).y));
            let end = spots.first().copied().unwrap_or(held.end);
            (held.start, held.end) = if near <= far {
                (local(tip), end)
            } else {
                (end, local(tip))
            };
        }
        Some(EntityType::LwPolyline(held)) => {
            let mut all = vec![local(tip)];
            all.extend(spots);
            let flat = all
                .iter()
                .map(|p| acadrust::types::Vector2::new(p.x, p.y))
                .map(acadrust::entities::LwVertex::new);
            held.vertices = flat.collect();
        }
        _ => return Err("its leader cannot be changed".to_owned()),
    }
    Ok(())
}

fn pinned(doc: &mut CadDocument, own: &Balloon, wire: &Wire, by: Vector3) -> Done<()> {
    let (Some(insert), Some(tip)) = (wire.within, wire.spots.first()) else {
        return Ok(());
    };
    let (at, size) = inner(doc, insert)?;
    let Some(EntityType::Insert(held)) = doc.get_entity(insert) else {
        return Ok(());
    };
    let name = held.block_name.clone();
    let tip = P2::new((tip.x - at.x) / size, (tip.y - at.y) / size);
    let reach = 0.6 * own.height / size;
    let dots = doc.entities_in_block(&name).filter(|one| {
        let text = matches!(
            one,
            EntityType::AttributeDefinition(_) | EntityType::Text(_) | EntityType::MText(_)
        );
        let area = one.as_entity().bounding_box();
        let near = |p: Vector3| P2::new(p.x, p.y).to(tip) < reach;
        one.common().handle != wire.handle && !text && near(area.min) && near(area.max)
    });
    let dots: Vec<Handle> = dots.map(|one| one.common().handle).collect();
    let back = Transform::from_translation(by * (-1.0 / size));
    for dot in dots {
        crate::change::act::carry(doc, dot, &back);
    }
    Ok(())
}

fn inner(doc: &CadDocument, insert: Handle) -> Done<(P2, f64)> {
    let Some(EntityType::Insert(own)) = doc.get_entity(insert) else {
        return Err("it was deleted before".to_owned());
    };
    let record = doc.block_records.get(&own.block_name);
    let base = record.and_then(|own| match doc.get_entity(own.block_entity_handle) {
        Some(EntityType::Block(own)) => Some(own.base_point),
        _ => None,
    });
    let (base, size) = (base.unwrap_or(Vector3::ZERO), own.x_scale());
    let at = own.insert_point;
    let at = P2::new(base.x.mul_add(-size, at.x), base.y.mul_add(-size, at.y));
    Ok((at, size))
}

fn called(doc: &mut CadDocument, own: &Balloon, at: P2) {
    let Some(EntityType::MultiLeader(held)) = doc.get_entity_mut(own.key()) else {
        return;
    };
    let by = Vector3::new(at.x - own.at.x, at.y - own.at.y, 0.0);
    let context = &mut held.context;
    context.text_location = context.text_location + by;
    context.block_content_location = context.block_content_location + by;
    context.content_base_point = context.content_base_point + by;
    for root in &mut context.leader_roots {
        let Some(tip) = root.lines.first().and_then(|line| line.points.first()) else {
            continue;
        };
        let side: f64 = if tip.x < at.x { -1.0 } else { 1.0 };
        let reach = (root.connection_point.x - own.at.x).abs();
        root.connection_point = Vector3::new(side.mul_add(reach, at.x), at.y, 0.0);
        if root.direction.x.abs() > 0.5 {
            root.direction = Vector3::new(-side, 0.0, 0.0);
        }
        for line in &mut root.lines {
            line.points.truncate(1);
        }
    }
}

pub(in crate::change) fn place(doc: &mut CadDocument, own: &Balloon, at: P2) -> Done<()> {
    if matches!(own.hold, Hold::Callout(_)) {
        called(doc, own, at);
        return Ok(());
    }
    let by = Vector3::new(at.x - own.at.x, at.y - own.at.y, 0.0);
    let all = balloons(doc);
    let led = stack(&all, own.key()).into_iter().min_by(|a, b| {
        let gap = |one: &Balloon| {
            let ends = own.wires.iter().filter_map(|wire| wire.spots.last());
            let gaps = ends.map(|end| end.to(one.at));
            gaps.fold(f64::INFINITY, f64::min)
        };
        gap(a).total_cmp(&gap(b))
    });
    let own = led.unwrap_or(own);
    let at = own.at.shift(by.x, by.y);
    let way = Transform::from_translation(by);
    for wire in &own.wires {
        pinned(doc, own, wire, by)?;
    }
    for handle in &own.body {
        crate::change::act::carry(doc, *handle, &way);
    }
    for wire in &own.wires {
        rewired(doc, own, wire, at)?;
    }
    Ok(())
}

pub(in crate::change) fn gone(doc: &mut CadDocument, key: Handle) -> Done<()> {
    let own = one(doc, key).ok_or("it was deleted before")?;
    let all = balloons(doc);
    let mates: Vec<String> = stack(&all, key)
        .iter()
        .map(|own| own.number.to_string())
        .collect();
    if !mates.is_empty() {
        return Err(format!(
            "numbers {} stand in one block on one leader; `for i in insert` with handle \"{:X}\" deletes them all",
            mates.join(", "),
            key.value()
        ));
    }
    let wires = own.wires.iter().filter(|wire| wire.within.is_none());
    let mut all: Vec<Handle> = own.body.clone();
    all.extend(wires.map(|wire| wire.handle));
    all.sort_unstable();
    all.dedup();
    for handle in all {
        delete(doc, &Target::Drawn(handle))?;
    }
    Ok(())
}

pub(in crate::change) fn shove(doc: &mut CadDocument, key: Handle, given: &Given) -> Done<()> {
    only(given, &["by"], "move balloon")?;
    let by = want::point("by", taken(given, "by").ok_or("`move` needs `by`")?)?;
    let own = one(doc, key).ok_or("it was deleted before")?;
    place(doc, &own, own.at.shift(by.x, by.y))
}

pub(in crate::change) fn dress(doc: &mut CadDocument, key: Handle, given: &Given) -> Done<()> {
    only(given, &["number", "at"], "set balloon")?;
    let own = one(doc, key).ok_or("it was deleted before")?;
    if let Some(value) = taken(given, "at") {
        let at = want::point("at", value)?;
        place(doc, &own, P2::new(at.x, at.y))?;
    }
    if let Some(value) = taken(given, "number") {
        let number = super::number::whole("number", value)?;
        write(doc, own.hold, &number.to_string())?;
    }
    Ok(())
}
