use acadrust::entities::EntityType;
use acadrust::{CadDocument, Handle};
use arc_design::Value;

use super::curve::{NEAR, Spot};
use super::path::{Path, Stop};
use super::shape::{drawn, editable, flat, outline};
use crate::change::act::{bare, bodily, only, put, taken};
use crate::change::facts::kind;
use crate::change::find::Target;
use crate::change::give::Given;
use crate::change::want::{Done, long, plain, point, size};

const CLOSE: f64 = 0.01;

pub(in crate::change) struct Other {
    pub(in crate::change) name: String,
    pub(in crate::change) handle: Handle,
    pub(in crate::change) path: Path,
}

fn place(name: &str, value: &Value) -> Done<Spot> {
    point(name, value).map(flat)
}

pub(in crate::change) fn asked(given: &Given, name: &str) -> Done<Option<Spot>> {
    taken(given, name).map(|own| place(name, own)).transpose()
}

pub(in crate::change) fn named(doc: &CadDocument, text: &str) -> Done<Handle> {
    let number = u64::from_str_radix(text, 16).ok().map(Handle::new);
    number
        .filter(|handle| doc.get_entity(*handle).is_some())
        .ok_or_else(|| format!("the drawing has nothing with the handle \"{text}\""))
}

fn other(doc: &CadDocument, beside: Handle, text: &str) -> Done<Other> {
    let handle = named(doc, text)?;
    let space = |handle: Handle| doc.get_entity(handle).map(|own| own.common().owner_handle);
    let entity = doc.get_entity(handle).filter(|_| handle != beside);
    let entity = entity.ok_or_else(|| format!("\"{text}\" is this object itself"))?;
    if !beside.is_null() && space(handle) != space(beside) {
        return Err(format!("\"{text}\" is drawn in another block or layout"));
    }
    let name = format!("{} {text}", kind(entity));
    let path = outline(entity).ok_or_else(|| format!("{name} has no edge to use here"))?;
    Ok(Other { name, handle, path })
}

pub(in crate::change) fn others(
    doc: &CadDocument,
    beside: Handle,
    name: &str,
    value: &Value,
) -> Done<Vec<Other>> {
    let wrong =
        || format!("`{name}` takes the handle of another object, such as \"2A\", got {value}");
    match value {
        Value::Text(text) => Ok(vec![other(doc, beside, text)?]),
        Value::List(items) if !items.is_empty() => items
            .iter()
            .map(|item| other(doc, beside, item.text().ok_or_else(wrong)?))
            .collect(),
        _ => Err(wrong()),
    }
}

pub(in crate::change) fn source(
    doc: &CadDocument,
    target: &Target,
    act: &str,
) -> Done<(Handle, EntityType, Path)> {
    let handle = bodily(target)?;
    let entity = doc.get_entity(handle).cloned();
    let entity = entity.ok_or("it was deleted before")?;
    let path = editable(&entity, act)?;
    Ok((handle, entity, path))
}

pub(in crate::change) fn keep(doc: &mut CadDocument, handle: Handle, entity: EntityType) {
    if let Some(held) = doc.get_entity_mut(handle) {
        *held = entity;
    }
}

pub(in crate::change) fn fresh(doc: &mut CadDocument, mut entity: EntityType) -> Done<Handle> {
    bare(&mut entity, doc);
    put(doc, entity)
}

fn stops(doc: &CadDocument, handle: Handle, path: &Path, value: &Value) -> Done<Vec<Stop>> {
    if let Ok(at) = place("at", value) {
        let stop = path.near(at);
        let off = path.spot(stop).far(at);
        if off > CLOSE {
            return Err(format!(
                "[{}, {}] lies {off:.3} mm beside it; give a place on it",
                at.x, at.y
            ));
        }
        return Ok(vec![stop]);
    }
    if let Value::Text(text) = value {
        let edge = other(doc, handle, text)?;
        let met = path.meets(&edge.path, (false, false));
        if met.is_empty() {
            let name = edge.name;
            return Err(format!(
                "it does not cross {name}; `extend` can make it reach"
            ));
        }
        return Ok(met);
    }
    let Value::List(items) = value else {
        return Err(format!(
            "`at` takes handles of what crosses it, or places on it, got {value}"
        ));
    };
    let each = items.iter().map(|item| stops(doc, handle, path, item));
    Ok(each.collect::<Done<Vec<_>>>()?.concat())
}

