mod links;
mod reach;
mod seat;
mod state;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::OnceLock;

use acadrust::{CadDocument, EntityType, Handle};
use arc_geom::sheet::ops::Dropped;
use arc_geom::sheet::{CannotSave, Change, Draft, Drawing, Edit, Entry, Key, Name};

pub use state::State;

use super::sheet::{Form, Sheet};
use crate::change::ops::{ran, saved};
use links::Index;
use state::{alike, record_of};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Scope {
    Fresh,
    Line(Handle),
    Whole,
}

#[derive(Clone)]
pub struct LiveSheet {
    sheet: Sheet,
    index: OnceLock<Index>,
    settled: BTreeSet<u64>,
    scope: Scope,
    checked: OnceLock<(Handle, Change<State>)>,
}

impl fmt::Debug for LiveSheet {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("LiveSheet")
            .field("form", &self.sheet.form())
            .field("entities", &self.sheet.doc.entity_count())
            .field("next_handle", &self.sheet.doc.next_handle())
            .finish()
    }
}

impl LiveSheet {
    pub fn open(bytes: Vec<u8>, ext: &str) -> Result<Self, String> {
        let form = Form::of(&format!("drawing.{ext}"))
            .ok_or_else(|| format!("a .{ext} file is no DXF or DWG drawing"))?;
        Ok(Self {
            sheet: Sheet::read(bytes, form)?,
            index: OnceLock::new(),
            settled: BTreeSet::new(),
            scope: Scope::Fresh,
            checked: OnceLock::new(),
        })
    }

    fn checked_line(&self, next: &Sheet, change: &Change<State>) -> Option<Handle> {
        if self.scope == Scope::Whole || self.sheet.form() != Form::Dxf || self.sheet.unread() != 0
        {
            return None;
        }
        let Change {
            key: Key::Entity(id),
            before: Some(State::Entity(_)),
            after: Some(State::Entity(_)),
        } = change
        else {
            return None;
        };
        let handle = Handle::new(*id);
        let EntityType::Line(first) = self.sheet.before().get_entity(handle)? else {
            return None;
        };
        let EntityType::Line(old) = self.sheet.doc.get_entity(handle)? else {
            return None;
        };
        let EntityType::Line(new) = next.doc.get_entity(handle)? else {
            return None;
        };
        let links = self.index.get_or_init(|| Index::of(&self.sheet.doc));
        if !coordinates_only(first, old)
            || !coordinates_only(first, new)
            || !first.common.reactors.is_empty()
            || links.get(handle) != links::Links::default()
            || !self.sheet.doc.block_records.iter().any(|record| {
                record.handle == first.common.owner_handle && record.entity_handles.len() > 1
            })
        {
            return None;
        }
        let Scope::Line(previous) = self.scope else {
            return Some(handle);
        };
        let mut trial = self.sheet.single_line(previous, handle)?;
        let EntityType::Line(line) = trial.doc.get_entity_mut(handle)? else {
            return None;
        };
        if line != first || trial.unread != 0 {
            return None;
        }
        line.clone_from(new);
        saved(&trial, Form::Dxf).ok()?;
        Some(handle)
    }

    pub fn save(&mut self) -> Result<Vec<u8>, String> {
        let saved = saved(&self.sheet, self.sheet.form())?;
        if self.sheet.doc.next_handle() < saved.next {
            self.scope = Scope::Whole;
            self.checked.take();
        }
        raise(&mut self.sheet.doc, Some(saved.next));
        Ok(saved.bytes)
    }
}

fn coordinates_only(first: &acadrust::entities::Line, line: &acadrust::entities::Line) -> bool {
    let mut original = line.clone();
    original.start.x = first.start.x;
    original.start.y = first.start.y;
    original.end.x = first.end.x;
    original.end.y = first.end.y;
    original == *first
        && [line.start.x, line.start.y, line.end.x, line.end.y]
            .into_iter()
            .all(f64::is_finite)
}

impl Drawing for LiveSheet {
    type State = State;

