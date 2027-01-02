use std::collections::BTreeMap;

use crate::codec::dxf::doc::{Doc, GroupObj, Handle};
use crate::codec::dxf::tie::react;
use crate::codec::provenance::OWNER_APP_ID;
pub(crate) use crate::ink::flat::{Box2, P2, Path2};
pub(crate) use crate::ink::merge::{near, runs_on};
pub(crate) use crate::ink::paper::Drawing;

fn plain(name: &str) -> String {
    let word = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    name.chars().map(word).collect()
}

fn spot(p: P2) -> [u64; 2] {
    [p.x.to_bits(), p.y.to_bits()]
}

fn holds(room: &Box2, p: P2) -> bool {
    let (low, high) = (room.low, room.high);
    let slack = 0.01 * low.to(high) + 0.1;
    p.x > low.x - slack && p.x < high.x + slack && p.y > low.y - slack && p.y < high.y + slack
}

#[derive(Default)]
pub(crate) struct Held {
    pub(crate) lines: Vec<(Handle, Path2)>,
    pub(crate) axes: Vec<(Handle, Path2)>,
    pub(crate) faces: Vec<(Handle, P2)>,
}

const SAME: f64 = 1e-6;

pub(crate) fn groups(doc: &mut Doc, parts: &[Drawing], held: &Held) {
    let mut found: Vec<Vec<Handle>> = vec![Vec::new(); parts.len()];
    let mut rooms: Vec<(usize, Box2, &Path2)> = Vec::new();
    let mut whole: BTreeMap<[u64; 2], usize> = BTreeMap::new();
    for (index, part) in parts.iter().enumerate() {
        for path in &part.paths {
            whole.entry(spot(path.at(0.5))).or_insert(index);
            let room = Box2::around((0..=32).map(|step| path.at(f64::from(step) / 32.0)));
            rooms.extend(room.map(|room| (index, room, path)));
        }
    }
    for (handle, path) in &held.lines {
        let middle = path.at(0.5);
        let own = whole.get(&spot(middle)).copied().or_else(|| {
            let mut all = rooms.iter();
            let found = all.find(|(_, room, path)| holds(room, middle) && near(path, middle));
            found.map(|(index, ..)| *index)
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
    let shelf = doc.handles.group_dict;
    let mut owner_app_ready = doc.has_app_id(OWNER_APP_ID);
    let mut views: BTreeMap<&str, usize> = BTreeMap::new();
    for (part, entities) in parts.iter().zip(found) {
        if !entities.is_empty() && !owner_app_ready {
            let h = doc.allocate_handle();
            doc.app_ids.push((h, OWNER_APP_ID.to_owned()));
            owner_app_ready = true;
        }
        for handle in &entities {
            if let Some(entity) = doc.get_entity_mut(*handle) {
                if let Some(layer) = &part.layer {
                    layer.clone_into(&mut entity.common.layer);
                }
                if owner_app_ready {
                    entity
                        .common
                        .upsert_xdata_string(OWNER_APP_ID, part.part.clone());
                }
            }
        }
        let view = views.entry(&part.part).or_default();
        *view += 1;
        if entities.is_empty() {
            continue;
        }
        let name = format!("{}_{view}", plain(&part.part));
        let handle = doc.allocate_handle();
        for entity in &entities {
            react(doc, *entity, handle);
        }
        doc.groups.push(GroupObj {
            handle,
            owner: shelf,
            description: part.part.clone(),
            entities,
        });
        if let Some(dict) = doc.dicts.get_mut(&shelf) {
            dict.add_entry(name, handle);
        }
    }
}
