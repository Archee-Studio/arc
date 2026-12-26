use arc_design::{Design, Fact, Node, Value};
use serde::Deserialize;

use crate::folder::record::Problem;
use crate::gap::stray::problem;
use crate::gap::unchecked::{Skip, Unchecked};
use crate::strength::{library, own, speaks};

const PULL: &str = include_str!("../../terms/pull.json");
const ENOUGH: f64 = 0.9;
const SAME: f64 = 1e-9;

#[derive(Deserialize)]
struct End {
    part: String,
    pulls: Vec<String>,
    side: Option<String>,
    only: Option<String>,
}

#[derive(Deserialize)]
struct Pull {
    what: String,
    ends: Vec<End>,
    words: Vec<String>,
    sums: Vec<String>,
    force: String,
    speed: String,
    ratio: String,
    gave: String,
    lost: String,
    carry: String,
    fix: String,
    joint: Joint,
}

#[derive(Deserialize)]
struct Joint {
    what: String,
    parts: Vec<String>,
    why: String,
    fix: String,
}

struct Stub<'d> {
    node: &'d Node,
    fact: &'d Fact,
    pull: f64,
    said: String,
    silent: bool,
}

impl Stub<'_> {
    fn takes(&self, sum: &Node, force: &str) -> bool {
        let named = format!("{}.{force}", sum.name);
        let size = number(sum, force);
        self.said.contains(&named)
            || (size > 0.0 && (self.pull - size).abs() <= (1.0 - ENOUGH) * size)
    }
}

struct Source<'d> {
    name: String,
    node: &'d Node,
    fact: &'d Fact,
}

fn number(node: &Node, name: &str) -> f64 {
    match node.fact(name) {
        Some(Value::Number(size)) => size.base,
        _ => 0.0,
    }
}

impl Pull {
    fn stubs<'d>(&self, design: &'d Design) -> Vec<Stub<'d>> {
        let found = design.root.walk().flat_map(|node| {
            let ends = self.ends.iter().filter(move |end| end.part == node.of);
            ends.map(move |end| (node, end))
        });
        let found = found.filter_map(|(node, end)| {
            let side = end.side.as_ref().and_then(|side| node.fact(side));
            let side = match side {
                Some(Value::Text(text)) => Some(text.as_str()),
                _ => None,
            };
            let wanted = end.only.as_deref().is_none_or(|only| side == Some(only));
            if !library(node) || side == Some("none") || !wanted {
                return None;
            }
            let facts = || {
                let pulls = end.pulls.iter();
                pulls.filter_map(|name| node.facts.iter().find(|fact| fact.name == *name))
            };
            let pull = facts()
                .map(|fact| number(node, &fact.name))
                .fold(0.0, f64::hypot);
            let given = facts().any(|fact| !own(fact) && fact.origin.is_some());
            let said = facts().map(|fact| fact.formula.as_str()).collect();
            Some(Stub {
                node,
                fact: facts().next()?,
                pull,
                said,
                silent: pull <= 0.0 && !given,
            })
        });
        found.collect()
    }

    fn source<'d>(&self, design: &'d Design, stubs: &[Stub<'_>]) -> Option<Source<'d>> {
        let carried = |sum: &Node| stubs.iter().any(|stub| stub.takes(sum, &self.force));
        let sums = |node: &&Node| self.sums.contains(&node.of) && library(node);
        let mut sums = design.root.walk().filter(sums).peekable();
        if sums.peek().is_some() {
            let loose = sums.find(|node| !carried(node))?;
            return Some(Source {
                name: loose.path.clone(),
                node: loose,
                fact: loose.facts.iter().find(|fact| fact.name == self.force)?,
            });
        }
        let typed = |fact: &&Fact| {
            matches!(fact.value, Value::Number(_)) && !own(fact) && speaks(&self.words, &fact.name)
        };
        let found = design.root.walk().find_map(|node| {
            let fact = node.facts.iter().find(typed)?;
            Some(Source {
                name: fact.name.clone(),
                node,
                fact,
            })
        });
        found.filter(|_| stubs.iter().all(|stub| stub.pull <= 0.0))
    }
}

pub(crate) struct Carry {
    pub(crate) file: String,
    pub(crate) line: usize,
    pub(crate) name: String,
    pub(crate) of: String,
    pub(crate) field: String,
    pub(crate) from: String,
    pub(crate) said: String,
}

fn parent(path: &str) -> &str {
    path.rsplit_once('.').map_or("", |(head, _)| head)
}

fn same(one: f64, other: f64) -> bool {
    one > 0.0 && (one - other).abs() <= SAME * one.max(other)
}