fn lengths(path: &Path, value: &Value) -> Done<Vec<Stop>> {
    let items = match value {
        Value::List(items) => items.as_slice(),
        _ => std::slice::from_ref(value),
    };
    let start = Stop { part: 0, u: 0.0 };
    let each = items.iter().map(|item| {
        let far = long("along", item)?;
        let stop = (far >= 0.0).then(|| path.walk(start, far)).flatten();
        stop.ok_or_else(|| format!("it is {:.3} mm long, so nothing is at {item}", path.long()))
    });
    each.collect()
}

fn gapped(path: &Path, stops: &[Stop], wide: f64) -> Vec<(Stop, Stop)> {
    let last = Stop {
        part: path.parts.len().saturating_sub(1),
        u: 1.0,
    };
    let first = Stop { part: 0, u: 0.0 };
    let step = |stop: Stop, by: f64, end: Stop| path.walk(stop, by).unwrap_or(end);
    let each = stops.iter().map(|stop| {
        (
            step(*stop, -wide / 2.0, first),
            step(*stop, wide / 2.0, last),
        )
    });
    let mut out: Vec<(Stop, Stop)> = Vec::new();
    for (from, to) in each {
        match out.last_mut() {
            Some((_, end)) if path.between(*end, from).long() < NEAR || ahead(*end, from) => {
                *end = to;
            }
            _ => out.push((from, to)),
        }
    }
    out
}

fn ahead(a: Stop, b: Stop) -> bool {
    a.part > b.part || a.part == b.part && a.u > b.u
}

pub(in crate::change) fn cut(
    doc: &mut CadDocument,
    target: &Target,
    given: &Given,
) -> Done<Vec<Handle>> {
    only(given, &["at", "along", "lose", "keep", "gap"], "cut")?;
    let (handle, entity, path) = source(doc, target, "cut")?;
    let mut held = Vec::new();
    if let Some(value) = taken(given, "at") {
        held.extend(stops(doc, handle, &path, value)?);
    }
    if let Some(value) = taken(given, "along") {
        held.extend(lengths(&path, value)?);
    }
    if held.is_empty() {
        return Err("`cut` needs `at`, what crosses it or a place, or `along`".to_owned());
    }
    let (lose, stay) = (asked(given, "lose")?, asked(given, "keep")?);
    let gap = taken(given, "gap")
        .map(|own| size("gap", own))
        .transpose()?;
    if [lose.is_some(), stay.is_some(), gap.is_some()]
        .iter()
        .filter(|own| **own)
        .count()
        > 1
    {
        return Err("give one of `lose`, `keep` and `gap`".to_owned());
    }
    let held = path.tidy(held);
    let left = if let Some(wide) = gap {
        if path.closed && wide >= path.long() {
            return Err("the `gap` takes all of it; use `delete`".to_owned());
        }
        path.without(&gapped(&path, &held, wide))
    } else {
        let pieces = path.pieces(held);
        let ring = path.closed && path.parts.len() == 1;
        if pieces.is_empty() || (pieces.len() == 1 && (!path.closed || ring)) {
            return Err(if path.closed {
                "a closed curve is cut at two places or more".to_owned()
            } else {
                "that is its own end, so there is nothing to cut off".to_owned()
            });
        }
        let nearest = |at: Spot| {
            let gap = |one: &(Stop, Stop)| path.piece(*one).gap(at);
            let best = pieces.iter().min_by(|a, b| gap(a).total_cmp(&gap(b)));
            best.copied().into_iter().collect::<Vec<_>>()
        };
        match (lose, stay) {
            (Some(at), _) if pieces.len() > 1 => path.without(&nearest(at)),
            (Some(_), _) => return Err("that is all of it; use `delete`".to_owned()),
            (_, Some(at)) => nearest(at).iter().map(|one| path.piece(*one)).collect(),
            _ => pieces.iter().map(|one| path.piece(*one)).collect(),
        }
    };
    let mut made = left.iter().filter_map(|path| drawn(path, &entity));
    let first = made.next().ok_or("nothing would be left; use `delete`")?;
    let rest: Vec<EntityType> = made.collect();
    keep(doc, handle, first);
    rest.into_iter().map(|own| fresh(doc, own)).collect()
}

