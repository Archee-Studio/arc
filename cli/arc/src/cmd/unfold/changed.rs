use std::collections::BTreeMap;

use arc_cad::mcad::pmi_diff::diff_tolerance_maps;
use arc_compiler::eval::{EvaluatedPart, Value};
use arc_kernel::solid::V3;

use super::facts::{Book, three};
use super::reads::{look, short};
use super::things::{Thing, bare, centre_of, stand, strip_root, under};
use crate::cmd::diff::sizes;

const NEAR: f64 = 1e-3;
const MOST: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum What {
    Added,
    Other,
    Moved,
    Gone,
}

impl What {
    pub(super) const fn word(self) -> &'static str {
        match self {
            Self::Added => "Added",
            Self::Other => "Changed",
            Self::Moved => "Moved",
            Self::Gone => "Gone",
        }
    }
}

pub(super) struct Change {
    pub what: What,
    pub now: Vec<usize>,
    pub was: Vec<usize>,
    pub lines: Vec<String>,
}

pub(super) struct Side<'a> {
    pub book: &'a Book<'a>,
    pub part: &'a EvaluatedPart,
}

fn find<'a>(root: &'a EvaluatedPart, path: &str) -> Option<&'a EvaluatedPart> {
    path.split('.').filter(|name| !name.is_empty()).try_fold(root, |part, name| {
        part.children.get(name).or_else(|| match part.fields.get(name) {
            Some(Value::PartInstance(child)) => Some(child),
            _ => None,
        })
    })
}

impl Side<'_> {
    fn path(&self, thing: &Thing<'_>) -> String {
        strip_root(&self.book.machine.design.root, &thing.node.path).to_owned()
    }

    fn spots(&self, thing: &Thing<'_>) -> Vec<V3> {
        let mine = self.book.machine.bodies.iter().filter(|body| under(&body.path, &thing.node.path));
        mine.filter_map(|body| body.bounds()).map(centre_of).collect()
    }

    fn shape(&self, thing: &Thing<'_>) -> BTreeMap<String, Vec<[V3; 2]>> {
        let mut out: BTreeMap<String, Vec<[V3; 2]>> = BTreeMap::new();
        for body in self.book.machine.bodies.iter().filter(|body| under(&body.path, &thing.node.path)) {
            let Some(middle) = body.bounds().map(centre_of) else {
                continue;
            };
            for leaf in &body.leaves {
                let name = bare(&leaf.path).strip_prefix(&thing.node.path).unwrap_or(bare(&leaf.path));
                let own = out.entry(name.trim_start_matches('.').to_owned()).or_default();
                own.push([centre_of(leaf.bounds) - middle, leaf.bounds.size()]);
            }
        }
        out
    }
}

fn apart(a: V3, b: V3) -> bool {
    (a - b).size() > NEAR
}

fn values(now: &EvaluatedPart, was: &EvaluatedPart) -> Vec<String> {
    let read = |part: &EvaluatedPart| {
        let mut all = BTreeMap::new();
        sizes(part, &mut all);
        let own = |(path, size): (String, (f64, f64))| Some((path.strip_prefix(&part.path)?.trim_start_matches('.').to_owned(), size));
        all.into_iter().filter_map(own).collect::<BTreeMap<_, _>>()
    };
    let mut keys: Vec<String> = diff_tolerance_maps(&read(was), &read(now)).changes.into_iter().map(|one| one.key).collect();
    let words = |value: Option<&Value>| match value {
        Some(value @ (Value::Text(_) | Value::Variant(_) | Value::Bool(_))) => short(value),
        _ => None,
    };
    let texts = now.fields.keys().filter(|name| words(now.fields.get(*name)) != words(was.fields.get(*name)));
    keys.extend(texts.cloned());
    keys.sort_by_key(|key| (key.contains('.'), !now.inputs.contains(key), key.clone()));
    keys.dedup();
    keys.retain(|key| key != "about");
    let say = |part: &EvaluatedPart, key: &str| look(part, &format!("{}.{key}", part.path)).and_then(short);
    let mut out = Vec::new();
    let (mut new, mut gone) = (Vec::new(), Vec::new());
    for key in &keys {
        match (say(was, key), say(now, key)) {
            (Some(was), Some(now)) if was != now => out.push(format!("{key}: was {was}, now {now}")),
            (None, Some(now)) => new.push(format!("{key} = {now}")),
            (Some(was), None) => gone.push(format!("{key} = {was}")),
            _ => {}
        }
    }
    let more = out.len().saturating_sub(MOST);
    if more > 0 {
        out.truncate(MOST);
        out.push(format!("and {more} more sizes that follow from these"));
    }
    for (word, names) in [("sizes it did not have", new), ("sizes it has no more", gone)] {
        if !names.is_empty() {
            out.push(format!("{word}: {}", few(&names)));
        }
    }
    out
}

