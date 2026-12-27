mod mark;
mod slide;

use arc_design::{Node, Value};
use arc_solid::{Body, Shape, V3};

pub(super) use mark::{Count, Reach, RingMemo, balloons_cached, clamp_sheet, renumber, wishes};
pub(super) use slide::slide_numbers;

use super::Note;
use super::order::Order;
use crate::sight::Glimpse;

const PART: &str = "ARC_PART";
const MOST: usize = 48;
const NAMES: [&str; 8] = [
    "NUMBER", "NUMBER2", "NUMBER3", "NUMBER4", "NUMBER5", "NUMBER6", "NUMBER7", "NUMBER8",
];
const BESIDE: f64 = 0.8;

#[derive(Clone, Debug)]
pub(super) struct Row<'d> {
    node: &'d Node,
    inner: &'d Node,
    name: String,
    count: usize,
    material: String,
}

#[derive(Clone, Debug)]
pub(super) struct Tag {
    pub(super) numbers: Vec<usize>,
    bodies: Vec<usize>,
}

impl Tag {
    pub(super) fn bodies(&self) -> &[usize] {
        &self.bodies
    }

    pub(super) fn area(&self, tips: &[Glimpse]) -> f64 {
        let seen = self.bodies.iter().filter_map(|body| tips.get(*body));
        let seen = seen.filter(|tip| !tip.spots.is_empty());
        seen.map(|tip| tip.area).fold(0.0, f64::max)
    }

    fn profile(&self, tips: &[Glimpse]) -> Option<(f64, f64)> {
        let mut best: Option<(f64, f64)> = None;
        for tip in self.bodies.iter().filter_map(|body| tips.get(*body)) {
            if tip.spots.len() < 2 {
                continue;
            }
            let Some(box2) = crate::flat::Box2::around(tip.spots.iter().copied()) else {
                continue;
            };
            let w = (box2.high.x - box2.low.x).abs();
            let h = (box2.high.y - box2.low.y).abs();
            let lo = w.min(h);
            let hi = w.max(h);
            if hi <= 1e-6 {
                continue;
            }
            let ratio = hi / lo.max(hi * 0.02);
            if best.is_none_or(|(b_lo, b_ratio)| {
                lo > b_lo || ((lo - b_lo).abs() <= 1e-6 && ratio < b_ratio)
            }) {
                best = Some((lo, ratio));
            }
        }
        best
    }
}

const CROWD: f64 = 0.4;
const FIRST: f64 = 0.35;
const FULL: f64 = 24.0;
const SLIVER_RATIO: f64 = 5.0;
const SLIVER_THIN_FACTOR: f64 = 1.5;
const SLIVER_PENALTY: f64 = 0.7;

fn sliver_cost(profile: Option<(f64, f64)>, best_min_dim: f64) -> f64 {
    let Some((lo, ratio)) = profile else {
        return 0.0;
    };
    if ratio <= SLIVER_RATIO || best_min_dim <= lo * SLIVER_THIN_FACTOR {
        return 0.0;
    }
    ((best_min_dim / lo.max(1e-3)) - 1.0).min(2.0) * SLIVER_PENALTY
}

pub(super) fn kinds(root: &Node, bodies: &[Body]) -> Vec<Vec<usize>> {
    let (_, tags, _) = list(root, bodies);
    tags.into_iter().map(|tag| tag.bodies).collect()
}

