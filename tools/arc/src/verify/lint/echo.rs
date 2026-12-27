use std::collections::HashMap;

use arc_design::{Check, Design, Fact, Node, Value};
use arc_syntax::{Expr, ExprKind, Op, Path, Source, expression};

use crate::ask::note::Note;

const HOPS: usize = 32;
const HINTS: [&str; 9] = [
    "about", "cad", "cae", "cam", "cfd", "dfm", "dossier", "mesh", "source",
];

#[derive(Clone, Copy)]
struct Place<'d> {
    node: &'d Node,
    fact: &'d Fact,
}

struct Found<'d> {
    place: Place<'d>,
    rest: Vec<String>,
}

struct Tree<'d> {
    nodes: HashMap<&'d str, &'d Node>,
    homes: HashMap<&'d str, &'d Node>,
}

fn parsed(text: &str) -> Option<Expr> {
    let (expr, reports) = expression(&Source::new("", text));
    expr.filter(|_| reports.is_empty())
}

fn names(path: &Path) -> Vec<String> {
    path.names.iter().map(|name| name.text.clone()).collect()
}

fn paths<'e>(expr: &'e Expr, out: &mut Vec<&'e Path>) {
    match &expr.kind {
        ExprKind::Path(path) => out.push(path),
        ExprKind::List(items) | ExprKind::Call { args: items, .. } => {
            items.iter().for_each(|item| paths(item, out));
        }
        ExprKind::Record { fields, .. } => {
            fields.iter().for_each(|field| paths(&field.value, out));
        }
        ExprKind::Negate(inner) | ExprKind::Not(inner) => paths(inner, out),
        ExprKind::Binary(_, a, b) | ExprKind::Coalesce(a, b) => {
            paths(a, out);
            paths(b, out);
        }
        _ => {}
    }
}

impl<'d> Tree<'d> {
    fn new(design: &'d Design) -> Self {
        let mut tree = Self {
            nodes: HashMap::new(),
            homes: HashMap::new(),
        };
        for node in design.root.walk() {
            tree.nodes.insert(&node.path, node);
            for inner in &node.nodes {
                tree.homes.insert(&inner.path, node);
            }
        }
        tree
    }

    fn find(&self, scope: &'d Node, names: &[String]) -> Option<Found<'d>> {
        let mut at = scope;
        for (index, name) in names.iter().enumerate() {
            let last = index + 1 == names.len();
            if !last && let Some(inner) = at.nodes.iter().find(|inner| inner.name == *name) {
                at = inner;
                continue;
            }
            let fact = at.facts.iter().find(|fact| fact.name == *name)?;
            if let (Value::Thing { path, .. }, false) = (&fact.value, last) {
                at = self.nodes.get(path.as_str())?;
                continue;
            }
            return Some(Found {
                place: Place { node: at, fact },
                rest: names.get(index + 1..).unwrap_or_default().to_vec(),
            });
        }
        None
    }

    fn step(&self, scope: &'d Node, found: &Found<'d>) -> Option<Found<'d>> {
        let Place { node, fact } = found.place;
        let mut expr = parsed(&fact.formula)?;
        let mut rest = found.rest.clone();
        while let ExprKind::Record {
            of: None, fields, ..
        } = expr.kind
        {
            let name = (!rest.is_empty()).then(|| rest.remove(0))?;
            expr = fields
                .into_iter()
                .find(|field| field.name.text == name)?
                .value;
        }
        let ExprKind::Path(path) = &expr.kind else {
            return None;
        };
        let mut want = names(path);
        want.extend(rest);
        let own = self
            .find(node, &want)
            .filter(|next| !(std::ptr::eq(next.place.fact, fact) && next.rest == found.rest));
        if !fact.input {
            return own;
        }
        if std::ptr::eq(node, scope) {
            return None;
        }
        let home = self.homes.get(node.path.as_str())?;
        match (self.find(home, &want), own) {
            (Some(next), None) | (None, Some(next)) => Some(next),
            _ => None,
        }
    }