impl Pull {
    fn turns(&self, stub: &Stub<'_>, sum: &Node) -> bool {
        let speed = number(stub.node, &self.speed);
        let driving = number(sum, &self.speed);
        let ratio = number(sum, &self.ratio);
        let driven = if ratio > 0.0 { driving / ratio } else { 0.0 };
        parent(&stub.node.path) == parent(&sum.path)
            && (same(speed, driving) || same(speed, driven))
    }

    fn carries(&self, design: &Design) -> Vec<Carry> {
        let stubs = self.stubs(design);
        let carried = |sum: &Node| stubs.iter().any(|stub| stub.takes(sum, &self.force));
        let sums = design
            .root
            .walk()
            .filter(|node| self.sums.contains(&node.of) && library(node) && !carried(node));
        let found = sums.filter_map(|sum| {
            let mut turning = stubs
                .iter()
                .filter(|stub| stub.silent && self.turns(stub, sum));
            let stub = turning.next().filter(|_| turning.next().is_none())?;
            let (file, line) = design.line(&stub.node.path)?;
            let from = format!("{}.{}", sum.name, self.force);
            let said = self
                .gave
                .replace("{from}", &from)
                .replace("{end}", &format!("{}.{}", stub.node.path, stub.fact.name))
                .replace("{sum}", &sum.path);
            Some(Carry {
                file: file.to_owned(),
                line,
                name: stub.node.name.clone(),
                of: stub.node.of.clone(),
                field: stub.fact.name.clone(),
                from,
                said,
            })
        });
        found.collect()
    }
}

pub(crate) fn carries(design: &Design) -> Vec<Carry> {
    pull().map(|pull| pull.carries(design)).unwrap_or_default()
}

pub(crate) fn written(text: &str, carry: &Carry) -> Option<String> {
    let head: usize = text
        .split_inclusive('\n')
        .take(carry.line.saturating_sub(1))
        .map(str::len)
        .sum();
    let call = format!("{} = {} {{", carry.name, carry.of);
    let open = head + text.get(head..)?.find(&call)? + call.len();
    let mut depth = 1usize;
    let mut close = None;
    for (at, sign) in text.get(open..)?.char_indices() {
        match sign {
            '{' => depth += 1,
            '}' if depth == 1 => {
                close = Some(open + at);
                break;
            }
            '}' => depth -= 1,
            _ => {}
        }
    }
    let close = close?;
    let before = text.get(open..close)?.trim_end();
    let joint = if before.trim().is_empty() || before.ends_with(',') {
        " "
    } else {
        ", "
    };
    let added = format!("{before}{joint}{} = {} ", carry.field, carry.from);
    Some(format!(
        "{}{added}{}",
        text.get(..open)?,
        text.get(close..)?
    ))
}

fn pull() -> Result<Pull, serde_json::Error> {
    serde_json::from_str(PULL)
}

pub(crate) fn open(design: &Design) -> Vec<Unchecked> {
    let Ok(pull) = pull() else {
        return Vec::new();
    };
    let stubs = pull.stubs(design).into_iter().filter(|stub| stub.silent);
    let open = stubs.map(|stub| Unchecked {
        kind: Skip::Strength,
        name: pull.what.clone(),
        why: format!(
            "`{}` has an end that sticks out, and its `{}` is 0",
            stub.node.path, stub.fact.name
        ),
        fix: Some(pull.fix.clone()),
    });
    open.collect()
}

pub(crate) fn owed(design: &Design) -> Option<Unchecked> {
    let pull = pull().ok()?;
    let joined = |node: &Node| pull.joint.parts.contains(&node.of) && library(node);
    if design.root.walk().any(joined) {
        return None;
    }
    let stubs = pull.stubs(design);
    let silent = stubs.iter().filter(|stub| stub.silent).count();
    let carried = |sum: &Node| stubs.iter().any(|stub| stub.takes(sum, &pull.force));
    let sums = |node: &&Node| pull.sums.contains(&node.of) && library(node) && !carried(node);
    let loose = design.root.walk().filter(sums).count();
    (silent > loose).then(|| Unchecked {
        kind: Skip::Strength,
        name: pull.joint.what.clone(),
        why: pull.joint.why.clone(),
        fix: Some(pull.joint.fix.clone()),
    })
}

pub(crate) fn lost(design: &Design) -> Option<Problem> {
    let pull = pull().ok()?;
    let stubs = pull.stubs(design);
    let silent = stubs.iter().any(|stub| stub.silent);
    let source = pull.source(design, &stubs).filter(|_| silent)?;
    let message = pull.lost.replace("{sum}", &source.name);
    Some(problem(
        source.node,
        source.fact,
        message,
        pull.carry.clone(),
    ))
}

#[cfg(test)]
#[path = "pull.test.rs"]
mod tests;