    fn draft(&self, edit: &Edit) -> Draft<State> {
        let was = &self.sheet.doc;
        let mut doc = was.clone();
        let first = was.next_handle().max(was.header.handle_seed);
        let mut reads = BTreeSet::new();
        let done = ran(
            &mut doc,
            edit.view.as_deref(),
            &edit.ops,
            |doc, op, names| {
                reach::reads(doc, op, names, &mut reads);
            },
        );
        let done = match done {
            Ok(done) => done,
            Err(reason) => {
                let dropped = edit.ops.iter().map(|op| Dropped {
                    op: op.id.clone(),
                    reason: reason.clone(),
                    target: op.handles.first().cloned().unwrap_or_default(),
                });
                return Draft {
                    after: BTreeMap::new(),
                    reads,
                    dropped: dropped.collect(),
                    handle_map: BTreeMap::new(),
                    next_handle: None,
                };
            }
        };
        let index = Index::of(&doc);
        let after: BTreeMap<Key, Option<State>> = reach::changed(was, &doc)
            .into_iter()
            .map(|key| {
                let state = State::of(&doc, &index, &key);
                (key, state)
            })
            .collect();
        for state in after.values().flatten() {
            reads.extend(state.needs(&doc));
        }
        reads.retain(|key| !matches!(key, Key::Entity(own) | Key::Object(own) if *own >= first));
        Draft {
            after,
            reads,
            dropped: done.dropped,
            handle_map: done.handle_map,
            next_handle: (doc.next_handle() > first).then(|| doc.next_handle()),
        }
    }

    fn state(&self, key: &Key) -> Option<State> {
        let doc = &self.sheet.doc;
        State::of(doc, self.index.get_or_init(|| Index::of(doc)), key)
    }

    fn apply(&mut self, changes: &[Change<State>], next_handle: Option<u64>) {
        self.index.take();
        self.scope = match (self.checked.take(), changes, next_handle) {
            (Some((id, checked)), [change], None) if checked == *change => Scope::Line(id),
            _ => Scope::Whole,
        };
        let doc = &mut self.sheet.doc;
        let steps = changes.iter().map(|own| Step {
            key: &own.key,
            to: own.after.as_ref(),
        });
        settle(doc, &steps.collect::<Vec<_>>());
        raise(doc, next_handle);
    }

    fn keeps(&self, changes: &[Change<State>], next_handle: Option<u64>) -> Result<(), CannotSave> {
        let lost = changes
            .iter()
            .filter(|own| own.after.is_none())
            .filter_map(|own| Some((&own.key, own.before.as_ref()?)))
            .find(|(_, before)| !before.lasts());
        if let Some((key, _)) = lost {
            return Err(CannotSave(format!(
                "{} holds data that could not be brought back after a delete",
                shown(key)
            )));
        }
        let mut next = self.clone();
        next.apply(changes, next_handle);
        reach::whole(&next.sheet.doc, changes).map_err(CannotSave)?;
        let single = match changes {
            [change] if next_handle.is_none() => self
                .checked_line(&next.sheet, change)
                .map(|id| (id, change)),
            _ => None,
        };
        if !matches!(self.scope, Scope::Line(_)) || single.is_none() {
            saved(&next.sheet, next.sheet.form()).map_err(CannotSave)?;
        }
        if let Some((id, change)) = single {
            self.checked.get_or_init(|| (id, change.clone()));
        }
        Ok(())
    }

    fn differs(&self, changes: &[Change<State>]) -> Option<Key> {
        let doc = &self.sheet.doc;
        let mut near = Vec::new();
        for change in changes {
            let (own, held) = (self.state(&change.key), change.before.as_ref());
            match (&own, held) {
                (None, None) => {}
                (Some(own), Some(held)) if alike(own, held) => {}
                (Some(State::Current(_)), _) | (None, Some(_)) | (Some(_), None) => {
                    return Some(change.key.clone());
                }
                (Some(_), Some(held)) => near.push(Step {
                    key: &change.key,
                    to: Some(held),
                }),
            }
        }
        let first = near.first()?.key;
        let mut other = doc.clone();
        settle(&mut other, &near);
        match self.sheet.strays(&other) {
            Ok(false) => None,
            Ok(true) | Err(_) => Some(first.clone()),
        }
    }

