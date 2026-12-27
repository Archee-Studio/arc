use std::collections::{HashMap, HashSet};

use arc_design::{HINTS, Node, Value};
use arc_syntax::{Expr, ExprKind, Path};

use super::graph::{Graph, Place, Spot, inside, library, shapeless};
use super::head::{alike, literal};
use super::judge::Row;
use super::rule::order;
use super::sign::Key;
use super::topic::shows;
use super::trim::{live, nil, parsed};

const TOLD: usize = 4;
const QUIET: [&str; 6] = ["signs", "labels", "notes", "source", "name", "about"];

pub(super) enum Item<'d> {
    Head(&'d Node),
    Step(Place<'d>),
    Look(Place<'d>),
    Take(Place<'d>),
    Say(Place<'d>),
    Fields(Place<'d>),
    Tried(Vec<&'d Node>),
    Like(&'d Node, &'d Node),
    Check(usize),
}

#[derive(Clone)]
pub(super) struct Use<'d> {
    pub(super) place: Place<'d>,
    pub(super) field: Option<String>,
}

impl<'d> Use<'d> {
    pub(super) fn key(&self) -> Key {
        let name = &self.place.fact.name;
        let name = match &self.field {
            Some(field) => format!("{name}.{field}"),
            None => name.clone(),
        };
        (self.place.node.path.clone(), name)
    }

    pub(super) fn value(&self) -> Option<&'d Value> {
        let names = self.field.iter().flat_map(|field| field.split('.'));
        names
            .into_iter()
            .try_fold(&self.place.fact.value, |value, name| value.field(name))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Unit<'d> {
    Fact(Spot<'d>),
    Kid(&'d str),
    Trial(&'d str),
}

pub(super) struct Reach<'g, 'd> {
    pub(super) graph: &'g Graph<'d>,
    rows: &'g [Row<'d>],
    pub(super) head: &'d Node,
    others: Vec<&'d str>,
    helpers: Vec<&'d Node>,
    pub(super) twins: HashMap<&'d str, &'d Node>,
    places: Vec<Place<'d>>,
    known: HashSet<Spot<'d>>,
    trials: HashMap<&'d str, &'d str>,
    solved: HashMap<&'d str, &'d Node>,
    pub(super) inputs: Vec<Place<'d>>,
    pub(super) items: Vec<Item<'d>>,
    pub(super) loops: Vec<(String, String)>,
}

fn written(text: &str) -> bool {
    parsed(text).is_some_and(|expr| matches!(expr.kind, ExprKind::Record { .. }))
}

pub(super) fn picked(text: &str) -> Option<(Path, Expr)> {
    let ExprKind::Call { name, args } = parsed(text)?.kind else {
        return None;
    };
    let mut args = args.into_iter();
    let (table, _, by) = (args.next()?, args.next()?, args.next()?);
    match (name.text.as_str(), table.kind) {
        ("pick", ExprKind::Path(path)) => Some((path, by)),
        _ => None,
    }
}

fn counter(place: Place<'_>) -> bool {
    let whole = |value: &arc_design::Quantity| value.dims == [0; 5] && value.base.fract() == 0.0;
    place.fact.hidden && place.fact.value.number().is_some_and(whole)
}

impl<'g, 'd> Reach<'g, 'd> {
    pub(super) fn new(
        graph: &'g Graph<'d>,
        rows: &'g [Row<'d>],
        head: &'d Node,
        others: Vec<&'d str>,
        helpers: &[&'d Node],
    ) -> Self {
        let mut twins = HashMap::new();
        let mut kinds: HashMap<&str, Vec<&Node>> = HashMap::new();
        let inner = head.walk().skip(1);
        for node in inner.filter(|node| library(node) && shapeless(node)) {
            let known = kinds.entry(&node.of).or_default();
            match known.iter().find(|one| alike(one, node)) {
                Some(twin) => {
                    twins.insert(node.path.as_str(), *twin);
                }
                None => known.push(node),
            }
        }
        let mut reach = Self {
            graph,
            rows,
            head,
            others,
            helpers: helpers.to_vec(),
            twins,
            places: Vec::new(),
            known: HashSet::new(),
            trials: HashMap::new(),
            solved: HashMap::new(),
            inputs: Vec::new(),
            items: Vec::new(),
            loops: Vec::new(),
        };
        reach.gather();
        reach.body(head, 1);
        if !reach.helpers.is_empty() {
            let main_items = std::mem::take(&mut reach.items);
            for helper in reach.helpers.clone() {
                if !reach
                    .places
                    .iter()
                    .any(|place| inside(&place.node.path, &helper.path))
                {
                    continue;
                }
                let at = reach.items.len();
                reach.items.push(Item::Head(helper));
                reach.body(helper, 2);
                if reach.items.len() == at + 1 {
                    reach.items.pop();
                }
            }
            reach.items.extend(main_items);
        }
        reach
    }

    fn within(&self, place: Place<'d>) -> bool {
        self.holds(&place.node.path)
    }

    pub(super) fn holds(&self, path: &str) -> bool {
        if self.helpers.iter().any(|one| inside(path, &one.path)) {
            return true;
        }
        if !self.head.path.contains('.') {
            return path == self.head.path;
        }
        inside(path, &self.head.path) && !self.others.iter().any(|one| inside(path, one))
    }

    fn needs(&self, at: Place<'d>) -> Vec<Place<'d>> {
        if at.node.path == self.head.path && at.fact.input && self.head.path.contains('.') {
            return Vec::new();
        }
        let uses = self.uses(&at.fact.formula, self.graph.scope(at));
        let places = uses.into_iter().map(|one| one.place);
        places.filter(|place| self.within(*place)).collect()
    }

    fn tried(&self, at: Place<'d>) -> Vec<&'d Node> {
        let home = at.node;
        let mut seen = HashSet::new();
        let (mut next, mut out) = (self.needs(at), Vec::<&Node>::new());
        while let Some(place) = next.pop() {
            if !inside(&place.node.path, &home.path) || !seen.insert(place.spot()) {
                continue;
            }
            let mut kids = home.nodes.iter();
            if let Some(kid) = kids.find(|one| inside(&place.node.path, &one.path)) {
                if !out.iter().any(|one| one.path == kid.path) {
                    out.push(kid);
                }
            } else if !place.fact.input {
                next.extend(self.needs(place));
            }
        }
        let many = |node: &&Node| out.iter().filter(|one| one.of == node.of).count() > 1;
        let mut found: Vec<&Node> = out.iter().copied().filter(many).collect();
        found.sort_by_key(|node| home.nodes.iter().position(|one| one.path == node.path));
        found
    }

    fn push_shown(&self, node: &'d Node, out: &mut Vec<Place<'d>>) {
        let shows = shows(node);
        for fact in &node.facts {
            let name = fact.name.as_str();
            let shown = shows.as_ref().is_none_or(|names| names.contains(&name));
            let own = !fact.input && !fact.hidden && shown;
            if own && !QUIET.contains(&name) && !HINTS.contains(&name) {
                out.push(self.own(Place { node, fact }));
            }
        }
    }

    fn targets(&self) -> Vec<Place<'d>> {
        let mut out = Vec::new();
        self.push_shown(self.head, &mut out);
        for helper in &self.helpers {
            self.push_shown(helper, &mut out);
        }
        for row in self.rows.iter().filter(|row| row.main() && self.mine(row)) {
            out.extend(self.sides(row));
        }
        out
    }

    fn mine(&self, row: &Row<'d>) -> bool {
        self.holds(&row.node.path) && !self.twins.keys().any(|twin| inside(&row.node.path, twin))
    }

    fn gather(&mut self) {
        let mut next = self.targets();
        next.reverse();
        while let Some(place) = next.pop() {
            if !self.within(place) || !self.known.insert(place.spot()) {
                continue;
            }
            self.places.push(place);
            if place.node.path == self.head.path && place.fact.input {
                self.inputs.push(place);
            }
            let mut needs = self.needs(place);
            if let Value::List(_) = place.fact.value {
                let tried = self.tried(place);
                if !tried.is_empty() {
                    needs.clear();
                    for node in tried {
                        self.trials.insert(&node.path, &place.fact.name);
                        needs.extend(self.outer(node));
                    }
                }
            }
            needs.reverse();
            next.extend(needs);
        }
        let order = |place: &Place<'d>| {
            let mut facts = place.node.facts.iter();
            facts.position(|fact| fact.name == place.fact.name)
        };
        self.inputs.sort_by_key(order);
    }

    fn outer(&self, node: &'d Node) -> Vec<Place<'d>> {
        let mut out = Vec::new();
        for inner in node.walk() {
            for fact in &inner.facts {
                let mut needs = self.needs(Place { node: inner, fact });
                needs.retain(|one| !counter(*one));
                out.extend(
                    needs
                        .into_iter()
                        .filter(|one| !inside(&one.node.path, &node.path)),
                );
            }
        }
        out
    }

    pub(super) fn fields(&self, at: Place<'d>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for place in &self.places {
            for one in self.uses(&place.fact.formula, self.graph.scope(*place)) {
                if one.place.spot() == at.spot()
                    && let Some(field) = one.field
                    && !out.contains(&field)
                {
                    out.push(field);
                }
            }
        }
        out
    }

    fn unit(&self, node: &'d Node, place: Place<'d>) -> Option<Unit<'d>> {
        if node.path == self.head.path
            && self
                .helpers
                .iter()
                .any(|one| inside(&place.node.path, &one.path))
        {
            return None;
        }
        if place.node.path == node.path {
            return Some(Unit::Fact(place.spot()));
        }
        let mut kids = node.nodes.iter();
        let kid = kids.find(|kid| inside(&place.node.path, &kid.path))?;
        Some(match self.trials.get(kid.path.as_str()) {
            Some(name) => Unit::Trial(name),
            None => Unit::Kid(&kid.path),
        })
    }

    fn sides(&self, row: &Row<'d>) -> Vec<Place<'d>> {
        let Some(sides) = row.sides.as_ref() else {
            return Vec::new();
        };
        let texts = [&sides.left, &sides.right];
        let uses = texts
            .into_iter()
            .flat_map(|text| self.uses(text, sides.node));
        uses.map(|one| one.place).collect()
    }

    fn units(&self, node: &'d Node) -> (Vec<Unit<'d>>, Vec<Vec<usize>>) {
        let mut units: Vec<Unit<'d>> = Vec::new();
        let mut edges: Vec<(Unit<'d>, Unit<'d>)> = Vec::new();
        let mut add = |unit: Unit<'d>| {
            if !units.contains(&unit) {
                units.push(unit);
            }
        };
        let mine = |place: &&Place<'d>| inside(&place.node.path, &node.path);
        for place in self.places.iter().filter(mine) {
            let Some(unit) = self.unit(node, *place) else {
                continue;
            };
            add(unit);
            let needs = self.needs(*place).into_iter();
            let needs = needs.filter_map(|need| self.unit(node, need));
            edges.extend(needs.filter(|need| *need != unit).map(|need| (unit, need)));
        }
        for (kid, name) in &self.trials {
            let Some(kid) = node.nodes.iter().find(|one| one.path == *kid) else {
                continue;
            };
            let unit = Unit::Trial(name);
            add(unit);
            let needs = self.outer(kid).into_iter();
            let needs = needs.filter_map(|need| self.unit(node, need));
            edges.extend(needs.filter(|need| *need != unit).map(|need| (unit, need)));
        }
        let at = |unit: &Unit<'d>| units.iter().position(|one| one == unit);
        let mut needs = vec![Vec::new(); units.len()];
        for (from, to) in &edges {
            if let (Some(from), Some(to)) = (at(from), at(to))
                && let Some(all) = needs.get_mut(from)
                && !all.contains(&to)
            {
                all.push(to);
            }
        }
        (units, needs)
    }

    fn body(&mut self, node: &'d Node, depth: usize) {
        let (units, needs) = self.units(node);
        let mut first: Vec<usize> = (0..units.len()).collect();
        let rank = |at: &usize| match units.get(*at) {
            Some(Unit::Fact((_, name))) => node.facts.iter().position(|fact| fact.name == *name),
            _ => None,
        };
        first.sort_by_key(|at| rank(at).unwrap_or(usize::MAX));
        let found = order(&needs, &first);
        for (from, to) in &found.loops {
            let name = |at: usize| match units.get(at) {
                Some(Unit::Fact((path, name))) => format!("{path}.{name}"),
                Some(Unit::Kid(path)) => (*path).to_owned(),
                Some(Unit::Trial(name)) => format!("{}.{name}", node.path),
                None => String::new(),
            };
            self.loops.push((name(*from), name(*to)));
        }
        let rows = self.rows.iter().enumerate();
        let own = rows.filter(|(_, row)| row.main() && row.node.path == node.path);
        let mut own: Vec<(usize, Vec<Unit<'d>>)> = own
            .map(|(index, row)| {
                let needs = self.sides(row).into_iter();
                (
                    index,
                    needs.filter_map(|one| self.unit(node, one)).collect(),
                )
            })
            .collect();
        let mut done: Vec<Unit<'d>> = Vec::new();
        for at in found.steps {
            let Some(unit) = units.get(at) else { continue };
            self.give(node, *unit, depth);
            done.push(*unit);
            own.retain(|(index, needs)| {
                let ready = !needs.is_empty() && needs.iter().all(|need| done.contains(need));
                if ready {
                    self.items.push(Item::Check(*index));
                }
                !ready
            });
        }
        self.items
            .extend(own.into_iter().map(|(index, _)| Item::Check(index)));
    }

    fn give(&mut self, node: &'d Node, unit: Unit<'d>, depth: usize) {
        match unit {
            Unit::Fact((_, name)) => {
                let fact = node.facts.iter().find(|fact| fact.name == name);
                if let Some(item) = fact.and_then(|fact| self.item(Place { node, fact })) {
                    self.items.push(item);
                }
            }
            Unit::Trial(name) => {
                let kids = node.nodes.iter();
                let tried = kids.filter(|kid| self.trials.get(kid.path.as_str()) == Some(&name));
                self.items.push(Item::Tried(tried.collect()));
            }
            Unit::Kid(path) => {
                if let Some(kid) = node.nodes.iter().find(|kid| kid.path == path) {
                    self.kid(node, kid, depth);
                }
            }
        }
    }

    fn kid(&mut self, node: &'d Node, kid: &'d Node, depth: usize) {
        if let Some(first) = self.solved.get(kid.of.as_str()).copied() {
            self.items.push(Item::Like(kid, first));
            return;
        }
        self.solved.insert(&kid.of, kid);
        let kinds = node.nodes.iter().filter(|one| {
            let mut places = self.places.iter();
            one.of != kid.of && places.any(|place| inside(&place.node.path, &one.path))
        });
        if depth > 1 || kinds.count() == 0 || kid.fact("about").is_none() {
            self.body(kid, depth);
            return;
        }
        let at = self.items.len();
        self.items.push(Item::Head(kid));
        self.body(kid, depth + 1);
        if self.items.len() == at + 1 {
            self.items.pop();
        }
    }

    fn asked(&self, at: Place<'d>) -> bool {
        let names = shows(self.head).unwrap_or_default();
        at.node.path == self.head.path && names.contains(&at.fact.name.as_str())
    }

    fn item(&self, at: Place<'d>) -> Option<Item<'d>> {
        if literal(&at.fact.formula)
            || HINTS.contains(&at.fact.name.as_str())
            || at.node.path == self.head.path && at.fact.input
        {
            return None;
        }
        let uses = self.uses(&at.fact.formula, self.graph.scope(at));
        match &at.fact.value {
            Value::Number(_) if uses.is_empty() => None,
            Value::Number(_) => {
                let scope = self.graph.scope(at);
                let expr = live(self.graph, scope, &at.fact.formula)?;
                if nil(self.graph, scope, &expr) {
                    return None;
                }
                match expr.kind {
                    ExprKind::Path(_) | ExprKind::Number { .. } => Some(Item::Take(at)),
                    _ => Some(Item::Step(at)),
                }
            }
            Value::Record(_) if !at.fact.hidden && written(&at.fact.formula) => {
                Some(Item::Fields(at))
            }
            Value::Record(_) => {
                let (path, _) = picked(&at.fact.formula)?;
                let table = self.point(self.graph.scope(at), &path)?;
                self.needs(table.place).is_empty().then_some(Item::Look(at))
            }
            Value::Text(text) if (!uses.is_empty() || self.asked(at)) && !at.fact.hidden => {
                let words = text.split_whitespace().count();
                Some(if words < TOLD {
                    Item::Take(at)
                } else {
                    Item::Say(at)
                })
            }
            _ => None,
        }
    }
}
