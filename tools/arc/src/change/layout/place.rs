use acadrust::CadDocument;
use arc_design::{Quantity, Value};

use crate::change::give::spot;
use crate::change::line::curve::{Curve, NEAR, Spot, crossings};
use crate::change::line::edge::{Other, others};
use crate::change::line::path::Path;
use crate::change::line::shape::flat;
use crate::change::want::{Done, long, point};

const WORDS: [&str; 11] = [
    "cross", "end", "middle", "centre", "near", "x", "y", "front", "top", "side", "mitre",
];

type Fields = [(String, Value)];

pub(in crate::change) fn told(at: Spot) -> Value {
    let axis = |own: f64| Value::Number(Quantity::length(own));
    Value::List(vec![axis(at.x), axis(at.y)])
}

pub(in crate::change) fn settled(doc: &CadDocument, value: Value) -> Done<Value> {
    match value {
        Value::List(items) => {
            let items = items.into_iter().map(|own| settled(doc, own));
            items.collect::<Done<Vec<_>>>().map(Value::List)
        }
        Value::Record(fields) => found(doc, &fields).map(told),
        own => Ok(own),
    }
}

fn held<'f>(fields: &'f Fields, name: &str) -> Option<&'f Value> {
    let own = fields.iter().find(|(own, _)| own == name);
    own.map(|(_, value)| value)
}

fn asked(doc: &CadDocument, fields: &Fields, name: &str) -> Done<Option<Spot>> {
    let own = held(fields, name).map(|own| {
        let own = settled(doc, own.clone())?;
        point(name, &own).map(flat)
    });
    own.transpose()
}

fn found(doc: &CadDocument, fields: &Fields) -> Done<Spot> {
    if let Some((odd, _)) = fields
        .iter()
        .find(|(own, _)| !WORDS.contains(&own.as_str()))
    {
        return Err(format!(
            "a place has no `{odd}`; it takes {}",
            WORDS.join(", ")
        ));
    }
    if held(fields, "mitre").is_some() {
        return carried(doc, fields);
    }
    if let (Some(x), Some(y)) = (held(fields, "x"), held(fields, "y")) {
        let axis = |name: &str, own: &Value| -> Done<Spot> {
            if let Ok(only) = long(name, own) {
                return Ok(Spot::new(only, only));
            }
            let own = settled(doc, own.clone())?;
            point(name, &own).map(flat)
        };
        return Ok(Spot::new(axis("x", x)?.x, axis("y", y)?.y));
    }
    let near = asked(doc, fields, "near")?;
    let (word, all) = if let Some(value) = held(fields, "cross") {
        let pair = others(doc, acadrust::Handle::NULL, "cross", value)?;
        let [a, b] = pair.as_slice() else {
            return Err("`cross` takes two handles, such as [\"2A\", \"2B\"]".to_owned());
        };
        let all = met(&a.path, &b.path);
        if all.is_empty() {
            return Err(format!(
                "{} and {} never cross, even made longer",
                a.name, b.name
            ));
        }
        ("cross", all)
    } else if let Some((word, value)) = ["end", "middle", "centre"]
        .into_iter()
        .find_map(|word| Some((word, held(fields, word)?)))
    {
        (word, marked(doc, word, value)?)
    } else {
        return Err(
            "a place is [10 mm, 5 mm], or { cross = [\"2A\", \"2B\"] }, { end = \"2A\" }, { middle = \"2A\" }, { centre = \"2A\" }, { x = .., y = .. } or { front = .., top = .., mitre = .. }"
                .to_owned(),
        );
    };
    if let Some(near) = near {
        let best = all
            .iter()
            .min_by(|a, b| a.far(near).total_cmp(&b.far(near)));
        return best.copied().ok_or_else(|| format!("it has no `{word}`"));
    }
    match all.as_slice() {
        [only] => Ok(*only),
        [] => Err(format!("it has no `{word}`")),
        _ => {
            let some: Vec<String> = all.iter().take(6).map(|at| told(*at).to_string()).collect();
            Err(format!(
                "`{word}` can be {}; say which with `near`, a place beside it",
                some.join(" or ")
            ))
        }
    }
}

fn marked(doc: &CadDocument, word: &str, value: &Value) -> Done<Vec<Spot>> {
    let own = value
        .text()
        .ok_or_else(|| format!("`{word}` takes a handle such as \"2A\", got {value}"))?;
    let handle = crate::change::line::edge::named(doc, own)?;
    let entity = doc.get_entity(handle).ok_or("it was deleted before")?;
    if word == "centre"
        && let Some(at) = spot(entity)
    {
        return Ok(vec![flat(at)]);
    }
    let path = crate::change::line::shape::outline(entity);
    let path = path.ok_or_else(|| format!("{own} has no edge to take a place from"))?;
    let mut out: Vec<Spot> = Vec::new();
    for part in &path.parts {
        let ends = [0.0, 1.0].map(|u| part.curve.at(u));
        let all: Vec<Spot> = match (word, &part.curve) {
            ("end", curve) if !curve.full() => ends.to_vec(),
            ("middle", curve) if !curve.full() => {
                let half = curve.walk(0.0, curve.long() / 2.0);
                vec![curve.at(half)]
            }
            ("centre", Curve::Round(own)) => vec![own.at],
            _ => Vec::new(),
        };
        add(&mut out, all);
    }
    Ok(out)
}