pub(super) fn deal(tags: Vec<Tag>, views: &[Seat<'_>]) -> (Vec<Vec<Tag>>, Vec<usize>) {
    let mut dealt: Vec<Vec<Tag>> = vec![Vec::new(); views.len()];
    let mut lost = Vec::new();
    let total: f64 = views.iter().map(|view| view.round).sum();
    let count: f64 = tags.iter().fold(0.0, |count, _| count + 1.0);
    let count = count.max(FULL);
    for tag in tags {
        let areas: Vec<f64> = views.iter().map(|view| tag.area(view.tips)).collect();
        let profiles: Vec<Option<(f64, f64)>> =
            views.iter().map(|view| tag.profile(view.tips)).collect();
        let most = areas.iter().copied().fold(0.0, f64::max);
        let best_min_dim = profiles
            .iter()
            .zip(&areas)
            .filter(|(_, area)| **area > 0.0)
            .filter_map(|(prof, _)| prof.map(|(lo, _)| lo))
            .fold(0.0_f64, f64::max);
        let best = views
            .iter()
            .zip(&areas)
            .zip(&profiles)
            .zip(&dealt)
            .enumerate()
            .filter(|(_, (((_, area), _), _))| **area > 0.0)
            .map(|(index, (((view, area), prof), held))| {
                let held = held.iter().fold(0.0, |count, _| count + 1.0);
                let crowd = held / count * total / view.round.max(1e-9);
                let blind = 1.0 - (area / most).sqrt();
                let sliver = sliver_cost(*prof, best_min_dim);
                let later = match index {
                    0 => 0.0,
                    _ if view.slant => 2.0 * FIRST,
                    _ => FIRST,
                };
                (CROWD.mul_add(crowd, blind + later + sliver), index)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match best.and_then(|(_, index)| dealt.get_mut(index)) {
            Some(held) => held.push(tag),
            None => lost.extend(tag.numbers),
        }
    }
    (dealt, lost)
}

pub(super) struct Seat<'v> {
    pub(super) tips: &'v [Glimpse],
    pub(super) round: f64,
    pub(super) slant: bool,
}

pub(super) fn label(node: &Node) -> String {
    let words = |text: &str| {
        let mut letters = text.replace('_', " ").chars().collect::<Vec<_>>();
        if let Some(first) = letters.first_mut() {
            *first = first.to_ascii_uppercase();
        }
        letters.into_iter().collect::<String>()
    };
    node.fact("name")
        .and_then(Value::text)
        .map_or_else(|| words(&node.name), str::to_owned)
}

pub(super) fn material(node: &Node) -> String {
    node.fact("material")
        .and_then(Value::text)
        .unwrap_or("")
        .to_owned()
}

fn alone(parent: &Node, child: &Node) -> bool {
    let mut others = parent.nodes.iter().filter(|node| node.name != child.name);
    others.all(|node| node.cut || node.walk().all(|inner| inner.pieces.is_empty()))
}

impl Row<'_> {
    pub(super) fn called(&self, name: &str) -> bool {
        let own = |node: &Node| {
            let path = node.path.as_str();
            path == name
                || path
                    .strip_suffix(name)
                    .is_some_and(|head| head.ends_with('.'))
        };
        self.name == name || own(self.node) || own(self.inner)
    }

    pub(super) fn show(&self, what: &str, number: usize) -> Option<String> {
        let text = match what {
            "number" => number.to_string(),
            "name" => self.name.clone(),
            "count" => self.count.to_string(),
            "material" => self.material.clone(),
            _ => {
                let value = self.node.fact(what).or_else(|| self.inner.fact(what))?;
                value
                    .text()
                    .map_or_else(|| value.to_string(), str::to_owned)
            }
        };
        (!text.is_empty()).then_some(text)
    }
}

fn form(body: &Body) -> Vec<f64> {
    let first = body.leaves.first().map(|leaf| leaf.back);
    let solid = body.leaves.iter().filter(|leaf| !leaf.cut);
    let mut out = Vec::new();
    for leaf in solid {
        let (edges, sweep) = match &leaf.shape {
            Shape::Extrude { outline, .. } => (outline.edges(), 0.0),
            Shape::Turn { outline, sweep } => (outline.edges(), *sweep),
        };
        let V3 { x, y, z } = leaf.shape.bounds().size();
        let around: f64 = edges.map(|edge| edge.length()).sum();
        let at = first.map_or(0.0, |first| first.apply(leaf.pose.at).size());
        out.extend([x, y, z, around, sweep, at]);
    }
    out
}

fn alike(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-2)
}

fn sheet_meta<'d>(root: &'d Node, local: &str) -> (Option<&'d str>, Option<&'d str>) {
    let pick = |row: &'d Value| {
        let of = row.field("of").and_then(Value::text)?;
        (of == local).then(|| {
            (
                row.field("name").and_then(Value::text),
                row.field("material").and_then(Value::text),
            )
        })
    };
    match root.hint("cad", "sheets") {
        Some(Value::List(items)) => items.iter().find_map(pick).unwrap_or((None, None)),
        Some(one) => pick(one).unwrap_or((None, None)),
        None => (None, None),
    }
}

