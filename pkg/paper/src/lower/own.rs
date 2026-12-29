use super::model::Fact;
use super::paper::put;
use super::value::{Quantity, Value};

const TOOTHED: [&str; 4] = ["toothed", "bevel", "worm", "worm wheel"];
const KINDS: [&str; 3] = ["part", "cast", "turned"];
const TEXTS: [(&str, &[&str]); 4] = [
    ("ring", &["inner", "outer"]),
    ("rolling", &["ball", "cylinder", "taper"]),
    ("carries", &["both", "end", "radial"]),
    ("knurl", &["diamond", "straight"]),
];
const LENGTHS: [&str; 2] = ["hex", "throat"];
const ANGLES: [&str; 2] = ["slant", "slope"];
const FLAGS: [&str; 3] = ["whole", "hex_both", "split"];
const TURNS: [&str; 4] = ["angle", "draft", "sweep", "twist"];
const LONG: [i16; 5] = [6, 0, 0, 0, 0];

fn thread(text: &str) -> bool {
    text.strip_prefix('M')
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

fn length(metres: f64) -> Value {
    Value::Number(Quantity::length((metres * 1e9).round() / 1e6))
}

pub(super) fn banded(name: &str, low: f64, high: f64) -> Option<(Value, Value)> {
    if TURNS.contains(&name) {
        return None;
    }
    let half = (high - low) / 2.0;
    let limits = Value::List(vec![length(half), length(-half)]);
    Some((length(f64::midpoint(low, high)), limits))
}

pub(super) fn tolerate(facts: &mut Vec<Fact>, bands: Vec<(String, Value)>) {
    if bands.is_empty() {
        return;
    }
    let cad = facts.iter().find(|fact| fact.name == "cad").map(|f| &f.value);
    let mut fields = match cad {
        Some(Value::Record(fields)) => fields.clone(),
        _ => Vec::new(),
    };
    let told = fields.iter().find(|(name, _)| name == "tolerances");
    let mut limits = match told {
        Some((_, Value::Record(limits))) => limits.clone(),
        _ => Vec::new(),
    };
    for (name, band) in bands {
        if !limits.iter().any(|(known, _)| *known == name) {
            limits.push((name, band));
        }
    }
    put(&mut fields, "tolerances", Value::Record(limits));
    facts.retain(|fact| fact.name != "cad");
    facts.push(Fact::new("cad".to_owned(), Value::Record(fields), false, false));
}

pub(super) fn read(facts: &mut Vec<Fact>, solid: bool) {
    let own = |name: &str| facts.iter().find(|fact| fact.name == name).map(|f| &f.value);
    let given = own("cad");
    let mut found: Vec<(&str, Value)> = Vec::new();
    let word = |name: &str| own(name).and_then(Value::text);
    let kind = word("kind");
    if let Some(kind) = kind.filter(|kind| KINDS.contains(kind) || TOOTHED.contains(kind)) {
        found.push(("kind", Value::Text(kind.to_owned())));
        if kind == "turned" {
            found.push(("whole", Value::Flag(true)));
        }
        if TOOTHED.contains(&kind) {
            if let Some(pitch) = own("pitch_d").filter(|value| value.number().is_some()) {
                found.push(("circles", Value::List(vec![pitch.clone()])));
            }
            if let Some(grade) = word("accuracy").filter(|grade| !grade.is_empty()) {
                found.push(("accuracy", Value::Text(grade.to_owned())));
            }
        }
        if kind == "cast"
            && let Some(words) = word("cast").filter(|words| !words.is_empty())
        {
            found.push(("cast", Value::Text(words.to_owned())));
        }
    }
    if solid && kind == Some("teeth") {
        found.push(("hatch", Value::Flag(false)));
    }
    for (name, words) in TEXTS {
        if let Some(text) = word(name).filter(|text| words.contains(text)) {
            found.push((name, Value::Text(text.to_owned())));
            if matches!(name, "ring" | "rolling") {
                found.push(("dims", Value::Flag(false)));
            }
            if name == "rolling" {
                found.push(("hatch", Value::Flag(false)));
            }
        }
    }
    let sized = |name: &str, angle: bool| {
        own(name).filter(|value| {
            value.number().is_some_and(|size| {
                size.base != 0.0 && if angle { size.angle().is_some() } else { size.dims == LONG }
            })
        })
    };
    for name in LENGTHS {
        found.extend(sized(name, false).map(|value| (name, value.clone())));
    }
    for name in ANGLES {
        found.extend(sized(name, true).map(|value| (name, value.clone())));
    }
    for name in FLAGS {
        if own(name).and_then(Value::flag) == Some(true) {
            found.push((name, Value::Flag(true)));
        }
    }
    if solid && let Some(size) = word("thread").filter(|size| thread(size)) {
        found.push(("thread", Value::Text(size.to_owned())));
    }
    found.retain(|(name, _)| given.and_then(|cad| cad.field(name)).is_none());
    if found.is_empty() {
        return;
    }
    let mut fields = match given {
        Some(Value::Record(fields)) => fields.clone(),
        _ => Vec::new(),
    };
    for (name, value) in found {
        put(&mut fields, name, value);
    }
    facts.retain(|fact| fact.name != "cad");
    facts.push(Fact::new("cad".to_owned(), Value::Record(fields), false, false));
}
