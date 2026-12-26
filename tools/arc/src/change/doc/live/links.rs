use std::collections::{BTreeMap, BTreeSet};

use acadrust::entities::{EntityType, Hatch};
use acadrust::objects::ObjectType;
use acadrust::{CadDocument, Handle};
use arc_geom::sheet::{Change, Key};
use serde::{Deserialize, Serialize};

use super::state::State;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub(super) struct Links {
    reactors: Vec<(Handle, usize)>,
    hatches: Vec<(Handle, Vec<Vec<Handle>>)>,
    sorted: Option<(Handle, Handle)>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Index(BTreeMap<Handle, Links>);

impl Index {
    pub(super) fn of(doc: &CadDocument) -> Self {
        let mut out: BTreeMap<Handle, Links> = BTreeMap::new();
        for entity in doc.entities() {
            let common = entity.common();
            for (at, reactor) in common.reactors.iter().enumerate() {
                let links = out.entry(*reactor).or_default();
                links.reactors.push((common.handle, at));
            }
            if let EntityType::Hatch(own) = entity
                && own.is_associative
            {
                let edges = edges(own);
                let sources: BTreeSet<Handle> = edges.iter().flatten().copied().collect();
                for source in sources {
                    let links = out.entry(source).or_default();
                    links.hatches.push((common.handle, edges.clone()));
                }
            }
        }
        for object in doc.objects.values() {
            if let ObjectType::SortEntitiesTable(own) = object {
                for entry in own.entries() {
                    let links = out.entry(entry.entity_handle).or_default();
                    links.sorted = Some((own.handle, entry.sort_handle));
                }
            }
        }
        Self(out)
    }

    pub(super) fn get(&self, handle: Handle) -> Links {
        self.0.get(&handle).cloned().unwrap_or_default()
    }
}

fn edges(hatch: &Hatch) -> Vec<Vec<Handle>> {
    let paths = hatch.paths.iter();
    paths.map(|path| path.boundary_handles.clone()).collect()
}

pub(super) fn recalled(
    doc: &mut CadDocument,
    changes: &[Change<State>],
    settled: &mut BTreeSet<u64>,
) {
    for change in changes {
        match (&change.key, &change.before, &change.after) {
            (Key::Entity(handle), _, Some(State::Entity(after))) => {
                if settled.insert(*handle) {
                    kept(doc, Handle::new(*handle), after.entity());
                }
            }
            (Key::Entity(handle), Some(State::Entity(before)), None) => {
                linked(doc, Handle::new(*handle), before.links(), settled);
            }
            (Key::Object(handle), Some(State::Object(before)), None) => {
                linked(doc, Handle::new(*handle), before.links(), settled);
            }
            _ => {}
        }
    }
}

fn kept(doc: &mut CadDocument, handle: Handle, after: &EntityType) {
    let Some(live) = doc.get_entity(handle) else {
        return;
    };
    let reactors = &after.common().reactors;
    if live.common().reactors != *reactors
        && let Some(live) = doc.get_entity_mut(handle)
    {
        live.common_mut().reactors.clone_from(reactors);
    }
    if let EntityType::Hatch(after) = after
        && after.is_associative
    {
        tied(doc, handle, &edges(after));
    }
}

fn tied(doc: &mut CadDocument, handle: Handle, wanted: &[Vec<Handle>]) {
    let loose = matches!(doc.get_entity(handle), Some(EntityType::Hatch(own))
        if own.paths.len() == wanted.len() && edges(own) != wanted);
    if loose && let Some(EntityType::Hatch(own)) = doc.get_entity_mut(handle) {
        own.is_associative = true;
        for (path, held) in own.paths.iter_mut().zip(wanted) {
            path.boundary_handles.clone_from(held);
        }
    }
}

fn linked(doc: &mut CadDocument, handle: Handle, links: &Links, settled: &BTreeSet<u64>) {
    let free = |own: Handle| !settled.contains(&own.value());
    for (entity, at) in links.reactors.iter().filter(|(own, _)| free(*own)) {
        let lost = doc
            .get_entity(*entity)
            .is_some_and(|own| !own.common().reactors.contains(&handle));
        if lost && let Some(own) = doc.get_entity_mut(*entity) {
            let reactors = &mut own.common_mut().reactors;
            reactors.insert((*at).min(reactors.len()), handle);
        }
    }
    for (hatch, wanted) in links.hatches.iter().filter(|(own, _)| free(*own)) {
        tied(doc, *hatch, wanted);
    }
    if let Some((table, sort)) = links.sorted
        && let Some(ObjectType::SortEntitiesTable(own)) = doc.objects.get_mut(&table)
        && !own.contains(handle)
    {
        own.add_entry(handle, sort);
        own.raw_dxf_codes = None;
    }
}
