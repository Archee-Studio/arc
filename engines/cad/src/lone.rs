use arc_design::{Design, Fact, Quantity, Value};
use arc_solid::Body;

use crate::camera::VIEWS;
use crate::sheet::{Note, compose};
use crate::{Item, P2, Sheet};

const WHOLE: [&str; 13] = [
    "views", "frame", "sheet", "title", "tables", "notes", "parts", "details", "aux", "marks",
    "dims", "turn", "scale",
];

pub fn lone(
    design: &Design,
    bodies: &[Body],
    view: &str,
    scale: Option<f64>,
) -> Result<(Sheet, Vec<Note>), String> {
    if !VIEWS.contains(&view) {
        let known = VIEWS.join(", ");
        return Err(format!("there is no view `{view}`\n    fix: use {known}\n"));
    }
    let mut design = design.clone();
    let facts = &mut design.root.facts;
    let old = facts.iter().position(|fact| fact.name == "cad");
    let mut fact = old.map_or_else(
        || Fact {
            name: "cad".to_owned(),
            value: Value::Record(Vec::new()),
            formula: String::new(),
            input: false,
            hidden: false,
            file: String::new(),
            line: 0,
            spot: None,
            origin: None,
            rests: Vec::new(),
        },
        |index| facts.remove(index),
    );
    if let Value::Record(fields) = &mut fact.value {
        let keep = if scale.is_some() { 12 } else { 3 };
        fields.retain(|(name, _)| !WHOLE.iter().take(keep).any(|own| own == name));
        fields.push(("views".to_owned(), Value::Text(view.to_owned())));
        fields.push(("frame".to_owned(), Value::Flag(false)));
        if let Some(scale) = scale {
            fields.push(("dims".to_owned(), Value::Flag(false)));
            let scale = Quantity {
                base: scale,
                dims: [0; 5],
                unit: None,
                fit: None,
                worked: false,
            };
            fields.push(("scale".to_owned(), Value::Number(scale)));
        }
    }
    facts.push(fact);
    let (sheet, mut notes) = compose(&design, bodies, &Vec::new);
    notes.retain(|note| !note.0.contains("add a view"));
    Ok((sheet, notes))
}

#[must_use]
pub fn reach(items: &[Item]) -> Option<(P2, P2)> {
    crate::sheet::extent(items).map(|area| (area.low, area.high))
}
