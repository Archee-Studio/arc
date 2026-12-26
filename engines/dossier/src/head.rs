use std::cmp::Ordering;
use std::collections::HashSet;

use arc_design::{Fact, HINTS, Node, Value};
use arc_syntax::{ExprKind, Source, expression};

use super::graph::{Graph, Spot, heavy, inside, library, shapeless};
use super::judge::{Row, Weight};
use super::rule::order;
use super::topic::topic;

mod flow;

pub(super) struct Head<'d> {
    pub(super) node: &'d Node,
    pub(super) twins: Vec<&'d Node>,
    pub(super) more: Vec<&'d Node>,
    pub(super) helpers: Vec<&'d Node>,
}

#[derive(Default)]
pub(super) struct Heads<'d> {
    pub(super) all: Vec<Head<'d>>,
    pub(super) sizes: Vec<(&'d Node, usize)>,
    pub(super) loops: Vec<(String, String)>,
}

fn number(fact: &Fact) -> bool {
    matches!(fact.value, Value::Number(_)) && !fact.hidden && !fact.input
}

fn kind(text: &str) -> Option<ExprKind> {
    expression(&Source::new("", text)).0.map(|expr| expr.kind)
}

pub(super) fn literal(text: &str) -> bool {
    text.starts_with(|first: char| first.is_ascii_digit() || first == '.')
        && matches!(kind(text), Some(ExprKind::Number { .. }))
}

pub(super) fn pointer(text: &str) -> bool {
    let name = |part: char| part.is_alphanumeric() || "._ ".contains(part);
    text.chars().all(name) && matches!(kind(text), Some(ExprKind::Path(_)))
}

fn derived(fact: &Fact) -> bool {
    number(fact) && !pointer(&fact.formula) && !literal(&fact.formula)
}

fn sized(fact: &Fact) -> bool {
    let shown = fact.value.number().map(arc_design::Quantity::shown);
    shown.is_none_or(|(_, unit)| ["", "mm", "deg"].contains(&unit.as_str()))
}

pub(super) fn alike(a: &Node, b: &Node) -> bool {
    let plain = |fact: &&Fact| !matches!(fact.value, Value::Thing { .. });
    let values = |a: &Node, b: &Node| {
        let a = a.facts.iter().filter(plain);
        let b = b.facts.iter().filter(plain);
        a.map(|fact| (&fact.name, &fact.value))
            .eq(b.map(|fact| (&fact.name, &fact.value)))
    };
    let inner = a.nodes.iter().zip(&b.nodes);
    a.of == b.of
        && a.nodes.len() == b.nodes.len()
        && values(a, b)
        && inner.into_iter().all(|(a, b)| alike(a, b))
}

struct Finder<'g, 'd> {
    rows: &'g [Row<'d>],
    heads: Heads<'d>,
}

impl<'d> Finder<'_, 'd> {
    fn judged(&self, node: &Node) -> bool {
        let mut own = self.rows.iter().filter(|row| row.node.path == node.path);
        own.any(|row| row.weight == Weight::Main)
    }

    fn chained(&self, node: &Node) -> bool {
        let mut rows = self.rows.iter().filter(|row| row.under(&node.path));
        let given = |fact: &&Fact| !fact.input && !fact.hidden;
        let mut results = node.facts.iter().filter(given);
        results.any(|fact| heavy(&fact.value)) || rows.any(|row| row.weight == Weight::Main)
    }

    fn sums(&self, node: &Node) -> bool {
        let own = |fact: &Fact| derived(fact) && !HINTS.contains(&fact.name.as_str());
        let mut facts = node.facts.iter().filter(|fact| own(fact));
        self.judged(node) || facts.any(|fact| shapeless(node) || !sized(fact))
    }

    fn head(&mut self, node: &'d Node) {
        let same = |head: &&mut Head<'d>| alike(head.node, node);
        if let Some(head) = self.heads.all.iter_mut().find(same) {
            head.twins.push(node);
            return;
        }
        let same =
            |head: &&mut Head<'d>| head.node.of == node.of && library(head.node) && library(node);
        if let Some(head) = self.heads.all.iter_mut().find(same) {
            head.more.push(node);
            return;
        }
        self.heads.all.push(Head {
            node,
            twins: Vec::new(),
            more: Vec::new(),
            helpers: Vec::new(),
        });
    }

    fn inner(&mut self, node: &'d Node) {
        let inside = node.walk().skip(1);
        for one in inside.filter(|one| topic(one).is_some() && shapeless(one)) {
            self.head(one);
        }
    }

    fn visit(&mut self, node: &'d Node) {
        for kid in &node.nodes {
            if topic(kid).is_some() && shapeless(kid) {
                self.head(kid);
                continue;
            }
            if library(kid) && shapeless(kid) {
                self.inner(kid);
                if self.chained(kid) {
                    self.head(kid);
                } else if kid.facts.iter().any(number) {
                    let known = self.heads.sizes.iter_mut();
                    match known.into_iter().find(|(known, _)| alike(known, kid)) {
                        Some(known) => known.1 += 1,
                        None => self.heads.sizes.push((kid, 1)),
                    }
                }
                continue;
            }
            if !library(kid) && self.sums(kid) {
                self.head(kid);
                if shapeless(kid) {
                    self.inner(kid);
                    continue;
                }
            }
            self.visit(kid);
        }
    }
}