    fn origin(&self, scope: &'d Node, path: &Path) -> Option<Found<'d>> {
        let mut at = self.find(scope, &names(path))?;
        for _ in 0..HOPS {
            match self.step(scope, &at) {
                Some(next) => at = next,
                None => return Some(at),
            }
        }
        None
    }

    fn alike(&self, scope: &'d Node, expr: &Expr) -> Option<(String, String)> {
        match &expr.kind {
            ExprKind::Binary(Op::And | Op::Or, a, b) => {
                let (left, right) = (self.alike(scope, a), self.alike(scope, b));
                if matches!(expr.kind, ExprKind::Binary(Op::Or, ..)) {
                    left.or(right)
                } else {
                    right.and(left)
                }
            }
            ExprKind::Binary(Op::Equal | Op::AtLeast | Op::AtMost, a, b) => {
                let (ExprKind::Path(a), ExprKind::Path(b)) = (&a.kind, &b.kind) else {
                    return None;
                };
                if a.text() == b.text() {
                    return None;
                }
                let (left, right) = (self.origin(scope, a)?, self.origin(scope, b)?);
                let same = std::ptr::eq(left.place.fact, right.place.fact)
                    && left.rest == right.rest
                    && left.place.fact.formula != "none";
                same.then(|| (a.text(), b.text()))
            }
            _ => None,
        }
    }

    fn chosen(&self, scope: &'d Node, path: &Path) -> Option<(String, String, String)> {
        let found = self.find(scope, &names(path))?;
        let Place { node, fact } = found.place;
        if !fact.input || !found.rest.is_empty() || std::ptr::eq(node, scope) {
            return None;
        }
        let (record, value) = node.facts.iter().find_map(|one| {
            if one.input || one.hidden || HINTS.contains(&one.name.as_str()) {
                return None;
            }
            let Value::Record(_) = one.value else {
                return None;
            };
            Some((one.name.as_str(), one.value.field(&fact.name)?))
        })?;
        let differ = match (&fact.value, value) {
            (Value::Number(a), Value::Number(b)) => {
                a.dims == b.dims && (a.base - b.base).abs() > 1e-9 * b.base.abs().max(1.0)
            }
            (Value::Text(a), Value::Text(b)) => a != b,
            _ => false,
        };
        let text = path.text();
        let (home, name) = text.rsplit_once('.')?;
        differ.then(|| {
            (
                format!("{home}.{record}.{name}"),
                fact.value.to_string(),
                value.to_string(),
            )
        })
    }
}

fn dead(tree: &Tree<'_>, check: &Check) -> Option<Note> {
    let node = tree.nodes.get(check.path.as_str())?;
    let (left, right) = tree.alike(node, &parsed(&check.test)?)?;
    Some(Note {
        file: check.file.clone(),
        line: check.line,
        at: check.path.clone(),
        message: format!(
            "dead check `{}` always holds: `{left}` and `{right}` are the same value",
            check.test
        ),
        fix: "compare the value that was worked out, or a value against a limit",
    })
}

pub(crate) fn echoes(design: &Design) -> Vec<Note> {
    let tree = Tree::new(design);
    let homes = &tree.homes;
    let library = |file: &str| file.starts_with("std/");
    let checks = design.checks.iter().filter(|check| !library(&check.file));
    let mut out: Vec<Note> = checks
        .clone()
        .filter_map(|check| dead(&tree, check))
        .collect();
    let facts = design.root.walk().flat_map(|node| {
        let facts = node.facts.iter().filter(|fact| !library(&fact.file));
        facts.map(move |fact| {
            let scope = if fact.input {
                homes.get(node.path.as_str()).copied()
            } else {
                Some(node)
            };
            (scope, &fact.formula, &fact.file, fact.line)
        })
    });
    let tests = checks.map(|check| {
        let scope = tree.nodes.get(check.path.as_str()).copied();
        (scope, &check.test, &check.file, check.line)
    });
    for (scope, text, file, line) in facts.chain(tests) {
        let (Some(scope), Some(expr)) = (scope, parsed(text)) else {
            continue;
        };
        let mut found = Vec::new();
        paths(&expr, &mut found);
        for path in found {
            let Some((better, asked, chosen)) = tree.chosen(scope, path) else {
                continue;
            };
            let read = path.text();
            let note = Note {
                file: file.clone(),
                line,
                at: scope.path.clone(),
                message: format!(
                    "`{read}` is the {asked} asked for, not the one chosen: `{better}` is {chosen}"
                ),
                fix: "read the chosen value, or ask for that value",
            };
            if !out.contains(&note) {
                out.push(note);
            }
        }
    }
    let mut seen = Vec::new();
    out.retain(|note| {
        let key = (note.file.clone(), note.line, note.message.clone());
        let fresh = !seen.contains(&key);
        if fresh {
            seen.push(key);
        }
        fresh
    });
    out
}

#[cfg(test)]
#[path = "echo.test.rs"]
mod tests;
