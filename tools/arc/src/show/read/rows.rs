use arc_design::{Design, Fact, Ground, Node, Quantity, Value};
use arc_solid::Body;
use arc_syntax::Origin;
use serde::Serialize;

use super::Lost;
use super::Model;
use super::Prose;
use super::Seen;
use super::is_prose_fact;
use super::kind_of;
use super::models;
use super::pick::{Pick, listed};
use super::seek;
use crate::folder::find::Broken;
use crate::show::land::{Landed, landed};

const LANDED: &str = "landed";

#[derive(Clone, Copy)]
pub(crate) struct Wish {
    pub(crate) deep: bool,
    pub(crate) hidden: bool,
    pub(crate) why: bool,
    pub(crate) prose: Prose,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Told<'d> {
    Number(f64),
    Plain(&'d Value),
    Place(Box<Landed>),
    Nothing,
}

#[derive(Serialize)]
struct Why<'d> {
    formula: &'d str,
    file: &'d str,
    line: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    origin: Option<&'d Origin>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    rests: Vec<&'d Ground>,
}

#[derive(Serialize)]
struct Row<'d> {
    path: String,
    name: String,
    value: Told<'d>,
    unit: String,
    text: String,
    #[serde(flatten)]
    why: Option<Why<'d>>,
    #[serde(flatten)]
    lost: Option<Lost>,
}

fn row<'d>(design: &'d Design, node: &'d Node, fact: &'d Fact, wish: Wish) -> Row<'d> {
    let shown = fact.value.number().map(Quantity::shown);
    let number = shown
        .as_ref()
        .and_then(|(number, _)| number.parse::<f64>().ok());
    let text = match &fact.value {
        Value::Text(text) => text.clone(),
        Value::Thing { path, .. } => kind_of(node, &fact.name).unwrap_or(path).to_owned(),
        value => value.to_string(),
    };
    let value = match (&fact.value, number) {
        (Value::Number(_), Some(number)) => Told::Number(number),
        (Value::Number(_), None) => Told::Nothing,
        (value, _) => Told::Plain(value),
    };
    Row {
        path: format!("{}.{}", node.path, fact.name),
        name: fact.name.clone(),
        value,
        unit: shown.map_or_else(String::new, |(_, unit)| unit),
        text,
        why: wish.why.then(|| Why {
            formula: &fact.formula,
            file: &fact.file,
            line: fact.line,
            origin: fact.origin.as_ref(),
            rests: design.under(&fact.rests).collect(),
        }),
        lost: None,
    }
}

fn place<'d>(one: Landed) -> Row<'d> {
    Row {
        path: format!("{}.{LANDED}", one.path),
        name: LANDED.to_owned(),
        unit: String::new(),
        text: one.place.clone(),
        value: Told::Place(Box::new(one)),
        why: None,
        lost: None,
    }
}

fn below<'d>(
    design: &'d Design,
    bodies: &[Body],
    node: &'d Node,
    wish: Wish,
    pick: Pick<'_>,
) -> Vec<Row<'d>> {
    let own = |node: &'d Node| -> Vec<Row<'d>> {
        let facts = node.facts.iter();
        let facts = facts.filter(|fact| {
            if is_prose_fact(&fact.name) {
                wish.prose == Prose::Show || pick.prose_asked(&fact.name)
            } else {
                wish.hidden || !fact.hidden
            }
        });
        facts.map(|fact| row(design, node, fact, wish)).collect()
    };
    let mut rows: Vec<Row<'d>> = if wish.deep {
        node.walk().flat_map(own).collect()
    } else {
        own(node)
    };
    let places = landed(design, bodies, &node.path).into_iter();
    let places = places.filter(|one| wish.deep || one.path == node.path);
    rows.extend(places.map(place));
    rows
}

fn missing<'d>(path: &str, lost: Lost) -> Row<'d> {
    Row {
        path: path.to_owned(),
        name: path.rsplit('.').next().unwrap_or(path).to_owned(),
        value: Told::Nothing,
        unit: String::new(),
        text: String::new(),
        why: None,
        lost: Some(lost),
    }
}

impl Model {
    fn rows(&self, rest: &str, asked: &str, wish: Wish, pick: Pick<'_>) -> Vec<Row<'_>> {
        match seek(&self.design.root, rest) {
            Seen::Fact(node, fact) => vec![row(&self.design, node, fact, wish)],
            Seen::Node(node) => below(&self.design, &self.bodies, node, wish, pick),
            Seen::Nothing(node, step) => {
                let lost = Lost::of(&self.design, node, step, rest);
                vec![missing(asked, lost)]
            }
            Seen::Within(node, fact, step) => {
                vec![missing(asked, Lost::within(node, fact, step, "FILE"))]
            }
        }
    }
}

pub(crate) fn rows(
    file: &str,
    paths: &[String],
    wish: Wish,
    pick: Pick<'_>,
    params: Option<&str>,
) -> Result<(String, bool), Broken> {
    let (asked, models) = models(file, paths, params)?;
    let mut out = Vec::new();
    for (index, (root, rest)) in asked.iter().enumerate() {
        let Some(model) = models.iter().find(|model| model.root == *root) else {
            continue;
        };
        let path = paths.get(index).map_or(root.as_str(), String::as_str);
        out.extend(model.rows(rest, path, wish, pick));
    }
    Ok(listed(&out, pick)?)
}

#[cfg(test)]
#[path = "rows.test.rs"]
mod tests;
