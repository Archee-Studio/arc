use std::collections::{BTreeMap, BTreeSet};

use acadrust::entities::EntityType;
use acadrust::objects::ObjectType;
use acadrust::tables::BlockRecord;
use acadrust::{CadDocument, Handle};
use arc_geom::sheet::ops::{Act, SheetOp};
use arc_geom::sheet::{Change, Key};

use super::state::{State, block_key, holds, record_of, worn};
use crate::change::sizes::reshape;

pub(super) fn reads(
    doc: &CadDocument,
    op: &SheetOp,
    names: &BTreeMap<String, String>,
    out: &mut BTreeSet<Key>,
) {
    let real = |name: &String| {
        let real = names.get(name).unwrap_or(name);
        u64::from_str_radix(real, 16).ok()
    };
    let edges = match &op.act {
        Act::Replace(replacement) => reshape::edges(replacement),
        _ => &[],
    };
    out.extend(edges.iter().filter_map(real).map(Key::Entity));
    for handle in op.handles.iter().filter_map(real) {
        out.insert(Key::Entity(handle));
        let Some(entity) = doc.get_entity(Handle::new(handle)) else {
            continue;
        };
        out.extend(worn(entity));
        let block = match entity {
            EntityType::Insert(own) => own.block_name.as_str(),
            EntityType::Table(own) => own.block_name.as_str(),
            EntityType::Dimension(own) => own.base().block_name.as_str(),
            _ => continue,
        };
        out.extend(doc.block_records.get(block).map(block_key));
    }
}

pub(super) fn changed(was: &CadDocument, now: &CadDocument) -> BTreeSet<Key> {
    let mut out = BTreeSet::new();
    let entity = |own: &EntityType| own.common().handle;
    for own in now.entities() {
        let same = was
            .get_entity(entity(own))
            .is_some_and(|old| std::ptr::eq(old, own) || old == own);
        if !same {
            out.insert(Key::Entity(entity(own).value()));
        }
    }
    let gone = was.entities().map(entity);
    out.extend(
        gone.filter(|own| now.get_entity(*own).is_none())
            .map(|own| Key::Entity(own.value())),
    );
    for (a, b) in [(was, now), (now, was)] {
        let layers = a.layers.iter();
        out.extend(
            layers
                .filter(|own| b.layers.get(&own.name) != Some(own))
                .map(|own| Key::layer(&own.name)),
        );
        let lines = a.line_types.iter();
        out.extend(
            lines
                .filter(|own| b.line_types.get(&own.name) != Some(own))
                .map(|own| Key::linetype(&own.name)),
        );
        for own in a.block_records.iter() {
            let key = block_key(own);
            if !record_of(b, &key).is_some_and(|held| defined_alike(own, held)) {
                out.insert(key);
            }
        }
        out.extend(objects(a, b));
    }
    if was.header.current_layer_name != now.header.current_layer_name {
        out.insert(Key::CurrentLayer);
    }
    out
}

fn defined_alike(a: &BlockRecord, b: &BlockRecord) -> bool {
    let bare = |own: &BlockRecord| {
        let mut own = own.clone();
        own.entity_handles.clear();
        own.insert_handles.clear();
        own
    };
    bare(a) == bare(b)
}

fn objects<'d>(a: &'d CadDocument, b: &'d CadDocument) -> impl Iterator<Item = Key> + 'd {
    let differs = |(handle, own): &(&Handle, &ObjectType)| b.objects.get(*handle) != Some(*own);
    a.objects
        .iter()
        .filter(differs)
        .map(|(handle, _)| Key::Object(handle.value()))
}

pub(super) fn whole(doc: &CadDocument, changes: &[Change<State>]) -> Result<(), String> {
    for change in changes {
        let before: Vec<Key> = change
            .before
            .as_ref()
            .map_or_else(Vec::new, |own| own.needs(doc));
        let needs = change.after.iter().flat_map(|own| own.needs(doc));
        let lacks =
            |need: &Key| matches!(&change.after, Some(State::Entity(own)) if own.lacks(need));
        for need in needs.filter(|need| !before.contains(need) && !lacks(need)) {
            if !holds(doc, &need) {
                return Err(format!(
                    "{} needs {}, which the drawing no longer holds",
                    super::shown(&change.key),
                    super::shown(&need)
                ));
            }
        }
        if let Some(State::Entity(own)) = &change.after
            && !doc
                .block_records
                .iter()
                .any(|held| held.handle == own.seat(Handle::NULL).owner)
        {
            return Err(format!(
                "{} belongs to a block that the drawing no longer holds",
                super::shown(&change.key)
            ));
        }
    }
    let gone: BTreeSet<&Key> = changes
        .iter()
        .filter(|own| own.after.is_none() && !matches!(own.key, Key::Entity(_)))
        .map(|own| &own.key)
        .collect();
    if gone.is_empty() {
        return Ok(());
    }
    let layers = doc.layers.iter().flat_map(|own| {
        let state = State::Layer(Box::new(own.clone()));
        state.needs(doc).into_iter().map(|need| (own.handle, need))
    });
    let entities = doc.entities().flat_map(|own| {
        let handle = own.common().handle;
        let block = match own {
            EntityType::Insert(own) => Some(Key::block(&own.block_name)),
            EntityType::Table(own) => doc.block_records.get(&own.block_name).map(block_key),
            _ => None,
        };
        worn(own)
            .into_iter()
            .chain(block)
            .map(move |need| (handle, need))
    });
    match layers.chain(entities).find(|(_, need)| gone.contains(need)) {
        Some((handle, need)) => Err(format!(
            "{:X} still uses {}, which this would take away",
            handle.value(),
            super::shown(&need)
        )),
        None => Ok(()),
    }
}
