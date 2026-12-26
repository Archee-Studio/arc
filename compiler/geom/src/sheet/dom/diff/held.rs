use std::collections::{HashMap, HashSet};

use super::super::super::{Item, Label, Sheet};
use super::super::say::{count, handle, list, quote};
use super::super::shape::drawings;
use super::super::{HANDLES_MOST, TEXT_MOST, called};
use super::style::restyled;
use super::{Change, Key, Side, keyed, reshaped};

fn swapped(was: &HashSet<&str>, now: &HashSet<&str>, gone: &HashSet<&str>) -> Option<String> {
    let mut added: Vec<&str> = now.difference(was).copied().collect();
    let mut removed: Vec<&str> = was
        .difference(now)
        .filter(|own| !gone.contains(*own))
        .copied()
        .collect();
    added.sort_unstable();
    removed.sort_unstable();
    let mut out = Vec::new();
    if !added.is_empty() {
        out.push(format!("gained {}", list(added, HANDLES_MOST)));
    }
    if !removed.is_empty() {
        out.push(format!("lost {}", list(removed, HANDLES_MOST)));
    }
    (!out.is_empty()).then(|| out.join("; "))
}

struct Group<'a> {
    members: &'a [String],
    label: Option<&'a Label>,
    called: String,
}

impl Group<'_> {
    fn first(&self) -> String {
        handle(self.members.first().map_or("", String::as_str))
    }
}

fn bundled(sheet: &Sheet) -> Vec<Group<'_>> {
    let all = sheet.bundles.iter().enumerate();
    all.map(|(index, members)| Group {
        members,
        label: sheet
            .labels
            .get(index)
            .filter(|own| **own != Label::default()),
        called: called(sheet, index),
    })
    .collect()
}

pub(super) fn groups(was: &Sheet, now: &Sheet, gone: &HashSet<&str>) -> Vec<String> {
    let (old, new) = (bundled(was), bundled(now));
    let key = |own: &Group<'_>| (own.members.to_vec(), own.label.cloned());
    let known: HashSet<_> = old.iter().map(key).collect();
    let kept: HashSet<_> = new.iter().map(key).collect();
    let mut new: Vec<Option<&Group<'_>>> = new
        .iter()
        .filter(|own| !known.contains(&key(own)))
        .map(Some)
        .collect();
    let mut out = Vec::new();
    for old in old.iter().filter(|own| !kept.contains(&key(own))) {
        let held: HashSet<&str> = old.members.iter().map(String::as_str).collect();
        let name = format!("{}{}", old.first(), old.called);
        let mut best: Option<(usize, usize)> = None;
        for (index, own) in new.iter().enumerate() {
            let Some(own) = own else {
                continue;
            };
            let same = own.members.iter().filter(|one| held.contains(one.as_str()));
            let many = same.count();
            if many > 0 && best.is_none_or(|(most, _)| many > most) {
                best = Some((many, index));
            }
        }
        let Some(own) = best
            .and_then(|(_, index)| new.get_mut(index))
            .and_then(Option::take)
        else {
            let many = count(old.members.len(), "item");
            out.push(format!("- group {name}: {many}"));
            continue;
        };
        let now: HashSet<&str> = own.members.iter().map(String::as_str).collect();
        let mut steps: Vec<String> = swapped(&held, &now, gone).into_iter().collect();
        if own.label != old.label {
            let next = if own.called.is_empty() {
                " without a name"
            } else {
                &own.called
            };
            steps.push(format!("now{next}"));
        }
        if !steps.is_empty() {
            out.push(format!("~ group {name}: {}", steps.join("; ")));
        }
    }
    for own in new.into_iter().flatten() {
        out.push(format!(
            "+ group {}{}: {}",
            own.first(),
            own.called,
            list(own.members.iter().map(String::as_str), HANDLES_MOST)
        ));
    }
    out
}

pub(super) fn parts(was: &Sheet, now: &Sheet, gone: &HashSet<&str>) -> Vec<String> {
    let held = |sheet: &'_ Sheet| -> HashMap<String, HashSet<String>> {
        let all: Vec<&Item> = sheet
            .items
            .iter()
            .chain(sheet.model.iter().flatten())
            .collect();
        let named = sheet.parts.iter().map(|(name, places)| {
            let own = places
                .iter()
                .filter_map(|index| usize::try_from(*index).ok())
                .filter_map(|index| all.get(index))
                .map(|item| item.look.handle.clone());
            (name.clone(), own.collect())
        });
        named.collect()
    };
    let (old, new) = (held(was), held(now));
    let as_set = |own: Option<&'_ HashSet<String>>| -> Vec<String> {
        own.into_iter().flatten().cloned().collect()
    };
    let fresh = now.parts.iter().filter(|(name, _)| !old.contains_key(name));
    let names = was.parts.iter().chain(fresh).map(|(name, _)| name);
    let mut out = Vec::new();
    for name in names {
        let (a, b) = (old.get(name), new.get(name));
        if a == b {
            continue;
        }
        let told = quote(name, TEXT_MOST);
        match (a, b) {
            (Some(own), None) => {
                out.push(format!("- part {told}: {}", count(own.len(), "item")));
            }
            (None, Some(own)) => {
                out.push(format!("+ part {told}: {}", count(own.len(), "item")));
            }
            _ => {
                let (a, b) = (as_set(a), as_set(b));
                let a: HashSet<&str> = a.iter().map(String::as_str).collect();
                let b: HashSet<&str> = b.iter().map(String::as_str).collect();
                if let Some(step) = swapped(&a, &b, gone) {
                    out.push(format!("~ part {told}: {step}"));
                }
            }
        }
    }
    if was.groups != now.groups {
        out.push("~ the list of part kinds changed".to_owned());
    }
    out
}

pub(super) fn blocks(was: &Side<'_>, now: &Side<'_>, names: &HashMap<&str, &str>) -> Vec<String> {
    let (skip_old, skip_new) = (drawings(was.sheet), drawings(now.sheet));
    let mut out = Vec::new();
    for old in &was.sheet.blocks {
        if skip_old.contains(old.name.as_str()) {
            continue;
        }
        let name = quote(&old.name, TEXT_MOST);
        let Some(new) = now.blocks.get(&old.name) else {
            out.push(format!("- block definition {name} is not used any more"));
            continue;
        };
        let before: HashMap<Key<'_>, &Item> = keyed("", &old.items).into_iter().collect();
        let after: HashMap<Key<'_>, &Item> = keyed("", &new.items).into_iter().collect();
        let added = after
            .keys()
            .filter(|key| !before.contains_key(*key))
            .count();
        let removed = before
            .keys()
            .filter(|key| !after.contains_key(*key))
            .count();
        let changed = before
            .iter()
            .filter_map(|(key, old)| Some((*old, *after.get(key)?)))
            .map(|(was, now)| Change { was, now })
            .filter(|own| {
                reshaped(was, now, own).is_some() || !restyled(was, now, own, names).is_empty()
            })
            .count();
        if added + removed + changed > 0 {
            out.push(format!(
                "~ block definition {name}: {added} added, {removed} removed, {changed} changed inside"
            ));
        } else if old.base != new.base {
            out.push(format!("~ block definition {name}: base point moved"));
        }
    }
    for new in &now.sheet.blocks {
        if was.blocks.get(&new.name).is_none() && !skip_new.contains(new.name.as_str()) {
            out.push(format!(
                "+ block definition {}: {}",
                quote(&new.name, TEXT_MOST),
                count(new.items.len(), "item")
            ));
        }
    }
    out
}
