mod mark;

use std::sync::Arc;

use arc_compiler::emit::BomLine;
use arc_machine::{Node, Value};
use arc_kernel::solid::{Body, Shape, V3};

pub(crate) use crate::layout::table::block::mark::{
    Count, Reach, RingMemo, balloons_cached, clamp_sheet, renumber, shore::title as heading, wishes,
};

pub(crate) use crate::ink::flat::Box2;
pub(crate) use crate::layout::order::Order;
pub(crate) use crate::layout::sheet::{Note, View};
pub(crate) use crate::project::view::sight::Glimpse;

const PART: &str = "ARC_PART";
const MOST: usize = 48;
const NAMES: [&str; 8] = [
    "NUMBER", "NUMBER2", "NUMBER3", "NUMBER4", "NUMBER5", "NUMBER6", "NUMBER7", "NUMBER8",
];
const BESIDE: f64 = 0.8;

#[derive(Clone, Debug)]
pub(crate) struct Row<'d> {
    node: &'d Node,
    inner: &'d Node,
    name: String,
    count: usize,
    material: String,
    mass: Option<f64>,
}

#[derive(Clone, Debug)]
pub(crate) struct Tag {
    pub(crate) numbers: Vec<usize>,
    bodies: Vec<usize>,
}

impl Tag {
    pub(crate) fn bodies(&self) -> &[usize] {
        &self.bodies
    }

    pub(crate) fn area(&self, tips: &[Glimpse]) -> f64 {
        let seen = self.bodies.iter().filter_map(|body| tips.get(*body));
        let seen = seen.filter(|tip| !tip.spots.is_empty());
        seen.map(|tip| tip.area).fold(0.0, f64::max)
    }

    fn deep(&self, view: &Seat<'_>) -> f64 {
        let Some(area) = view.area else {
            return 0.0;
        };
        let spots = self.bodies.iter().filter_map(|body| view.tips.get(*body));
        let least = spots
            .flat_map(|tip| &tip.spots)
            .map(|p| {
                let sides = (p.x - area.low.x).min(area.high.x - p.x);
                let low = if view.under { p.y - area.low.y } else { f64::INFINITY };
                sides.min(low).min(area.high.y - p.y).max(0.0)
            })
            .fold(f64::INFINITY, f64::min);
        if least.is_finite() {
            DEEP * least / view.round.max(1e-9)
        } else {
            0.0
        }
    }
}

const FAINT: f64 = 2e-3;

pub(crate) fn pointed(tags: &[Tag], views: &mut [View], bodies: &[Body]) {
    for tag in tags {
        for view in views.iter_mut().filter(|view| tag.area(&view.tips) < FAINT) {
            for index in tag.bodies() {
                let path = bodies.get(*index).map_or("", |body| body.path.as_str());
                let path = path.split('#').next().unwrap_or("");
                let own = |who: &Option<Arc<str>>| {
                    who.as_deref().is_some_and(|who| {
                        who.strip_prefix(path)
                            .is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '#']))
                    })
                };
                if !view.owners.iter().any(own)
                    && let Some(tip) = view.tips.get_mut(*index)
                {
                    tip.spots.clear();
                }
            }
        }
    }
}

const GLIMPSE: f64 = 0.3;
const CROWD: f64 = 0.4;
const FIRST: f64 = 0.35;
const FULL: f64 = 24.0;
const CLEAR: f64 = 4e-4;
const DEEP: f64 = 11.0;

pub(crate) fn kinds(root: &Node, bodies: &[Body]) -> Vec<Vec<usize>> {
    let (_, tags, _) = list(root, bodies);
    tags.into_iter().map(|tag| tag.bodies).collect()
}

