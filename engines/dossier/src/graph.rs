use std::collections::{HashMap, HashSet};

use arc_design::{Design, Fact, Node, Value};
use arc_syntax::{Dims, Expr, ExprKind, Path};

use super::trim::parsed;

const HOPS: usize = 32;

pub(super) type Spot<'d> = (&'d str, &'d str);

#[derive(Clone, Copy)]
pub(super) struct Place<'d> {
    pub(super) node: &'d Node,
    pub(super) fact: &'d Fact,
}

impl<'d> Place<'d> {
    pub(super) fn spot(&self) -> Spot<'d> {
        (&self.node.path, &self.fact.name)
    }
}

pub(super) struct Graph<'d> {
    nodes: HashMap<&'d str, &'d Node>,
    parents: HashMap<&'d str, &'d Node>,
    reads: HashMap<Spot<'d>, Vec<Spot<'d>>>,
    users: HashMap<Spot<'d>, Vec<&'d str>>,
    trees: HashMap<&'d str, Expr>,
    scopes: HashMap<Spot<'d>, &'d Node>,
}

pub(super) fn inside(path: &str, head: &str) -> bool {
    path == head
        || path
            .strip_prefix(head)
            .is_some_and(|rest| rest.starts_with('.'))
}

pub(super) const fn forceful(dims: Dims) -> bool {
    dims[1] > 0 && dims[2] < 0
}

pub(super) fn heavy(value: &Value) -> bool {
    match value {
        Value::Number(number) => forceful(number.dims),
        Value::Record(fields) => fields.iter().any(|(_, value)| heavy(value)),
        Value::List(items) => items.iter().any(heavy),
        _ => false,
    }
}

pub(super) fn paths<'e>(expr: &'e Expr, out: &mut Vec<&'e Path>) {
    match &expr.kind {
        ExprKind::Path(path) => out.push(path),
        ExprKind::List(items) => items.iter().for_each(|item| paths(item, out)),
        ExprKind::Record { fields, .. } => {
            fields.iter().for_each(|field| paths(&field.value, out));
        }
        ExprKind::Call { args, .. } => args.iter().for_each(|arg| paths(arg, out)),
        ExprKind::Negate(inner) | ExprKind::Not(inner) => paths(inner, out),
        ExprKind::Binary(_, a, b) => {
            paths(a, out);
            paths(b, out);
        }
        _ => {}
    }
}

impl<'d> Graph<'d> {
    pub(super) fn new(design: &'d Design) -> Self {
        let mut graph = Self {
            nodes: HashMap::new(),
            parents: HashMap::new(),
            reads: HashMap::new(),
            users: HashMap::new(),
            trees: HashMap::new(),
            scopes: HashMap::new(),
        };
        let facts = design.root.walk().flat_map(|node| &node.facts);
        let tests = design.checks.iter().map(|check| check.test.as_str());
        for text in facts.map(|fact| fact.formula.as_str()).chain(tests) {
            if !graph.trees.contains_key(text)
                && let Some(expr) = parsed(text)
            {
                graph.trees.insert(text, expr);
            }
        }
        for node in design.root.walk() {
            graph.nodes.insert(&node.path, node);
            for inner in &node.nodes {
                graph.parents.insert(&inner.path, node);
            }
        }
        for node in design.root.walk() {
            for fact in &node.facts {
                let place = Place { node, fact };
                let scope = graph.scoped(place);
                graph.scopes.insert(place.spot(), scope);
                let found = graph.read(&fact.formula, scope);
                for spot in &found {
                    graph.users.entry(*spot).or_default().push(&node.path);
                }
                graph.reads.insert(place.spot(), found);
            }
        }
        for check in &design.checks {
            let Some(node) = graph.node(&check.path) else {
                continue;
            };
            for spot in graph.read(&check.test, node) {
                graph.users.entry(spot).or_default().push(&node.path);
            }
        }
        graph
    }