fn few(names: &[String]) -> String {
    let more = names.len().saturating_sub(MOST);
    let shown = names.get(..MOST.min(names.len())).unwrap_or_default().join(", ");
    if more > 0 { format!("{shown} and {more} more") } else { shown }
}

fn pieces(now: &BTreeMap<String, Vec<[V3; 2]>>, was: &BTreeMap<String, Vec<[V3; 2]>>) -> Vec<String> {
    let same = |a: &Vec<[V3; 2]>, b: &Vec<[V3; 2]>| {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| !apart(a[0], b[0]) && !apart(a[1], b[1]))
    };
    let list = |names: Vec<&String>| few(&names.iter().map(|name| if name.is_empty() { "the whole".to_owned() } else { format!("`{name}`") }).collect::<Vec<_>>());
    let new: Vec<&String> = now.keys().filter(|name| !was.contains_key(*name)).collect();
    let gone: Vec<&String> = was.keys().filter(|name| !now.contains_key(*name)).collect();
    let other: Vec<&String> = now.iter().filter(|(name, one)| was.get(*name).is_some_and(|old| !same(one, old))).map(|(name, _)| name).collect();
    let groups = [("new in its shape", new), ("gone from its shape", gone), ("other size or place within it", other)];
    groups.into_iter().filter(|(_, names)| !names.is_empty()).map(|(word, names)| format!("{word}: {}", list(names))).collect()
}

fn compare(now: &Side<'_>, at: usize, was: &Side<'_>, old: usize) -> Option<(What, Vec<String>)> {
    let (thing, before) = (now.book.things.get(at)?, was.book.things.get(old)?);
    let mut lines = Vec::new();
    let (name, known) = (now.book.names.get(at)?, was.book.names.get(old)?);
    if name != known {
        lines.push(format!("was {known}, now {name}"));
    }
    if let (Some(part), Some(before)) = (find(now.part, &now.path(thing)), find(was.part, &was.path(before))) {
        lines.extend(values(part, before));
    }
    let (spots, places) = (now.spots(thing), was.spots(before));
    if spots.len() != places.len() {
        lines.push(format!("{} of them, were {}", spots.len(), places.len()));
    }
    let turned = |side: &Side<'_>, thing: &Thing<'_>| {
        let pose = stand(&side.book.machine.design.root, &thing.node.path);
        [pose.turn(V3::X), pose.turn(V3::Y)]
    };
    let (a, b) = (turned(now, thing), turned(was, before));
    let turn = apart(a[0], b[0]) || apart(a[1], b[1]);
    if !turn {
        lines.extend(pieces(&now.shape(thing), &was.shape(before)));
    }
    let what = if lines.is_empty() { What::Moved } else { What::Other };
    let shift = spots.iter().zip(&places).map(|(now, was)| (*now, *was)).find(|(now, was)| apart(*now, *was));
    if let Some((spot, place)) = shift {
        lines.push(format!("moved by ({}) mm", three(spot - place, ", ")));
    }
    if turn {
        lines.push("turned".to_owned());
    }
    (!lines.is_empty()).then_some((what, lines))
}

pub(super) fn of(now: &Side<'_>, was: &Side<'_>) -> Vec<Change> {
    let old: BTreeMap<String, usize> = was.book.things.iter().enumerate().map(|(at, thing)| (was.path(thing), at)).collect();
    let mut out: Vec<Change> = Vec::new();
    for page in now.book.pages {
        let from = out.len();
        for at in *page {
            let Some(thing) = now.book.things.get(*at) else {
                continue;
            };
            let known = old.get(&now.path(thing)).copied();
            let found = match known {
                None => Some((What::Added, Vec::new())),
                Some(known) => compare(now, *at, was, known),
            };
            let Some((what, lines)) = found else {
                continue;
            };
            let same = |(index, one): (usize, &Change)| {
                one.what == what && one.lines == lines && (index >= from || what == What::Moved)
            };
            let place = out.iter().enumerate().position(|(index, one)| same((index, one)));
            match place.and_then(|place| out.get_mut(place)) {
                Some(one) => {
                    one.now.push(*at);
                    one.was.extend(known);
                }
                None => out.push(Change { what, now: vec![*at], was: known.into_iter().collect(), lines }),
            }
        }
    }
    let here: Vec<String> = now.book.things.iter().map(|thing| now.path(thing)).collect();
    for page in was.book.pages {
        let gone = |at: &usize| was.book.things.get(*at).is_some_and(|thing| !here.contains(&was.path(thing)));
        let gone: Vec<usize> = page.iter().copied().filter(gone).collect();
        if !gone.is_empty() {
            out.push(Change { what: What::Gone, now: Vec::new(), was: gone, lines: Vec::new() });
        }
    }
    let first = |one: &Change| one.what == What::Moved;
    out.sort_by_key(first);
    out
}