pub(in crate::change) fn extend(doc: &mut CadDocument, target: &Target, given: &Given) -> Done<()> {
    only(given, &["to", "end"], "extend")?;
    let (handle, entity, path) = source(doc, target, "extend")?;
    let Some((from, to)) = path.tips() else {
        return Err("it is closed, so it has no end to extend".to_owned());
    };
    let value = taken(given, "to").ok_or("`extend` needs `to`, the handle of what to reach")?;
    let edges = others(doc, handle, "to", value)?;
    let reach = match asked(given, "end")? {
        Some(at) if at.far(from) <= at.far(to) => (true, false),
        Some(_) => (false, true),
        None => (true, true),
    };
    let far = |stop: &Stop| {
        let long = path
            .parts
            .get(stop.part)
            .map_or(0.0, |own| own.curve.long());
        if stop.u < 0.0 {
            -stop.u * long
        } else {
            (stop.u - 1.0) * long
        }
    };
    let found = edges
        .iter()
        .flat_map(|edge| path.meets(&edge.path, reach))
        .filter(|stop| far(stop) > NEAR)
        .min_by(|a, b| far(a).total_cmp(&far(b)));
    let names: Vec<&str> = edges.iter().map(|edge| edge.name.as_str()).collect();
    let stop = found.ok_or_else(|| {
        format!(
            "made longer it never reaches {}: it runs beside, past or away from it",
            names.join(" or ")
        )
    })?;
    if let Some(entity) = drawn(&path.reached(stop), &entity) {
        keep(doc, handle, entity);
    }
    Ok(())
}

pub(in crate::change) fn beside(
    entity: &EntityType,
    given: &Given,
    times: f64,
) -> Done<Option<EntityType>> {
    let Some(value) = taken(given, "offset") else {
        return Ok(None);
    };
    for word in ["by", "turn", "scale", "about", "mirror"] {
        if taken(given, word).is_some() {
            return Err(format!("`offset` goes without `{word}`"));
        }
    }
    let by = size("offset", value)? * times;
    let path = editable(entity, "offset")?;
    let toward = asked(given, "toward")?
        .ok_or("`offset` needs `toward`, a place on the side where the new one goes")?;
    let side = path
        .side(toward)
        .ok_or("`toward` lies on it; give a place to one side")?;
    Ok(drawn(&path.beside(by * side)?, entity))
}

pub(in crate::change) fn axis(doc: &CadDocument, given: &Given) -> Done<Option<(Spot, Spot)>> {
    let Some(value) = taken(given, "mirror") else {
        return Ok(None);
    };
    for word in ["by", "turn", "scale", "about"] {
        if taken(given, word).is_some() {
            return Err(format!("`mirror` goes without `{word}`"));
        }
    }
    let count = taken(given, "count").map_or(Ok(1.0), |own| plain("count", own))?;
    if (count - 1.0).abs() > 0.0 {
        return Err("`mirror` makes one copy".to_owned());
    }
    let wrong =
        || format!("`mirror` takes two places, or the handle of a straight line, got {value}");
    let (a, b) = match value {
        Value::Text(text) => match doc.get_entity(named(doc, text)?) {
            Some(EntityType::Line(own)) => (flat(own.start), flat(own.end)),
            Some(EntityType::XLine(own)) => {
                (flat(own.base_point), flat(own.base_point + own.direction))
            }
            _ => return Err(wrong()),
        },
        Value::List(items) => match items.as_slice() {
            [a, b] => (
                place("mirror", a).ok().ok_or_else(wrong)?,
                place("mirror", b).ok().ok_or_else(wrong)?,
            ),
            _ => return Err(wrong()),
        },
        _ => return Err(wrong()),
    };
    if a.far(b) < NEAR {
        return Err("the two places of `mirror` are the same".to_owned());
    }
    Ok(Some((a, b)))
}