pub(super) fn list<'d>(root: &'d Node, bodies: &[Body]) -> (Vec<Row<'d>>, Vec<Tag>, Vec<String>) {
    let mut rows: Vec<(String, Vec<f64>, Row<'d>)> = Vec::new();
    let mut lost: Vec<String> = Vec::new();
    let mut tags: Vec<Tag> = Vec::new();
    let start = root.path.len() + 1;
    for (index, body) in bodies.iter().enumerate() {
        let path = body.path.split('#').next().unwrap_or("");
        let own = || root.nodes.iter().find(|node| node.solid && !node.cut);
        let first = own().map_or("", |node| node.name.as_str());
        let mut local = path.get(start..).unwrap_or(first);
        let Some(mut node) = root.find(local) else {
            if !lost.iter().any(|known| known == path) {
                lost.push(path.to_owned());
            }
            continue;
        };
        let inner = node;
        let mut stuff = material(node);
        while let Some((upper, _)) = local.rsplit_once('.') {
            let head = format!("{}.{upper}.", root.path);
            let Some(parent) = root.find(upper) else {
                break;
            };
            let only = bodies.iter().filter(|b| b.path.starts_with(&head)).count() == 1;
            let trimmed = parent.fact("name").is_some() && alone(parent, node);
            if !only || (node.fact("name").is_some() && !trimmed) {
                break;
            }
            (local, node) = (upper, parent);
            if stuff.is_empty() || (trimmed && node.fact("material").is_some()) {
                stuff = material(node);
            }
        }
        let (sheet_name, sheet_material) = sheet_meta(root, local);
        if let Some(mat) = sheet_material.filter(|s| !s.is_empty()) {
            mat.clone_into(&mut stuff);
        }
        let name = sheet_name
            .filter(|s| !s.is_empty())
            .map_or_else(|| label(node), str::to_owned);
        let row = Row {
            node,
            inner,
            name,
            count: 1,
            material: stuff,
        };
        let key = format!("{}|{}|{}", row.name, node.of, row.material);
        let form = form(body);
        let same =
            |(known, made, _): &(String, Vec<f64>, Row<'d>)| *known == key && alike(made, &form);
        if let Some(spot) = rows.iter().position(same) {
            if let (Some((.., known)), Some(tag)) = (rows.get_mut(spot), tags.get_mut(spot)) {
                known.count += 1;
                tag.bodies.push(index);
            }
            continue;
        }
        rows.push((key, form, row));
        tags.push(Tag {
            numbers: vec![rows.len()],
            bodies: vec![index],
        });
    }
    let rows = rows.into_iter().map(|(.., row)| row).collect();
    (rows, tags, lost)
}

fn asked(order: &mut Order<'_>) -> Vec<Vec<String>> {
    let Some(value) = order.hint("together") else {
        return Vec::new();
    };
    let names = |value: &Value| match value {
        Value::List(items) => {
            let names = items.iter().map(|item| item.text().map(str::to_owned));
            names.collect::<Option<Vec<_>>>()
        }
        _ => None,
    };
    let groups = match value {
        Value::List(items) => items.iter().map(names).collect::<Option<Vec<_>>>(),
        _ => None,
    };
    groups.unwrap_or_else(|| {
        let text = "cad.together lists the parts of each group: [[\"one\", \"two\"]]";
        order.notes.push(Note(text.to_owned()));
        Vec::new()
    })
}

pub(super) fn joined(mut tags: Vec<Tag>, order: &mut Order<'_>, bodies: &[Body]) -> Vec<Tag> {
    for names in asked(order) {
        let mut held: Vec<Tag> = Vec::new();
        for name in &names {
            let head = format!("{}.{name}", order.root.path);
            let own = |tag: &Tag| {
                tag.bodies.iter().any(|body| {
                    let path = bodies.get(*body).map_or("", |body| body.path.as_str());
                    path.strip_prefix(&head)
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '#']))
                })
            };
            let (found, rest): (Vec<_>, Vec<_>) = tags.into_iter().partition(own);
            tags = rest;
            if found.is_empty() && !held.iter().any(own) {
                order.notes.push(Note(format!(
                    "cad.together names `{name}`, and no part that still stands alone in the parts list is called that"
                )));
            }
            held.extend(found);
        }
        for some in held.chunks(NAMES.len()) {
            tags.push(Tag {
                numbers: some.iter().flat_map(|tag| tag.numbers.clone()).collect(),
                bodies: some.iter().flat_map(|tag| tag.bodies.clone()).collect(),
            });
        }
    }
    tags.sort_by_key(|tag| tag.numbers.iter().min().copied());
    tags
}

pub(super) fn ratio(scale: f64) -> String {
    let tidy = |value: f64| {
        let text = format!("{value:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    if scale >= 1.0 {
        format!("{}:1", tidy(scale))
    } else {
        format!("1:{}", tidy(1.0 / scale))
    }
}

#[cfg(test)]
#[path = "block.test.rs"]
mod tests;
