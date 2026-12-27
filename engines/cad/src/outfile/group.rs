use std::collections::{BTreeMap, HashSet};

use acadrust::objects::{Group, ObjectType};
use acadrust::{CadDocument, Handle};

use super::setup::weight;
use super::tie::react;
use crate::flat::{Box2, Ink, P2, Path2};
use crate::merge::{near, runs_on};
use crate::paper::Drawing;
use crate::standard::Look;

fn plain(name: &str) -> String {
    let word = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    name.chars().map(word).collect()
}

fn spot(p: P2) -> [u64; 2] {
    [p.x.to_bits(), p.y.to_bits()]
}

fn same(path: &Path2) -> [[u64; 2]; 3] {
    let (one, two) = (spot(path.at(0.0)), spot(path.at(1.0)));
    [one.min(two), spot(path.at(0.5)), one.max(two)]
}

fn holds(room: &Box2, p: P2) -> bool {
    let (low, high) = (room.low, room.high);
    let slack = 0.01 * low.to(high) + 0.1;
    p.x > low.x - slack && p.x < high.x + slack && p.y > low.y - slack && p.y < high.y + slack
}

#[derive(Default)]
pub(super) struct Held {
    pub(super) lines: Vec<(Handle, Path2)>,
    pub(super) axes: Vec<(Handle, Path2)>,
    pub(super) faces: Vec<(Handle, P2)>,
}

const SAME: f64 = 1e-6;

fn named(doc: &CadDocument, shelf: Handle, name: &str) -> bool {
    matches!(doc.objects.get(&shelf), Some(ObjectType::Dictionary(names)) if names.get(name).is_some())
}

pub(super) fn groups(doc: &mut CadDocument, parts: &[Drawing], held: &Held, look: &Look) {
    let mut found: Vec<Vec<Handle>> = vec![Vec::new(); parts.len()];
    let mut shared: HashSet<Handle> = HashSet::new();
    let mut rooms: Vec<(usize, Box2, &Path2)> = Vec::new();
    let mut whole: BTreeMap<[[u64; 2]; 3], usize> = BTreeMap::new();
    for (index, part) in parts.iter().enumerate() {
        for path in &part.paths {
            whole.entry(same(path)).or_insert(index);
            let room = Box2::around((0..=32).map(|step| path.at(f64::from(step) / 32.0)));
            rooms.extend(room.map(|room| (index, room, path)));
        }
    }
    for (handle, path) in &held.lines {
        let middle = path.at(0.5);
        let own = whole.get(&same(path)).copied().or_else(|| {
            let on = |own: &(usize, Box2, &Path2), p: P2| holds(&own.1, p) && near(own.2, p);
            let first = rooms.iter().find(|own| on(own, middle))?.0;
            let ends = [path.at(0.02), path.at(0.98)];
            let whole = |index: usize| {
                let own = || rooms.iter().filter(|own| own.0 == index);
                ends.iter().all(|end| own().any(|own| on(own, *end)))
            };
            let mut near = rooms.iter().filter(|own| on(own, middle));
            let all = near.find(|own| whole(own.0)).map(|own| own.0);
            if all.is_none() {
                shared.insert(*handle);
            }
            Some(all.unwrap_or(first))
        });
        if let Some(slot) = own.and_then(|at| found.get_mut(at)) {
            slot.push(*handle);
        }
    }
    for (handle, path) in &held.axes {
        let own = parts
            .iter()
            .position(|part| part.axes.iter().any(|axis| runs_on(axis, path)));
        if let Some(slot) = own.and_then(|at| found.get_mut(at)) {
            slot.push(*handle);
        }
    }
    for (handle, at) in &held.faces {
        let own = parts
            .iter()
            .position(|part| part.faces.iter().any(|face| face.to(*at) < SAME));
        if let Some(slot) = own.and_then(|at| found.get_mut(at)) {
            slot.push(*handle);
        }
    }
    let shelf = doc.header.acad_group_dict_handle;
    let mut views: BTreeMap<&str, usize> = BTreeMap::new();
    for (part, mut entities) in parts.iter().zip(found) {
        if let Some(layer) = &part.layer {
            for handle in &entities {
                if let Some(entity) = doc.get_entity_mut(*handle) {
                    let common = entity.common_mut();
                    let ink = Ink::ALL.into_iter().chain(Ink::RARE);
                    if let Some(pen) = ink
                        .map(|ink| look.pen(ink))
                        .find(|pen| pen.name == common.layer)
                    {
                        common.line_weight = weight(pen.width);
                        pen.line.clone_into(&mut common.linetype);
                    }
                    layer.clone_into(&mut common.layer);
                }
            }
        }
        entities.retain(|handle| !shared.contains(handle));
        let view = views.entry(&part.part).or_default();
        *view += 1;
        let base = plain(&part.part);
        while named(doc, shelf, &format!("{base}_{view}")) {
            *view += 1;
        }
        if entities.is_empty() {
            continue;
        }
        let name = format!("{base}_{view}");
        let handle = doc.allocate_handle();
        for entity in &entities {
            react(doc, *entity, handle);
        }
        let group = Group {
            handle,
            owner: shelf,
            entities,
            ..Group::with_description(name.as_str(), part.part.as_str())
        };
        doc.objects.insert(handle, ObjectType::Group(group));
        if let Some(ObjectType::Dictionary(names)) = doc.objects.get_mut(&shelf) {
            names.add_entry(name, handle);
        }
    }
}
