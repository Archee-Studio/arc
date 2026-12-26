use std::collections::HashMap;

use arc_design::{Design, Fact, Node, Value};
use arc_syntax::{ExprKind, Source, expression};

use super::graph::{Graph, Place};
use super::head::Heads;
use super::judge::{Row, force};
use super::speech::Speech;

const SENTENCE: usize = 6;

pub(super) struct Page<'p, 'd> {
    pub(super) design: &'d Design,
    pub(super) graph: &'p Graph<'d>,
    pub(super) speech: Speech,
    pub(super) rows: &'p [Row<'d>],
    pub(super) heads: &'p Heads<'d>,
    pub(super) titles: HashMap<&'d str, String>,
}

pub(super) fn differing<'d>(node: &'d Node, others: &[&'d Node]) -> Vec<&'d Fact> {
    let plain = |fact: &&Fact| {
        fact.input && !fact.hidden && matches!(fact.value, Value::Number(_) | Value::Text(_))
    };
    let differs = |fact: &&Fact| {
        let mut others = others.iter().filter_map(|other| other.fact(&fact.name));
        others.any(|other| *other != fact.value)
    };
    let mut found: Vec<&Fact> = node.facts.iter().filter(plain).filter(differs).collect();
    let turning = |fact: &Fact| {
        fact.value
            .number()
            .is_some_and(|number| number.dims[..4] == [0, 0, -arc_syntax::DIM_STEP, 0])
    };
    let text = |fact: &Fact| fact.value.text().is_some();
    found.sort_by_key(|fact| (!text(fact), !turning(fact), !force(&fact.value)));
    found
}

pub(super) fn titles<'d>(
    root: &'d Node,
    heads: &Heads<'d>,
    speech: Speech,
) -> HashMap<&'d str, String> {
    let nodes: Vec<&Node> = heads.all.iter().map(|head| head.node).collect();
    let mut out = HashMap::new();
    for node in &nodes {
        let title = speech.title(node);
        let same = |other: &&&Node| other.path != node.path && speech.title(other) == title;
        let others: Vec<&Node> = nodes.iter().filter(same).copied().collect();
        let title = if others.is_empty() {
            title
        } else {
            format!("{title} ({})", qualified(node, &others, speech))
        };
        out.insert(node.path.as_str(), title);
    }
    out.insert(&root.path, speech.title(root));
    out
}

fn authored(node: &Node) -> Option<&str> {
    node.fact("name")
        .and_then(Value::text)
        .map(str::trim)
        .filter(|name| !name.is_empty() && !name.eq_ignore_ascii_case(&node.of))
}

fn meaningful(label: &str) -> bool {
    label.chars().filter(|c| c.is_alphabetic()).count() >= 2
        && label
            .chars()
            .all(|c| c.is_alphabetic() || c.is_whitespace())
}

fn relative(node: &Node, speech: Speech) -> Option<String> {
    let mut parts = node.path.split('.');
    parts.next();
    let segs: Vec<String> = parts.map(|part| speech.home(part)).collect();
    (!segs.is_empty() && segs.iter().all(|seg| meaningful(seg))).then(|| segs.join(" / "))
}

pub(super) fn qualified(node: &Node, others: &[&Node], speech: Speech) -> String {
    if let Some(name) = authored(node)
        && !others.iter().any(|other| authored(other) == Some(name))
    {
        return speech.part(name).replace('_', " ");
    }
    let label = speech.home(&node.name);
    if meaningful(&label) && !others.iter().any(|other| speech.home(&other.name) == label) {
        return label;
    }
    if let Some(rel) = relative(node, speech)
        && !others
            .iter()
            .any(|other| relative(other, speech).as_deref() == Some(rel.as_str()))
    {
        return rel;
    }
    let found = differing(node, others);
    let same = |fact: &&&Fact| {
        others
            .iter()
            .any(|other| other.fact(&fact.name) == Some(&fact.value))
    };
    let one = |fact: &Fact| {
        format!(
            "{} = {}",
            speech.label(node, &fact.name, &fact.value),
            speech.shown(&fact.value)
        )
    };
    if let Some(first) = found.first().filter(|fact| !same(fact)) {
        return one(first);
    }
    let two: Vec<String> = found.iter().take(2).map(|fact| one(fact)).collect();
    if two.is_empty() {
        label
    } else {
        two.join(", ")
    }
}

impl<'d> Page<'_, 'd> {
    pub(super) fn step(&self, path: &str) -> String {
        let home = self.heads.home(path).and_then(|at| self.heads.all.get(at));
        let path = home.map_or(self.design.root.path.as_str(), |head| &head.node.path);
        self.titles.get(path).cloned().unwrap_or_default()
    }

    pub(super) fn order(&self, path: &str) -> usize {
        self.heads.home(path).unwrap_or(usize::MAX)
    }

    pub(super) fn pointed(&self, row: &Row<'d>) -> Option<(Place<'d>, String)> {
        let sides = row.sides.as_ref()?;
        let (expr, _) = expression(&Source::new("", sides.left.as_str()));
        let ExprKind::Path(path) = expr?.kind else {
            return None;
        };
        let (place, _) = self.graph.find(sides.node, &path)?;
        let name = self
            .speech
            .label(place.node, &place.fact.name, &place.fact.value);
        Some((place, name))
    }

    pub(super) fn left(&self, row: &Row<'d>) -> Option<(&'d str, &'d str)> {
        let (place, _) = self.pointed(row)?;
        Some(self.graph.origin(place).spot())
    }

    pub(super) fn listed(&self, node: &Node, facts: &[&Fact]) -> String {
        let one = |fact: &&Fact| -> Option<String> {
            let name = self.speech.label(node, &fact.name, &fact.value);
            match &fact.value {
                Value::Number(number) => Some(format!("{name} {}", self.speech.number(number))),
                Value::Text(text)
                    if !text.is_empty() && text.split_whitespace().count() < SENTENCE =>
                {
                    Some(format!("{name} {}", self.speech.name_or(text)))
                }
                Value::Record(fields) => {
                    let numbers = fields.iter().filter_map(|(name, value)| {
                        let number = value.number()?;
                        (number.base != 0.0).then(|| {
                            format!(
                                "{} {}",
                                self.speech.label(node, name, value),
                                self.speech.number(number)
                            )
                        })
                    });
                    let numbers: Vec<String> = numbers.collect();
                    (!numbers.is_empty()).then(|| format!("{name} ({})", numbers.join(", ")))
                }
                _ => None,
            }
        };
        facts.iter().filter_map(one).collect::<Vec<_>>().join("; ")
    }
}
