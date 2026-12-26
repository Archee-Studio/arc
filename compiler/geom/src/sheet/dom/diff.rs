use std::collections::{HashMap, HashSet};

use super::super::{Item, Mark, Sheet};
use super::page::record;
use super::say::{self, EXACT, FENCE, handle, list, put, quote};
use super::shape::{Blocks, Kind, told};
use super::touch::{Touch, counted};
use super::{HANDLES_MOST, POINTS_MOST, TEXT_MOST, layer, spaces};
use body::{Body, close};
use held::{blocks, groups, parts};
use stale::stale;
use style::{layers, renamed, restyled, settings};

mod body;
mod held;
mod stale;
mod style;

const LINES_MOST: usize = 60;
const SAME: f64 = 1e-6;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diff {
    pub text: String,
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
    pub other: usize,
    pub left: Vec<String>,
    pub untied: usize,
    pub lettered: Vec<String>,
}

impl Diff {
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.added == 0 && self.removed == 0 && self.changed == 0 && self.other == 0
    }
}

struct Side<'a> {
    sheet: &'a Sheet,
    blocks: Blocks<'a>,
    items: Vec<(Key<'a>, &'a Item)>,
}

type Key<'a> = (&'static str, &'a str, usize);

fn keyed<'a>(space: &'static str, items: &'a [Item]) -> Vec<(Key<'a>, &'a Item)> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    items
        .iter()
        .map(|item| {
            let own = item.look.handle.as_str();
            let many = seen.entry(own).or_default();
            let key = (space, own, *many);
            *many = many.saturating_add(1);
            (key, item)
        })
        .collect()
}

impl<'a> Side<'a> {
    fn of(sheet: &'a Sheet) -> Self {
        let spaces = spaces(sheet).into_iter();
        Self {
            sheet,
            blocks: Blocks::of(sheet),
            items: spaces
                .flat_map(|space| keyed(space.name, space.items))
                .collect(),
        }
    }
}

struct Change<'a> {
    was: &'a Item,
    now: &'a Item,
}

fn drawn_same(was: &Side<'_>, now: &Side<'_>, own: &Change<'_>) -> bool {
    if own.was.mark != own.now.mark {
        return false;
    }
    let Mark::Dimension { block, .. } = &own.now.mark else {
        return true;
    };
    let (old, new) = (was.blocks.items(block), now.blocks.items(block));
    old.len() == new.len() && old.iter().zip(new).all(|(a, b)| a.mark == b.mark)
}

fn reshaped(was: &Side<'_>, now: &Side<'_>, own: &Change<'_>) -> Option<String> {
    if drawn_same(was, now, own) {
        return None;
    }
    let old = Body::of(&own.was.mark, &was.blocks);
    let new = Body::of(&own.now.mark, &now.blocks);
    if let Some([dx, dy]) = old.slid(&new) {
        let still = dx.abs() <= SAME && dy.abs() <= SAME;
        return (!still).then(|| format!("moved {}", say::at([dx, dy], EXACT)));
    }
    if old.alike(&new) && old.spots.is_empty() && new.spots.is_empty() {
        return None;
    }
    let (old, new) = (
        told(&own.was.mark, EXACT, POINTS_MOST.max(TEXT_MOST)),
        told(&own.now.mark, EXACT, POINTS_MOST.max(TEXT_MOST)),
    );
    Some(if old == new {
        if new.is_empty() {
            "redrawn".to_owned()
        } else {
            format!("redrawn, still {new}")
        }
    } else {
        format!("{old} => {new}")
    })
}

struct Told {
    text: String,
    lines: usize,
    left: usize,
}

impl Told {
    fn line(&mut self, args: std::fmt::Arguments<'_>) {
        if self.lines >= LINES_MOST {
            self.left = self.left.saturating_add(1);
            return;
        }
        put(&mut self.text, args);
        self.text.push('\n');
        self.lines = self.lines.saturating_add(1);
    }
}

fn told_mark(mark: &Mark) -> String {
    told(mark, EXACT, TEXT_MOST)
}

fn gone(side: &Side<'_>, items: &[(Key<'_>, &Item)], told: &mut Told) {
    let mut order: Vec<(Kind, String)> = Vec::new();
    let mut held: HashMap<(Kind, String), Vec<&str>> = HashMap::new();
    for ((space, ..), item) in items {
        let kind = Kind::of(&item.mark);
        if !kind.drawn() {
            told.line(format_args!(
                "- {} {} {}",
                kind.word(),
                handle(&item.look.handle),
                told_mark(&item.mark)
            ));
            continue;
        }
        let place = if space.is_empty() { "" } else { " in " };
        let name = quote(layer(side.sheet, item), TEXT_MOST);
        let key = (kind, format!("{place}{space} on layer {name}"));
        held.entry(key.clone())
            .or_insert_with(|| {
                order.push(key);
                Vec::new()
            })
            .push(&item.look.handle);
    }
    for key in order {
        if let Some(own) = held.get(&key) {
            told.line(format_args!(
                "- {}{}: {}",
                key.0.many(own.len()),
                key.1,
                list(own.iter().copied(), HANDLES_MOST)
            ));
        }
    }
}

