use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::sheet::ops::{Act, Item, LayerVerb, Replacement, SheetOp};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
pub struct Name(String);

impl Name {
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self(name.chars().map(folded).collect())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn folded(letter: char) -> char {
    let mut upper = letter.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(one), None) if letter.is_ascii() || !one.is_ascii() => one,
        _ => letter,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(tag = "table", content = "id", rename_all = "snake_case")]
pub enum Key {
    Entity(u64),
    Layer(Name),
    Linetype(Name),
    Block(Name),
    Object(u64),
    CurrentLayer,
}

impl Key {
    #[must_use]
    pub fn entity(handle: &str) -> Option<Self> {
        u64::from_str_radix(handle.trim(), 16)
            .ok()
            .map(Self::Entity)
    }

    #[must_use]
    pub fn layer(name: &str) -> Self {
        Self::Layer(Name::new(name))
    }

    #[must_use]
    pub fn linetype(name: &str) -> Self {
        Self::Linetype(Name::new(name))
    }

    #[must_use]
    pub fn block(name: &str) -> Self {
        Self::Block(Name::new(name))
    }
}

pub(super) fn named(ops: &[SheetOp]) -> BTreeSet<Key> {
    let made: BTreeSet<&str> = ops
        .iter()
        .flat_map(|op| made(&op.act))
        .map(String::as_str)
        .collect();
    let mut keys: BTreeSet<Key> = ops
        .iter()
        .flat_map(|op| op.handles.iter().chain(edges(&op.act)))
        .filter(|handle| !made.contains(handle.as_str()))
        .filter_map(|handle| Key::entity(handle))
        .collect();
    for op in ops {
        styles(&op.act, &mut keys);
    }
    keys
}

fn made(act: &Act) -> &[String] {
    match act {
        Act::Copy(copy) => &copy.new_handles,
        Act::Create(create) => &create.new_handles,
        Act::Replace(
            Replacement::Trim { new_handles, .. }
            | Replacement::Offset { new_handles, .. }
            | Replacement::Fillet { new_handles, .. }
            | Replacement::Chamfer { new_handles, .. },
        ) => new_handles,
        Act::Replace(
            Replacement::Geometry { .. }
            | Replacement::Extend { .. }
            | Replacement::RoundVertex { .. }
            | Replacement::BevelVertex { .. }
            | Replacement::SetDim(_)
            | Replacement::SetNote(_),
        )
        | Act::Move(_)
        | Act::Delete(_)
        | Act::Rotate(_)
        | Act::Scale(_)
        | Act::Mirror(_)
        | Act::SetProps(_)
        | Act::Group(_)
        | Act::Layer(_)
        | Act::Xref(_)
        | Act::Att(_) => &[],
    }
}

fn edges(act: &Act) -> &[String] {
    match act {
        Act::Replace(Replacement::Trim { edges, .. }) => edges,
        Act::Replace(Replacement::Extend { bounds, .. }) => bounds,
        _ => &[],
    }
}

fn styles(act: &Act, keys: &mut BTreeSet<Key>) {
    match act {
        Act::SetProps(props) => {
            keys.extend(props.layer.as_deref().map(Key::layer));
            keys.extend(props.linetype.as_deref().map(Key::linetype));
        }
        Act::Create(create) => looks(&create.items, keys),
        Act::Replace(Replacement::Geometry { items }) => looks(items, keys),
        Act::Layer(layer) => {
            keys.insert(Key::layer(layer.name.trim()));
            keys.extend(layer.new_name.as_deref().map(str::trim).map(Key::layer));
            keys.extend(layer.linetype.as_deref().map(Key::linetype));
            if matches!(layer.action, LayerVerb::Current | LayerVerb::Freeze) {
                keys.insert(Key::CurrentLayer);
            }
        }
        Act::Xref(xref) => {
            keys.insert(Key::block(&xref.name));
        }
        Act::Move(_)
        | Act::Copy(_)
        | Act::Delete(_)
        | Act::Rotate(_)
        | Act::Scale(_)
        | Act::Mirror(_)
        | Act::Group(_)
        | Act::Replace(_)
        | Act::Att(_) => {}
    }
}

fn looks(items: &[Item], keys: &mut BTreeSet<Key>) {
    for look in items.iter().map(Item::look) {
        keys.insert(Key::layer(&look.layer));
        keys.extend(look.linetype.as_deref().map(Key::linetype));
    }
}

#[cfg(test)]
#[path = "key.test.rs"]
mod tests;
