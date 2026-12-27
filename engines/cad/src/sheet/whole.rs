mod audit;
mod drive;
mod finish;
mod kind;
mod owed;
mod pass;
mod teeth;

use arc_design::{Design, Fact, Node, Value};
use arc_solid::Body;

use crate::standard::ruled;

pub use drive::{Spin, drive, shafts};
pub(in crate::sheet) use kind::Kind;
pub use owed::{Gap, Lack};
pub use pass::{handed, numbered, paged, tallied};

const OWN: [&str; 5] = ["sheets", "heat", "accuracy", "cast", "teeth"];

fn cad(root: &mut Node) -> Option<&mut Vec<(String, Value)>> {
    let fact = root.facts.iter_mut().find(|fact| fact.name == "cad")?;
    match &mut fact.value {
        Value::Record(fields) => Some(fields),
        _ => None,
    }
}

fn told(root: &mut Node, name: &str, value: Value) {
    match root.facts.iter_mut().find(|fact| fact.name == name) {
        Some(fact) => fact.value = value,
        None => root.facts.push(Fact {
            name: name.to_owned(),
            value,
            formula: String::new(),
            input: false,
            hidden: true,
            file: String::new(),
            line: 0,
            spot: None,
            origin: None,
            rests: Vec::new(),
        }),
    }
}

fn put(fields: &mut Vec<(String, Value)>, name: &str, value: Value) {
    match fields.iter_mut().find(|(known, _)| known == name) {
        Some((_, known)) => *known = value,
        None => fields.push((name.to_owned(), value)),
    }
}

fn listed(old: Option<&Value>, more: Vec<Value>) -> Value {
    let old = match old {
        Some(Value::List(old)) => old.clone(),
        Some(one) => vec![one.clone()],
        None => Vec::new(),
    };
    Value::List(old.into_iter().chain(more).collect())
}

fn joined(old: Option<&Value>, more: Vec<Value>) -> Value {
    match old {
        Some(Value::Record(fields)) => {
            let mut fields = fields.clone();
            let lines = fields.iter().find(|(name, _)| name == "lines");
            let lines = listed(lines.map(|(_, lines)| lines), more);
            put(&mut fields, "lines", lines);
            Value::Record(fields)
        }
        old => listed(old, more),
    }
}

fn add(root: &mut Node, name: &str, more: Vec<Value>) {
    if more.is_empty() {
        return;
    }
    let Some(fields) = cad(root) else { return };
    let old = fields.iter().find(|(known, _)| known == name);
    let old = old.map(|(_, old)| old);
    let value = if name == "notes" {
        joined(old, more)
    } else {
        listed(old, more)
    };
    put(fields, name, value);
}

fn text(value: &Value, name: &str, usual: &str) -> String {
    let found = value.field(name).and_then(Value::text);
    found.unwrap_or(usual).to_owned()
}

fn bare(node: &mut Node) {
    if let Some(fields) = cad(node) {
        fields.retain(|(name, _)| !OWN.contains(&name.as_str()));
    }
    node.nodes.iter_mut().for_each(bare);
}

pub(super) fn fill(root: &mut Node, bodies: usize) {
    for owed in Kind::of(root, bodies).owes() {
        owed.settle(root);
    }
    bare(root);
}

pub(super) fn audit(root: &Node, bodies: &[Body]) -> Vec<Gap> {
    audit::checks(root, bodies)
}

#[must_use]
pub fn gaps(design: &Design, bodies: &[Body]) -> Vec<Gap> {
    let mut root = ruled(design, &mut Vec::new()).root;
    let kind = Kind::of(&root, bodies.len());
    let owes = kind.owes().iter();
    let mut out: Vec<Gap> = owes.filter_map(|owed| owed.settle(&mut root)).collect();
    out.extend(audit::checks(&root, bodies));
    out
}
