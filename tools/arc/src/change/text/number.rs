use std::collections::{BTreeMap, BTreeSet};

use acadrust::{CadDocument, Handle};
use arc_cad::P2;
use arc_design::Value;
use arc_drawing::{Balloon, Frame, Labels, labels};

use super::balloon::{closed, write};
use super::list;
use super::note;
use crate::change::act::{only, taken};
use crate::change::give::Given;
use crate::change::layout::align::groups;
use crate::change::want::{self, Done};

pub(in crate::change) fn whole(name: &str, value: &Value) -> Done<usize> {
    let own = want::plain(name, value)?;
    let found = (1..1000_u16).find(|known| (f64::from(*known) - own).abs() < 1e-9);
    let wrong = || format!("`{name}` is a whole number from 1 to 999");
    found.map(usize::from).ok_or_else(wrong)
}

fn turn((low, high): Frame, p: P2) -> (u8, f64) {
    let ways = [
        (low.x - p.x, (0, p.y)),
        (p.y - high.y, (1, p.x)),
        (p.x - high.x, (2, -p.y)),
        (low.y - p.y, (3, -p.x)),
    ];
    let most = ways.into_iter().max_by(|a, b| a.0.total_cmp(&b.0));
    most.map_or((0, 0.0), |own| own.1)
}

fn around(doc: &CadDocument, chosen: &[Handle]) -> Vec<Balloon> {
    let mut out = Vec::new();
    for mut group in groups(doc, chosen).0 {
        let key = |own: &Balloon| turn(group.area, own.at);
        group.own.sort_by(|a, b| {
            let (a, b) = (key(a), key(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        out.extend(group.own);
    }
    out
}

fn clash(labels: &Labels) -> Option<String> {
    let mut seen: BTreeMap<usize, String> = BTreeMap::new();
    for line in &labels.list {
        let name = line.name();
        if let Some(known) = seen.get(&line.number).filter(|known| **known != name) {
            return Some(format!(
                "number {} stands on two rows of the parts list, {known} and {name}, so nothing says which part its balloons mean; `set` one of them first",
                line.number
            ));
        }
        seen.insert(line.number, name);
    }
    None
}

fn joined(own: &[usize]) -> String {
    let all: Vec<String> = own.iter().map(ToString::to_string).collect();
    all.join(", ")
}

pub(in crate::change) fn renumber(
    doc: &mut CadDocument,
    chosen: &[Handle],
    given: &Given,
) -> Done<Vec<String>> {
    only(given, &["order", "from"], "renumber")?;
    let way = taken(given, "order").map_or(Ok("around"), |own| want::text("order", own))?;
    if !["around", "list", "end"].contains(&way) {
        return Err(format!(
            "`order` is \"around\" each view, down the \"list\", or at the \"end\" so every other number stays, not \"{way}\""
        ));
    }
    let labels = labels(doc);
    if way != "end"
        && let Some(wrong) = clash(&labels)
    {
        return Err(wrong);
    }
    let (mine, others): (Vec<&Balloon>, Vec<&Balloon>) = labels
        .balloons
        .iter()
        .partition(|own| chosen.contains(&own.key()));
    let held: BTreeSet<usize> = others.iter().map(|own| own.number).collect();
    let picked: BTreeSet<usize> = mine.iter().map(|own| own.number).collect();
    let mut order: Vec<usize> = Vec::new();
    let mut add = |number: usize| {
        if (way == "end" || !held.contains(&number)) && !order.contains(&number) {
            order.push(number);
        }
    };
    if way == "list" {
        if labels.list.is_empty() {
            return Err(
                "the drawing has no parts list Arc can read; use order = \"around\"".to_owned(),
            );
        }
        labels.list.iter().for_each(|line| add(line.number));
    }
    around(doc, chosen).iter().for_each(|own| add(own.number));
    let loose = labels
        .list
        .iter()
        .filter(|line| !held.contains(&line.number));
    if way == "around" {
        loose.for_each(|line| add(line.number));
    }
    let listed = labels.list.iter().map(|line| line.number);
    let most = held
        .iter()
        .copied()
        .chain(listed.filter(|own| way != "end" || !picked.contains(own) || held.contains(own)))
        .max()
        .unwrap_or(0);
    let start = match taken(given, "from") {
        Some(own) => whole("from", own)?,
        None if way == "end" => most + 1,
        None => 1,
    };
    let fixed: BTreeSet<usize> = if way == "end" {
        held.iter().copied().chain(1..=most).collect()
    } else {
        held.clone()
    };
    let free = (start..).filter(|own| !fixed.contains(own));
    let new: BTreeMap<usize, usize> = order.iter().copied().zip(free).collect();
    if new.values().any(|own| *own > 999) {
        return Err("the numbers would go past 999".to_owned());
    }
    for own in &mine {
        if let Some(number) = new.get(&own.number).filter(|to| **to != own.number) {
            write(doc, own.hold, &number.to_string())?;
        }
    }
    let mut said: Vec<String> = closed(&labels).into_iter().collect();
    let split: Vec<usize> = picked.intersection(&held).copied().collect();
    if way != "end" && !split.is_empty() {
        said.push(format!(
            "{} stay: the same number stands on balloons left out of this change",
            joined(&split)
        ));
    }
    let shared = |number: usize| way == "end" && held.contains(&number);
    let rows: BTreeMap<usize, usize> = new
        .iter()
        .filter(|(old, _)| !shared(**old))
        .map(|(old, new)| (*old, *new))
        .collect();
    let moved: Vec<(usize, usize)> = new
        .iter()
        .filter(|(old, new)| old != new)
        .map(|(old, new)| (*old, *new))
        .collect();
    if moved.is_empty() {
        said.push("every number already stands in that order".to_owned());
        return Ok(said);
    }
    said.extend(list::renumber(doc, &labels.list, &rows, way)?);
    for (old, new) in moved.iter().filter(|(old, _)| shared(*old)) {
        said.push(format!(
            "number {old} had two parts; this one is now {new} and needs its own row in the parts list"
        ));
    }
    said.extend(note::renumber(doc, &rows));
    let pairs: Vec<String> = moved
        .iter()
        .map(|(old, new)| format!("{old} -> {new}"))
        .collect();
    said.push(format!("numbers changed: {}", pairs.join(", ")));
    if way != "end" {
        said.push("if a workshop already uses the old numbers, tell it, or undo this and give only the new parts numbers with order = \"end\"".to_owned());
    }
    Ok(said)
}
