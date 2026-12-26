use std::collections::BTreeMap;

use acadrust::entities::{EntityType, Ray, XLine};
use acadrust::types::Color;
use acadrust::{CadDocument, Handle, Layer};

use super::curve::{Curve, Spot};
use super::edge::{Other, asked, others};
use super::shape::tall;
use crate::change::act::taken;
use crate::change::give::Given;
use crate::change::layout::place::met;
use crate::change::want::{Done, size, turn};

pub(in crate::change) const FIELDS: [&str; 8] = [
    "at", "angle", "from", "to", "along", "offset", "toward", "between",
];

pub(in crate::change) const fn endless(entity: &EntityType) -> bool {
    matches!(entity, EntityType::XLine(_) | EntityType::Ray(_))
}

fn straight(own: &Other) -> Done<(Spot, Spot)> {
    let part = own.path.parts.first().filter(|_| own.path.parts.len() == 1);
    match part.map(|part| part.curve) {
        Some(Curve::Line(a, b)) => Ok((a, (b - a).unit())),
        _ => Err(format!("{} is not one straight line", own.name)),
    }
}

fn halved(given: &Given, pair: &[Other]) -> Done<(Spot, Spot)> {
    let [one, two] = pair else {
        return Err("`between` takes two handles, such as [\"2A\", \"2B\"]".to_owned());
    };
    let ((a, p), (b, q)) = (straight(one)?, straight(two)?);
    if p.cross(q).abs() < 1e-9 {
        let foot = a + p * (b - a).dot(p);
        return Ok(((foot + b) * 0.5, p));
    }
    let at = met(&one.path, &two.path);
    let at = *at.first().ok_or("they never cross")?;
    let q = if p.dot(q) < 0.0 { q * -1.0 } else { q };
    let (near, wide) = ((p + q).unit(), (p - q).unit());
    let Some(toward) = asked(given, "toward")? else {
        return Ok((at, near));
    };
    let to = toward - at;
    let (along, across) = (to.dot(p), to.dot(q));
    let skew = p.dot(q);
    let within = (along - skew * across) * (across - skew * along) > 0.0;
    let way = if within { near } else { wide };
    Ok((at, if to.dot(way) < 0.0 { way * -1.0 } else { way }))
}

fn line(doc: &CadDocument, kind: &str, given: &Given) -> Done<(Spot, Spot)> {
    let at = asked(given, "at")?;
    if let Some(value) = taken(given, "between") {
        return halved(given, &others(doc, Handle::NULL, "between", value)?);
    }
    if let Some(value) = taken(given, "along") {
        let found = others(doc, Handle::NULL, "along", value)?;
        let (from, way) = straight(found.first().ok_or("`along` names nothing")?)?;
        let Some(by) = taken(given, "offset") else {
            return Ok((at.unwrap_or(from), way));
        };
        let toward = asked(given, "toward")?
            .ok_or("`offset` needs `toward`, a place on the side where the line goes")?;
        let side = way.cross(toward - from);
        if side.abs() < 1e-9 {
            return Err("`toward` lies on the line; give a place to one side".to_owned());
        }
        let by = size("offset", by)? * side.signum();
        return Ok((at.unwrap_or(from) + way.left() * by, way));
    }
    if let (Some(from), Some(to)) = (asked(given, "from")?, asked(given, "to")?) {
        if from.far(to) < 1e-9 {
            return Err("`from` and `to` are the same place".to_owned());
        }
        return Ok((from, (to - from).unit()));
    }
    if let (Some(at), Some(angle)) = (at, taken(given, "angle")) {
        let angle = turn("angle", angle)?;
        return Ok((at, Spot::new(1.0, 0.0).turned(angle)));
    }
    Err(format!(
        "`add {kind}` needs `at` and `angle` (0 deg lies level, 90 deg stands), `from` and `to`, `along` a line with `at` or with `offset` and `toward`, or `between` two lines"
    ))
}

pub(in crate::change) fn made(doc: &CadDocument, kind: &str, given: &Given) -> Done<EntityType> {
    let (at, way) = line(doc, kind, given)?;
    let (at, way) = (tall(at, 0.0), tall(way, 0.0));
    Ok(if kind == "ray" {
        EntityType::Ray(Ray::new(at, way))
    } else {
        EntityType::XLine(XLine::new(at, way))
    })
}

fn theirs(doc: &CadDocument) -> Option<String> {
    let quiet = |name: &str| {
        let own = doc.layers.get(name)?;
        let open = !own.is_plottable && !own.flags.frozen && !own.flags.off && !own.flags.locked;
        open.then(|| own.name.clone())
    };
    let mut used: BTreeMap<String, usize> = BTreeMap::new();
    for entity in doc.entities().filter(|own| endless(own)) {
        if let Some(name) = quiet(&entity.common().layer) {
            *used.entry(name).or_default() += 1;
        }
    }
    let most = used.into_iter().max_by_key(|(_, count)| *count);
    most.map(|(name, _)| name).or_else(|| {
        let mut names = doc.layers.iter().filter(|own| {
            let name = own.name.to_lowercase();
            name.contains("constr") || name.contains("guide")
        });
        names.find_map(|own| quiet(&own.name))
    })
}

pub(in crate::change) fn layer(doc: &mut CadDocument) -> Done<String> {
    if let Some(own) = theirs(doc) {
        return Ok(own);
    }
    let names = ["CONSTRUCTION", "CONSTRUCTION_LINES", "ARC_CONSTRUCTION"];
    let free = names
        .into_iter()
        .find(|name| doc.layers.get(name).is_none());
    let name =
        free.ok_or("the construction layers of this drawing print or are off; name a `layer`")?;
    let mut own = Layer::with_color(name, Color::Index(8));
    own.handle = doc.allocate_handle();
    own.is_plottable = false;
    doc.layers.add(own).map_err(|err| err.to_string())?;
    Ok(name.to_owned())
}