    fn recall(&mut self, entry: &Entry<State>) {
        self.index.take();
        self.scope = Scope::Whole;
        self.checked.take();
        let doc = &mut self.sheet.doc;
        let gone = entry.changes.iter().filter(|own| own.after.is_none());
        let seats = gone.filter_map(|own| match (&own.key, &own.before) {
            (Key::Entity(handle), Some(State::Entity(drawn))) => {
                Some(drawn.seat(Handle::new(*handle)))
            }
            _ => None,
        });
        seat::seated(doc, &seats.collect::<Vec<_>>());
        links::recalled(doc, &entry.changes, &mut self.settled);
        raise(doc, entry.next_handle);
    }
}

fn shown(key: &Key) -> String {
    match key {
        Key::Entity(handle) | Key::Object(handle) => format!("{handle:X}"),
        Key::Layer(name) => format!("layer {}", name.as_str()),
        Key::Linetype(name) => format!("linetype {}", name.as_str()),
        Key::Block(name) => format!("block {}", name.as_str()),
        Key::CurrentLayer => "the current layer".to_owned(),
    }
}

fn raise(doc: &mut CadDocument, next_handle: Option<u64>) {
    if let Some(next) = next_handle
        && doc.next_handle() < next
    {
        doc.header.handle_seed = doc.header.handle_seed.max(next.saturating_sub(1));
        doc.allocate_handle();
    }
}

struct Step<'s> {
    key: &'s Key,
    to: Option<&'s State>,
}

fn settle(doc: &mut CadDocument, steps: &[Step<'_>]) {
    for Step { key, to } in steps {
        match (key, to) {
            (Key::Entity(handle), None) => {
                doc.remove_entity_arc(Handle::new(*handle));
            }
            (Key::Layer(_), Some(State::Layer(layer))) => state::set_layer(doc, layer),
            (Key::Linetype(_), Some(State::Linetype(line))) => {
                doc.line_types.add_or_replace((**line).clone());
            }
            (_, Some(State::Block(block))) => state::set_block(doc, block),
            (Key::Object(handle), Some(State::Object(held))) => {
                doc.objects.insert(Handle::new(*handle), held.object());
            }
            _ => {}
        }
    }
    let mut seats = Vec::new();
    for Step { key, to } in steps {
        match (key, to) {
            (Key::Entity(handle), Some(State::Entity(drawn))) => {
                let handle = Handle::new(*handle);
                if state::set_entity(doc, handle, drawn) {
                    seats.push(drawn.seat(handle));
                }
            }
            (Key::Layer(name), None) => {
                if let Some(name) = named(doc.layers.names(), name) {
                    doc.layers.remove(&name);
                }
            }
            (Key::Linetype(name), None) => {
                if let Some(name) = named(doc.line_types.names(), name) {
                    doc.line_types.remove(&name);
                }
            }
            (Key::Block(_) | Key::Object(_), None) => {
                if let Some(record) = record_of(doc, key).cloned() {
                    doc.block_records.remove(&record.name);
                    for handle in [record.block_entity_handle, record.block_end_handle] {
                        doc.remove_entity_arc(handle);
                    }
                } else if let Key::Object(handle) = key {
                    doc.objects.remove(&Handle::new(*handle));
                }
            }
            _ => {}
        }
    }
    seat::seated(doc, &seats);
    for Step { key, to } in steps {
        if let (Key::CurrentLayer, Some(State::Current(name))) = (key, to) {
            state::set_current(doc, name);
        }
    }
}

fn named<'n>(mut names: impl Iterator<Item = &'n str>, wanted: &Name) -> Option<String> {
    names
        .find(|name| Name::new(name) == *wanted)
        .map(str::to_owned)
}

#[cfg(test)]
#[path = "live.test.rs"]
mod tests;
