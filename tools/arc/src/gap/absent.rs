use std::sync::Arc;

use arc_cad::{Inputs, Item, Sheet, Words};
use arc_design::{Design, Fact, Quantity, Value};
use arc_solid::Body;
use arc_syntax::Basis;

use crate::ask::note::Note;
use crate::folder::cache::laid::Laid;

const NEAR: f64 = 0.006;

fn texts<'s>(item: &'s Item, out: &mut Vec<&'s str>) {
    match item {
        Item::Words(Words { text, .. }) => out.push(text),
        Item::Dim(dim) => out.push(&dim.label),
        Item::Angle(angle) => out.push(&angle.label),
        Item::Radius(radius) => out.push(&radius.label),
        Item::Sign(sign) => {
            sign.parts.iter().for_each(|part| texts(part, out));
            out.extend(sign.tags.iter().map(|tag| tag.words.text.as_str()));
        }
        Item::Fill(_)
        | Item::Shade { .. }
        | Item::Stroke(_)
        | Item::Hatch(_)
        | Item::Arrow { .. }
        | Item::Lead(_) => {}
    }
}

fn numbers(text: &str) -> Vec<f64> {
    let counted = text.split_once(". ").filter(|(first, _)| {
        let mut letters = first.chars();
        letters.all(|letter| letter.is_ascii_digit())
    });
    let text = counted.map_or(text, |(_, rest)| rest);
    let mut out = Vec::new();
    let part = |letter: char| !(letter.is_ascii_digit() || ".,:".contains(letter));
    for word in text.split(part) {
        let word = word.trim_matches(['.', ',', ':']).replace(',', ".");
        let Ok(value) = word.parse::<f64>() else {
            continue;
        };
        out.push(value);
        if text.contains(['\u{2300}', '\u{d8}']) {
            out.push(value / 2.0);
        }
        if text.contains('R') {
            out.push(2.0 * value);
        }
    }
    out
}

fn written(sheet: &Sheet) -> Vec<f64> {
    let mut all = Vec::new();
    for item in sheet.items.iter().chain(&sheet.frame) {
        texts(item, &mut all);
    }
    let all = all.iter().map(|text| text.replace(&sheet.name, ""));
    all.flat_map(|text| numbers(&text)).collect()
}

fn size(fact: &Fact) -> Option<f64> {
    let given = fact.origin.as_ref()?.basis == Basis::Given;
    let Value::Number(size) = &fact.value else {
        return None;
    };
    let degrees = size.angle().map(f64::to_degrees);
    let value =
        degrees.or_else(|| (size.dims == Quantity::length(0.0).dims).then_some(size.base))?;
    (fact.input && given && value.abs() > NEAR).then_some(value.abs())
}

pub(crate) fn absent(
    design: &Design,
    bodies: &[Body],
    inputs: Inputs<'_>,
    laid: &dyn Fn() -> Arc<Laid>,
) -> Vec<Note> {
    let sizes = design.root.facts.iter();
    let mut sizes: Vec<(&Fact, f64)> = sizes.filter_map(|fact| Some((fact, size(fact)?))).collect();
    if sizes.is_empty() || bodies.len() != 1 {
        return Vec::new();
    }
    let shown = written(&laid().0);
    sizes.retain(|(_, size)| !shown.iter().any(|known| (known - size).abs() < NEAR));
    if sizes.is_empty() {
        return Vec::new();
    }
    let moved = inputs();
    let drives = |name: &str| {
        let mut own = moved.iter().filter(|input| input.name == name);
        own.any(|input| input.bodies != bodies)
    };
    sizes.retain(|(fact, _)| drives(&fact.name));
    let note = |(fact, _): (&Fact, f64)| Note {
        file: fact.file.clone(),
        line: fact.line,
        at: format!("{}.{}", design.root.path, fact.name),
        message: format!("{} is given, but the sheet shows it nowhere", fact.value),
        fix: "add it with `cad = { dims = [{ length = [\"FROM\", \"TO\"] }] }`, or write it in `notes`",
    };
    sizes.into_iter().map(note).collect()
}