pub(crate) fn deal(tags: Vec<Tag>, views: &[Seat<'_>]) -> (Vec<Vec<Tag>>, Vec<usize>) {
    let mut dealt: Vec<Vec<Tag>> = vec![Vec::new(); views.len()];
    let mut lost = Vec::new();
    let total: f64 = views.iter().map(|view| view.round).sum();
    let count: f64 = tags.iter().fold(0.0, |count, _| count + 1.0);
    let count = count.max(FULL);
    for tag in tags {
        let clear = |view: &Seat<'_>| {
            let full = view.area.map_or(0.0, |area| {
                (area.high.x - area.low.x) * (area.high.y - area.low.y)
            });
            tag.area(view.tips).min(CLEAR * full)
        };
        let areas: Vec<f64> = views.iter().map(clear).collect();
        let most = areas.iter().copied().fold(0.0, f64::max);
        let best = views
            .iter()
            .zip(&areas)
            .zip(&dealt)
            .enumerate()
            .filter(|(_, ((_, area), _))| **area > GLIMPSE * most)
            .map(|(index, ((view, area), held))| {
                let held = held.iter().fold(0.0, |count, _| count + 1.0);
                let crowd = held / count * total / view.round.max(1e-9);
                let blind = 1.0 - (area / most).sqrt();
                let later = match index {
                    0 => 0.0,
                    _ if view.under && !view.slant => FIRST,
                    _ => 3.0 * FIRST,
                };
                (CROWD.mul_add(crowd, blind + later) + tag.deep(view), index)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match best.and_then(|(_, index)| dealt.get_mut(index)) {
            Some(held) => held.push(tag),
            None => lost.extend(tag.numbers),
        }
    }
    (dealt, lost)
}

pub(crate) struct Seat<'v> {
    pub(crate) tips: &'v [Glimpse],
    pub(crate) round: f64,
    pub(crate) area: Option<Box2>,
    pub(crate) under: bool,
    pub(crate) slant: bool,
}

pub(crate) fn label(node: &Node) -> String {
    let words = |text: &str| {
        let (text, count) = match text.strip_suffix(']').and_then(|text| text.split_once('[')) {
            Some((list, index)) => (list, index.parse::<usize>().ok().map(|index| index + 1)),
            None => (text, None),
        };
        let count = count.map(|count| format!(" {count}")).unwrap_or_default();
        let mut letters = (text.replace('_', " ") + &count).chars().collect::<Vec<_>>();
        if let Some(first) = letters.first_mut() {
            *first = first.to_ascii_uppercase();
        }
        letters.into_iter().collect::<String>()
    };
    node.fact("name")
        .and_then(Value::text)
        .map_or_else(|| words(&node.name), str::to_owned)
}

pub(crate) fn material(node: &Node) -> String {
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
    pub(crate) fn called(&self, name: &str) -> bool {
        let own = |node: &Node| {
            let path = node.path.as_str();
            path == name
                || path
                    .strip_suffix(name)
                    .is_some_and(|head| head.ends_with('.'))
        };
        self.name == name || own(self.node) || own(self.inner)
    }

    fn toothed(&self) -> bool {
        let own = self.node.walk().chain(self.inner.walk());
        own.into_iter().any(|node| node.fact("module").is_some())
    }

    pub(crate) fn show(&self, what: &str, number: usize) -> Option<String> {
        let text = match what {
            "number" => number.to_string(),
            "name" => self.name.clone(),
            "count" => self.count.to_string(),
            "material" => self.material.clone(),
            "mass" => {
                if let Some(value) = self.node.fact("mass").or_else(|| self.inner.fact("mass")) {
                    value
                        .text()
                        .map_or_else(|| value.to_string(), str::to_owned)
                } else {
                    self.mass.map(crate::project::mass::format_mass)?
                }
            }
            "code" if self.toothed() => return None,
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

fn consume_number(s: &str) -> Option<usize> {
    let mut len = s.bytes().take_while(u8::is_ascii_digit).count();
    if len == 0 {
        return None;
    }
    if s.get(len..).is_some_and(|rest| rest.starts_with('.')) {
        let frac = s
            .get(len + 1..)
            .map_or(0, |rest| rest.bytes().take_while(u8::is_ascii_digit).count());
        if frac > 0 {
            len += 1 + frac;
        }
    }
    Some(len)
}

fn parse_thread_at(s: &str) -> Option<(usize, &str)> {
    let rest = s.strip_prefix('M').or_else(|| s.strip_prefix('m'))?;
    let d_len = consume_number(rest)?;
    let dia = rest.get(..d_len)?;
    let mut pos = 1 + d_len;
    let after_d = s.get(pos..)?;
    let ws1 = after_d.len() - after_d.trim_start().len();
    pos += ws1;
    let at_x = s.get(pos..)?;
    let x_ch = at_x.chars().next()?;
    if !matches!(x_ch, 'x' | 'X' | '×') {
        return None;
    }
    pos += x_ch.len_utf8();
    let after_x = s.get(pos..)?;
    let ws2 = after_x.len() - after_x.trim_start().len();
    pos += ws2;
    let l_len = consume_number(s.get(pos..)?)?;
    Some((pos + l_len, dia))
}

fn has_thread_size(text: &str, dia: &str) -> bool {
    for (at, ch) in text.char_indices() {
        if !matches!(ch, 'M' | 'm') {
            continue;
        }
        let prev_ok = text
            .get(..at)
            .and_then(|head| head.chars().next_back())
            .is_none_or(|prev| !prev.is_ascii_alphanumeric());
        if !prev_ok {
            continue;
        }
        let Some(slice) = text.get(at..) else {
            continue;
        };
        if let Some((len, found_dia)) = parse_thread_at(slice) {
            let next_ok = slice
                .get(len..)
                .and_then(|tail| tail.chars().next())
                .is_none_or(|next| !next.is_ascii_alphanumeric());
            if next_ok && found_dia == dia {
                return true;
            }
        }
    }
    false
}

fn dedup_thread_suffix(name: &str) -> String {
    let trimmed = name.trim_end();
    for (at, ch) in trimmed.char_indices().rev() {
        if !matches!(ch, 'M' | 'm') {
            continue;
        }
        let Some(prev) = trimmed.get(..at).and_then(|head| head.chars().next_back()) else {
            continue;
        };
        if !prev.is_whitespace() {
            continue;
        }
        let Some(slice) = trimmed.get(at..) else {
            continue;
        };
        if let Some((len, dia)) = parse_thread_at(slice)
            && len == slice.len()
        {
            let prefix = trimmed.get(..at).unwrap_or("").trim_end();
            if has_thread_size(prefix, dia) {
                return prefix.to_owned();
            }
            break;
        }
    }
    name.to_owned()
}

pub(crate) fn list<'d>(root: &'d Node, bodies: &[Body]) -> (Vec<Row<'d>>, Vec<Tag>, Vec<String>) {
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
        let raw_name = sheet_name
            .filter(|s| !s.is_empty())
            .map_or_else(|| label(node), str::to_owned);
        let name = dedup_thread_suffix(&raw_name);
        let row = Row {
            node,
            inner,
            name,
            count: 1,
            material: stuff,
            mass: None,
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

pub(crate) fn fill_masses(root: &Node, bodies: &[Body], rows: &mut [Row<'_>], tags: &[Tag]) {
    for (row, tag) in rows.iter_mut().zip(tags) {
        row.mass = tag
            .bodies
            .first()
            .and_then(|index| bodies.get(*index))
            .and_then(|body| crate::project::mass::part_mass(root, body));
    }
}

pub(crate) fn parts(root: &Node, bodies: &[Body]) -> Vec<BomLine> {
    let (rows, tags, _) = list(root, bodies);
    rows.into_iter()
        .zip(tags)
        .enumerate()
        .map(|(index, (row, tag))| {
            let paths = tag.bodies.iter().filter_map(|body| bodies.get(*body));
            let paths: Vec<String> = paths.map(|body| body.path.clone()).collect();
            let above = || root.stated(paths.first()?, "material");
            BomLine {
                number: index + 1,
                name: row.name,
                qty: row.count,
                material: Some(row.material)
                    .filter(|own| !own.is_empty())
                    .or_else(above)
                    .unwrap_or_default(),
                bodies: paths,
            }
        })
        .collect()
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

pub(crate) fn joined(mut tags: Vec<Tag>, order: &mut Order<'_>, bodies: &[Body]) -> Vec<Tag> {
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

pub(crate) fn ratio(scale: f64) -> String {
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
mod tests {
    use super::dedup_thread_suffix;

    #[test]
    fn duplicate_thread_suffix_is_stripped_without_hurting_plain_names() {
        assert_eq!(dedup_thread_suffix("Bolt M3 x 8 M3 x 6"), "Bolt M3 x 8");
        assert_eq!(
            dedup_thread_suffix("DIN 912 - M3 x 8 Cylinder Head Cap Screw M3 x 6"),
            "DIN 912 - M3 x 8 Cylinder Head Cap Screw"
        );
        assert_eq!(
            dedup_thread_suffix("DIN 912 - M4 x 20 Cylinder Head Cap Screw M4 x 20"),
            "DIN 912 - M4 x 20 Cylinder Head Cap Screw"
        );
        assert_eq!(dedup_thread_suffix("Bolt M6 x 20"), "Bolt M6 x 20");
        assert_eq!(dedup_thread_suffix("Hex bolt M12 x 45"), "Hex bolt M12 x 45");
        assert_eq!(
            dedup_thread_suffix("Adapter M10 to M6 x 12"),
            "Adapter M10 to M6 x 12"
        );
    }
}