fn add(out: &mut Vec<Spot>, all: Vec<Spot>) {
    for at in all {
        if out.iter().all(|own| own.far(at) > NEAR) {
            out.push(at);
        }
    }
}

pub(in crate::change) fn met(a: &Path, b: &Path) -> Vec<Spot> {
    let (mut real, mut longer) = (Vec::new(), Vec::new());
    let on = |path: &Path, at: usize, u: f64| {
        let slack = path
            .parts
            .get(at)
            .map_or(0.0, |own| NEAR / own.curve.long().max(NEAR));
        let last = path.parts.len().saturating_sub(1);
        let within = (-slack..=1.0 + slack).contains(&u);
        let free = !path.closed && (u < 0.0 && at == 0 || u > 1.0 && at == last);
        (within, within || free)
    };
    for (p, one) in a.parts.iter().enumerate() {
        for (q, two) in b.parts.iter().enumerate() {
            for (u, v) in crossings(&one.curve, &two.curve) {
                let (s, t) = (on(a, p, u), on(b, q, v));
                if s.0 && t.0 {
                    add(&mut real, vec![one.curve.at(u)]);
                } else if s.1 && t.1 {
                    add(&mut longer, vec![one.curve.at(u)]);
                }
            }
        }
    }
    if real.is_empty() { longer } else { real }
}

enum Mitre {
    Corner(Spot),
    Line(Spot, Spot),
    Pair(Spot, Spot),
}

fn slanted(line: &Other) -> Done<Mitre> {
    let part = line
        .path
        .parts
        .first()
        .filter(|_| line.path.parts.len() == 1);
    if let Some(Curve::Line(a, b)) = part.map(|own| own.curve) {
        let way = (b - a).unit();
        if (way.x.abs() - way.y.abs()).abs() < 1e-6 {
            return Ok(Mitre::Line(a, way));
        }
    }
    Err(format!(
        "{} is no straight line at 45 deg, so it cannot be the `mitre`",
        line.name
    ))
}

fn mitre(doc: &CadDocument, value: &Value) -> Done<Mitre> {
    if value.text().is_some() {
        let line = others(doc, acadrust::Handle::NULL, "mitre", value)?;
        return slanted(line.first().ok_or("`mitre` names nothing")?);
    }
    let value = settled(doc, value.clone())?;
    if let Value::List(items) = &value
        && let [top @ Value::List(_), side @ Value::List(_)] = items.as_slice()
    {
        let (top, side) = (point("mitre", top)?, point("mitre", side)?);
        return Ok(Mitre::Pair(flat(top), flat(side)));
    }
    point("mitre", &value).map(|own| Mitre::Corner(flat(own)))
}

fn away(to: f64, from: f64, what: &str) -> Done<f64> {
    let by = to - from;
    if by.abs() < NEAR {
        return Err(format!(
            "the {what} view must lie beside the front view, not on it"
        ));
    }
    Ok(by.signum())
}

fn carried(doc: &CadDocument, fields: &Fields) -> Done<Spot> {
    let front = asked(doc, fields, "front")?
        .ok_or("`mitre` needs `front`, a place in the front view, and `top` or `side`")?;
    let (top, side) = (asked(doc, fields, "top")?, asked(doc, fields, "side")?);
    let mitre = mitre(doc, held(fields, "mitre").ok_or("it needs `mitre`")?)?;
    match (top, side) {
        (Some(top), None) => {
            let x = match mitre {
                Mitre::Line(a, way) => (top.y - a.y).mul_add(way.x / way.y, a.x),
                Mitre::Corner(own) => {
                    let out = away(own.x, front.x, "side")?;
                    (top.y - own.y).abs().mul_add(out, own.x)
                }
                Mitre::Pair(above, beside) => {
                    let down = away(above.y, front.y, "top")?;
                    let out = away(beside.x, front.x, "side")?;
                    ((top.y - above.y) * down).mul_add(out, beside.x)
                }
            };
            Ok(Spot::new(x, front.y))
        }
        (None, Some(side)) => {
            let y = match mitre {
                Mitre::Line(a, way) => (side.x - a.x).mul_add(way.y / way.x, a.y),
                Mitre::Corner(own) => {
                    let down = away(own.y, front.y, "top")?;
                    (side.x - own.x).abs().mul_add(down, own.y)
                }
                Mitre::Pair(above, beside) => {
                    let down = away(above.y, front.y, "top")?;
                    let out = away(beside.x, front.x, "side")?;
                    ((side.x - beside.x) * out).mul_add(down, above.y)
                }
            };
            Ok(Spot::new(front.x, y))
        }
        _ => Err(
            "give `front` with `top` for the place in the side view, or `front` with `side` for the top view"
                .to_owned(),
        ),
    }
}