    pub(super) fn node(&self, path: &str) -> Option<&'d Node> {
        self.nodes.get(path).copied()
    }

    pub(super) fn read(&self, text: &str, scope: &'d Node) -> Vec<Spot<'d>> {
        let own = self.tree(text).is_none().then(|| parsed(text)).flatten();
        let Some(expr) = own.as_ref().or_else(|| self.tree(text)) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        paths(expr, &mut found);
        let spots = found.into_iter().filter_map(|path| self.find(scope, path));
        spots.map(|(place, _)| place.spot()).collect()
    }

    pub(super) fn method(&self, node: &'d Node) -> &'d Node {
        let mut at = node;
        while let Some(home) = self.parents.get(at.path.as_str()) {
            if !library(home) || !shapeless(home) {
                break;
            }
            at = home;
        }
        at
    }

    pub(super) fn find(&self, node: &'d Node, path: &Path) -> Option<(Place<'d>, usize)> {
        let mut at = node;
        for (index, name) in path.names.iter().enumerate() {
            let last = index + 1 == path.names.len();
            let inner = || at.nodes.iter().find(|inner| inner.name == name.text);
            if let Some(inner) = inner().filter(|_| !last) {
                at = inner;
                continue;
            }
            let fact = at.facts.iter().find(|fact| fact.name == name.text)?;
            if let (Value::Thing { path, .. }, false) = (&fact.value, last) {
                at = self.node(path)?;
                continue;
            }
            return Some((Place { node: at, fact }, index + 1));
        }
        None
    }

    pub(super) fn value(&self, node: &'d Node, path: &Path) -> Option<&'d Value> {
        let (place, used) = self.find(node, path)?;
        let rest = path.names.iter().skip(used);
        rest.into_iter()
            .try_fold(&place.fact.value, |value, name| value.field(&name.text))
    }

    pub(super) fn tree(&self, text: &str) -> Option<&Expr> {
        self.trees.get(text)
    }

    pub(super) fn scope(&self, place: Place<'d>) -> &'d Node {
        let known = self.scopes.get(&place.spot()).copied();
        known.unwrap_or_else(|| self.scoped(place))
    }

    fn scoped(&self, place: Place<'d>) -> &'d Node {
        let Place { node, fact } = place;
        let Some(home) = self.parents.get(node.path.as_str()).filter(|_| fact.input) else {
            return node;
        };
        let own = node.facts.iter().find(|fact| !fact.input);
        if own.is_some_and(|own| own.file != fact.file) {
            return home;
        }
        let Some(expr) = self.tree(&fact.formula) else {
            return home;
        };
        let mut found = Vec::new();
        paths(expr, &mut found);
        let lost = |path: &&Path| path.text() != "pi" && self.find(home, path).is_none();
        if found.iter().any(lost) { node } else { home }
    }

    pub(super) fn origin(&self, place: Place<'d>) -> Place<'d> {
        let mut at = place;
        for _ in 0..HOPS {
            let Some(expr) = self.tree(&at.fact.formula) else {
                return at;
            };
            let ExprKind::Path(path) = &expr.kind else {
                return at;
            };
            match self.find(self.scope(at), path) {
                Some((next, used)) if used == path.names.len() => at = next,
                _ => return at,
            }
        }
        at
    }

    pub(super) fn needs(&self, spot: Spot<'d>) -> &[Spot<'d>] {
        self.reads.get(&spot).map_or(&[], Vec::as_slice)
    }

    fn fact(&self, (path, name): Spot<'d>) -> Option<&'d Fact> {
        let node = self.node(path)?;
        node.facts.iter().find(|fact| fact.name == name)
    }

    pub(super) fn loaded(&self, test: &str, node: &'d Node, head: &str) -> bool {
        let mut next = self.read(test, node);
        let mut seen: HashSet<Spot<'d>> = HashSet::new();
        while let Some(spot) = next.pop() {
            if !inside(spot.0, head) || !seen.insert(spot) {
                continue;
            }
            if self.fact(spot).is_some_and(|fact| heavy(&fact.value)) {
                return true;
            }
            next.extend(self.needs(spot));
        }
        false
    }
}

pub(super) fn shapeless(node: &Node) -> bool {
    !node.solid && node.pieces.is_empty() && node.nodes.iter().all(shapeless)
}

pub(super) fn library(node: &Node) -> bool {
    node.facts.iter().any(|fact| fact.file.starts_with("std/"))
}