impl<'d> Head<'d> {
    pub(super) fn nodes(&self) -> impl Iterator<Item = &'d Node> {
        let rest = self
            .twins
            .iter()
            .chain(&self.more)
            .chain(&self.helpers)
            .copied();
        std::iter::once(self.node).chain(rest)
    }
}

impl<'d> Heads<'d> {
    pub(super) fn of(root: &'d Node, graph: &Graph<'d>, rows: &[Row<'d>]) -> Self {
        let mut finder = Finder {
            rows,
            heads: Self::default(),
        };
        if finder.sums(root) {
            finder.head(root);
        }
        finder.visit(root);
        let mut heads = finder.heads;
        heads.fold(root, graph, rows);
        heads.sorted(graph);
        heads
    }

    pub(super) fn home(&self, path: &str) -> Option<usize> {
        let whole = |node: &Node| !node.path.contains('.');
        let mut best: Option<(usize, usize)> = None;
        for (index, head) in self.all.iter().enumerate() {
            let mut nodes = head.nodes().filter(|node| !whole(node));
            if let Some(node) = nodes.find(|node| inside(path, &node.path))
                && best.is_none_or(|(_, long)| node.path.len() > long)
            {
                best = Some((index, node.path.len()));
            }
        }
        best.map(|(index, _)| index)
    }

    pub(super) fn behind(&self, graph: &Graph<'d>, from: Vec<Spot<'d>>) -> Vec<usize> {
        let (mut next, mut seen) = (from, HashSet::new());
        let mut out = Vec::new();
        while let Some(spot) = next.pop() {
            if !seen.insert(spot) {
                continue;
            }
            match self.home(spot.0) {
                Some(index) if !out.contains(&index) => out.push(index),
                Some(_) => {}
                None => next.extend(graph.needs(spot)),
            }
        }
        out
    }

    fn needs(&self, index: usize, head: &Head<'d>, graph: &Graph<'d>) -> Vec<usize> {
        let mut from: Vec<Spot<'d>> = Vec::new();
        let whole = !head.node.path.contains('.');
        let nodes = head.nodes().flat_map(Node::walk);
        let mine = |node: &&Node| {
            let home = self.home(&node.path);
            home == Some(index) || whole && node.path == head.node.path
        };
        for node in nodes.filter(mine) {
            let facts = node.facts.iter();
            let facts = facts.filter(|fact| !HINTS.contains(&fact.name.as_str()));
            from.extend(facts.flat_map(|fact| graph.needs((&node.path, &fact.name))));
        }
        from.retain(|spot| self.home(spot.0) != Some(index));
        let mut all = self.behind(graph, from);
        all.retain(|one| *one != index);
        all
    }

    fn fold(&mut self, root: &'d Node, graph: &Graph<'d>, rows: &[Row<'d>]) {
        let mut root_used: HashSet<&'d str> = HashSet::new();
        for row in rows.iter().filter(|row| row.node.path == root.path) {
            let from = graph.read(&row.check.test, root);
            for index in self.behind(graph, from) {
                if let Some(head) = self.all.get(index) {
                    root_used.extend(head.nodes().map(|node| node.path.as_str()));
                }
            }
        }
        loop {
            let needs: Vec<Vec<usize>> = self
                .all
                .iter()
                .enumerate()
                .map(|(index, head)| self.needs(index, head, graph))
                .collect();
            let mut consumers: Vec<Vec<usize>> = vec![Vec::new(); self.all.len()];
            for (owner, deps) in needs.iter().enumerate() {
                for dep in deps {
                    if *dep != owner
                        && let Some(list) = consumers.get_mut(*dep)
                        && !list.contains(&owner)
                    {
                        list.push(owner);
                    }
                }
            }
            let choice = self.all.iter().enumerate().find_map(|(index, head)| {
                let candidate = library(head.node)
                    && shapeless(head.node)
                    && topic(head.node).is_none()
                    && !head
                        .nodes()
                        .any(|node| root_used.contains(node.path.as_str()))
                    && !rows.iter().any(|row| {
                        row.weight == Weight::Main && head.nodes().any(|node| row.under(&node.path))
                    });
                let [owner] = consumers.get(index)?.as_slice() else {
                    return None;
                };
                candidate.then_some((index, *owner))
            });
            let Some((cand, owner)) = choice else {
                break;
            };
            let removed = self.all.remove(cand);
            let target = if owner > cand { owner - 1 } else { owner };
            if let Some(head) = self.all.get_mut(target) {
                head.helpers.push(removed.node);
                head.helpers.extend(removed.twins);
                head.helpers.extend(removed.more);
                head.helpers.extend(removed.helpers);
            }
        }
    }

    fn sorted(&mut self, graph: &Graph<'d>) {
        let count = self.all.len();
        let topical: Vec<bool> = self
            .all
            .iter()
            .map(|head| topic(head.node).is_some())
            .collect();
        let needs: Vec<Vec<usize>> = self
            .all
            .iter()
            .enumerate()
            .map(|(index, head)| {
                let owner_topical = topical.get(index).copied().unwrap_or(false);
                let mut deps = self.needs(index, head, graph);
                deps.retain(|dep| owner_topical || !topical.get(*dep).copied().unwrap_or(false));
                deps
            })
            .collect();
        let mut flows: Vec<flow::Flow> = self
            .all
            .iter()
            .enumerate()
            .map(|(index, head)| flow::of(head, index))
            .collect();
        flow::inherit(&self.all, &needs, &mut flows);
        let mut indegree = vec![0usize; count];
        let mut consumers: Vec<Vec<usize>> = vec![Vec::new(); count];
        for (owner, deps) in needs.iter().enumerate() {
            for dep in deps {
                if *dep != owner
                    && let Some(list) = consumers.get_mut(*dep)
                    && !list.contains(&owner)
                {
                    list.push(owner);
                    if let Some(deg) = indegree.get_mut(owner) {
                        *deg += 1;
                    }
                }
            }
        }
        let mut ready: Vec<usize> = indegree
            .iter()
            .enumerate()
            .filter_map(|(index, deg)| (*deg == 0).then_some(index))
            .collect();
        let mut steps = Vec::with_capacity(count);
        while !ready.is_empty() {
            let best = ready
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| match (flows.get(**a), flows.get(**b)) {
                    (Some(a), Some(b)) => flow::cmp(a, b),
                    _ => Ordering::Equal,
                })
                .map(|(pos, _)| pos);
            let Some(pos) = best else {
                break;
            };
            let at = ready.swap_remove(pos);
            steps.push(at);
            if let Some(list) = consumers.get(at) {
                for next in list {
                    if let Some(deg) = indegree.get_mut(*next) {
                        *deg = deg.saturating_sub(1);
                        if *deg == 0 {
                            ready.push(*next);
                        }
                    }
                }
            }
        }
        if steps.len() < count {
            let mut wanted: Vec<usize> = (0..count).collect();
            wanted.sort_by(|a, b| match (flows.get(*a), flows.get(*b)) {
                (Some(a), Some(b)) => flow::cmp(a, b),
                _ => Ordering::Equal,
            });
            let found = order(&needs, &wanted);
            let name = |at: usize| {
                let head = self.all.get(at);
                head.map_or_else(String::new, |one| one.node.path.clone())
            };
            self.loops = found
                .loops
                .iter()
                .map(|(a, b)| (name(*a), name(*b)))
                .collect();
            for at in found.steps {
                if !steps.contains(&at) {
                    steps.push(at);
                }
            }
        } else {
            self.loops.clear();
        }
        let old = std::mem::take(&mut self.all).into_iter();
        let mut old: Vec<Option<Head<'d>>> = old.map(Some).collect();
        self.all = steps
            .into_iter()
            .filter_map(|at| old.get_mut(at)?.take())
            .collect();
    }
}
