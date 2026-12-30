use std::collections::BTreeMap;

use acadrust::objects::{Group, ObjectType};
use acadrust::tables::AppId;
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, Handle};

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

pub(crate) fn groups(doc: &mut CadDocument, parts: &[Drawing], held: &Held) {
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
    let shelf = doc.header.acad_group_dict_handle;
    let mut owner_app_ready = doc.app_ids.get(OWNER_APP_ID).is_some();
    let mut views: BTreeMap<&str, usize> = BTreeMap::new();
    for (part, entities) in parts.iter().zip(found) {
        if !entities.is_empty() && !owner_app_ready {
            let mut app = AppId::new(OWNER_APP_ID);
            app.handle = doc.allocate_handle();
            owner_app_ready = doc.app_ids.add(app).is_ok();
        }
        for handle in &entities {
            if let Some(entity) = doc.get_entity_mut(*handle) {
                if let Some(layer) = &part.layer {
                    layer.clone_into(&mut entity.common_mut().layer);
                }
                if owner_app_ready {
                    let mut record = ExtendedDataRecord::new(OWNER_APP_ID);
                    record.add_value(XDataValue::String(part.part.clone()));
                    entity.common_mut().extended_data.upsert_record(record);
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