fn changes<'a>(
    was: &Side<'a>,
    now: &Side<'a>,
    names: &HashMap<&str, &str>,
    told: &mut Told,
) -> (usize, HashSet<Key<'a>>) {
    let mut moved = HashSet::new();
    let before: HashMap<Key<'_>, &Item> = was.items.iter().copied().collect();
    let mut order: Vec<String> = Vec::new();
    let mut held: HashMap<String, Vec<&Item>> = HashMap::new();
    let mut many = 0usize;
    for (key, now_item) in &now.items {
        let Some(was_item) = before.get(key) else {
            continue;
        };
        let own = Change {
            was: was_item,
            now: now_item,
        };
        let mut steps: Vec<String> = reshaped(was, now, &own).into_iter().collect();
        if !steps.is_empty() {
            moved.insert(*key);
        }
        steps.extend(restyled(was, now, &own, names));
        if let (true, Mark::Hatch(old), Mark::Hatch(new)) =
            (steps.is_empty(), &own.was.mark, &own.now.mark)
            && !(old.lines.len() == new.lines.len()
                && old.lines.iter().zip(&new.lines).all(|(a, b)| close(a, b)))
        {
            steps.push("pattern lines changed".to_owned());
        }
        if steps.is_empty() {
            continue;
        }
        many = many.saturating_add(1);
        let step = steps.join("; ");
        held.entry(step.clone())
            .or_insert_with(|| {
                order.push(step);
                Vec::new()
            })
            .push(now_item);
    }
    for step in order {
        match held.get(&step).map(Vec::as_slice) {
            Some([item]) => told.line(format_args!(
                "~ {} {}: {step}",
                Kind::of(&item.mark).word(),
                handle(&item.look.handle)
            )),
            Some(all) => told.line(format_args!(
                "~ {}: {step}: {}",
                counted(all),
                list(all.iter().map(|own| own.look.handle.as_str()), HANDLES_MOST)
            )),
            None => {}
        }
    }
    (many, moved)
}

fn fresh(now: &Side<'_>, added: &[(Key<'_>, &Item)], told: &mut Told) {
    if added.is_empty() {
        return;
    }
    for space in spaces(now.sheet) {
        let own: Vec<&Item> = added
            .iter()
            .filter(|((name, ..), _)| *name == space.name)
            .map(|(_, item)| *item)
            .collect();
        if own.is_empty() {
            continue;
        }
        let touch = Touch::of(now.sheet, space.items);
        let place = if space.name.is_empty() { "" } else { " in " };
        for item in own {
            told.line(format_args!(
                "+ {} {}{place}{} on layer {}: {}",
                Kind::of(&item.mark).word(),
                handle(&item.look.handle),
                space.name,
                quote(layer(now.sheet, item), TEXT_MOST),
                record(now.sheet, item, &touch, EXACT, TEXT_MOST)
            ));
        }
    }
}

#[must_use]
pub fn diff(was: &Sheet, now: &Sheet) -> Diff {
    let (was, now) = (Side::of(was), Side::of(now));
    let names = renamed(was.sheet, now.sheet);
    let old: HashSet<Key<'_>> = was.items.iter().map(|(key, _)| *key).collect();
    let new: HashSet<Key<'_>> = now.items.iter().map(|(key, _)| *key).collect();
    let added: Vec<(Key<'_>, &Item)> = now
        .items
        .iter()
        .filter(|(key, _)| !old.contains(key))
        .copied()
        .collect();
    let removed: Vec<(Key<'_>, &Item)> = was
        .items
        .iter()
        .filter(|(key, _)| !new.contains(key))
        .copied()
        .collect();
    let lost: HashSet<&str> = removed.iter().map(|((_, own, _), _)| *own).collect();
    let mut told = Told {
        text: String::new(),
        lines: 0,
        left: 0,
    };
    let mut other = settings(was.sheet, now.sheet, &names);
    other.extend(layers(was.sheet, now.sheet, &names));
    other.extend(blocks(&was, &now, &names));
    other.extend(parts(was.sheet, now.sheet, &lost));
    other.extend(groups(was.sheet, now.sheet, &lost));
    let (changed, moved) = changes(&was, &now, &names, &mut told);
    gone(&was, &removed, &mut told);
    fresh(&now, &added, &mut told);
    for line in &other {
        told.line(format_args!("{line}"));
    }
    let dropped: HashSet<Key<'_>> = removed.iter().map(|(key, _)| *key).collect();
    let left = stale(&was, &now, &moved, &dropped);
    let lettered = |item: &Item| {
        matches!(
            item.mark,
            Mark::Text(_) | Mark::Dimension { .. } | Mark::Insert(_)
        )
    };
    let touched = now
        .items
        .iter()
        .filter(|(key, item)| lettered(item) && (moved.contains(key) || !old.contains(key)));
    let mut out = Diff {
        text: String::new(),
        lettered: touched.map(|(_, item)| item.look.handle.clone()).collect(),
        left: left.handles.clone(),
        untied: left.untied,
        added: added.len(),
        removed: removed.len(),
        changed,
        other: other.len(),
    };
    if out.is_empty() {
        out.text.push_str("nothing changed\n");
        return out;
    }
    put(
        &mut out.text,
        format_args!(
            "{} added, {} removed, {changed} changed, {} other changes",
            out.added, out.removed, out.other
        ),
    );
    if !left.handles.is_empty() {
        let what = say::sizes(left.handles.len());
        put(&mut out.text, format_args!("; {what} not updated"));
    }
    out.text.push('\n');
    let notes = left.lines.join("\n");
    if told.text.contains('"') || notes.contains('"') {
        out.text.push_str(FENCE);
    }
    if !notes.is_empty() {
        out.text.push_str(&notes);
        out.text.push('\n');
    }
    out.text.push_str(&told.text);
    if told.left > 0 {
        put(
            &mut out.text,
            format_args!(
                "+{} more lines not shown: take a snapshot by region, layer or handles\n",
                told.left
            ),
        );
    }
    out
}
