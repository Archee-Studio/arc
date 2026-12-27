use arc_design::{Design, Fact, Node, Value};
use arc_syntax::Lines as _;
use serde::Deserialize;

use crate::gap::pull;
use crate::gap::unchecked::{Skip, Unchecked};

const PROOF: &str = include_str!("../terms/proof.json");
const SHARES: [&str; 4] = ["ratio", "keeps", "efficiency", "loss"];

#[derive(Deserialize)]
struct Load {
    what: String,
    parts: Vec<String>,
    #[serde(default)]
    words: Vec<String>,
    methods: Vec<String>,
    #[serde(default)]
    place: bool,
    fix: String,
}

impl Load {
    fn holds(&self, node: &Node) -> bool {
        self.parts.contains(&node.of) && library(node)
    }

    fn needed(&self, design: &Design) -> usize {
        let nodes = design.root.walk().filter(|node| self.holds(node));
        nodes.map(|node| node.poses.len().max(1)).sum()
    }

    fn named<'d>(&self, design: &'d Design) -> Option<&'d Fact> {
        let mut facts = design.root.walk().flat_map(|node| {
            let chosen = node.of == "usual_efficiency";
            node.facts.iter().map(move |fact| (chosen, fact))
        });
        let found = facts.find(|(chosen, fact)| {
            let element = *chosen && fact.name == "element";
            match &fact.value {
                Value::Text(text) => element && self.words.contains(text),
                Value::Number(_) => !own(fact) && speaks(&self.words, &fact.name),
                _ => false,
            }
        });
        found.map(|(_, fact)| fact)
    }

    fn done(&self, design: &Design) -> usize {
        let nodes = design.root.walk();
        nodes
            .filter(|node| self.methods.contains(&node.of) && library(node))
            .count()
    }
}

fn loads() -> Result<Vec<Load>, serde_json::Error> {
    serde_json::from_str(PROOF)
}

pub(crate) fn speaks(words: &[String], name: &str) -> bool {
    let known = |word: &str| words.iter().any(|own| own == word);
    name.split('_').any(known)
        && name
            .split('_')
            .all(|word| known(word) || SHARES.contains(&word))
}

pub(crate) fn own(fact: &Fact) -> bool {
    fact.file.starts_with("std/")
}

pub(crate) fn library(node: &Node) -> bool {
    node.facts.iter().any(own)
}

fn stands_behind(name: &str, value: &Value, methods: &str) -> String {
    match value {
        Value::Text(text) => {
            format!("`usual_efficiency` is told `{text}` and no {methods} stands behind it")
        }
        _ => format!("`{name}` is a number and no {methods} stands behind it"),
    }
}

pub(crate) fn open(design: &Design) -> Vec<Unchecked> {
    let found = loads().unwrap_or_default().into_iter().filter_map(|load| {
        let needed = load.needed(design);
        let done = load.done(design);
        let methods: Vec<String> = load
            .methods
            .iter()
            .map(|name| format!("`{name}`"))
            .collect();
        let methods = methods.join(" or ");
        let why = if needed > 0 && done == 0 {
            format!("{needed} here and no {methods}")
        } else if done == 0 {
            let fact = load.named(design)?;
            stands_behind(&fact.name, &fact.value, &methods)
        } else {
            return None;
        };
        Some(Unchecked {
            kind: if load.place {
                Skip::Judged
            } else {
                Skip::Strength
            },
            name: load.what,
            why,
            fix: Some(load.fix),
        })
    });
    found
        .chain(pull::open(design))
        .chain(pull::owed(design))
        .collect()
}

pub(crate) fn show(all: &[Unchecked], out: &mut String) -> bool {
    let open: Vec<&Unchecked> = all
        .iter()
        .filter(|one| one.kind == Skip::Strength)
        .collect();
    if open.is_empty() {
        return false;
    }
    out.line(format_args!(
        "sums: {} still missing, so strength is not proven; the checks below are about sizes and places",
        open.len()
    ));
    for one in open {
        out.line(format_args!("  {}: {}", one.name, one.why));
        if let Some(fix) = &one.fix {
            out.line(format_args!("    fix: {fix}"));
        }
    }
    true
}

#[cfg(test)]
#[path = "strength.test.rs"]
mod tests;
