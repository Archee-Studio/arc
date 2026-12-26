use acadrust::entities::{EntityCommon, EntityType};
use acadrust::objects::ObjectType;
use acadrust::tables::{BlockRecord, Layer, LineType};
use acadrust::types::DxfVersion;
use acadrust::{CadDocument, Handle};
use arc_geom::sheet::{Key, Name};
use serde::{Deserialize, Serialize};

use super::links::{Index, Links};
use super::seat::{self, Seat};

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Entity(Box<Drawn>),
    Layer(Box<Layer>),
    Linetype(Box<LineType>),
    Block(Box<Definition>),
    Object(Box<Held>),
    Current(String),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Drawn {
    entity: EntityType,
    picture: Option<Handle>,
    after: Vec<Handle>,
    links: Links,
    lacks: Vec<Key>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Definition {
    record: BlockRecord,
    head: Option<EntityType>,
    tail: Option<EntityType>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Held {
    object: ObjectType,
    raw: Option<Raw>,
    links: Links,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
struct Raw {
    dxf: Option<Vec<(i32, String)>>,
    dwg: Option<Vec<u8>>,
    version: Option<DxfVersion>,
}

impl Drawn {
    pub(super) fn seat(&self, handle: Handle) -> Seat {
        Seat {
            handle,
            owner: self.entity.common().owner_handle,
            after: self.after.clone(),
        }
    }

    pub(super) const fn entity(&self) -> &EntityType {
        &self.entity
    }

    pub(super) const fn links(&self) -> &Links {
        &self.links
    }

    pub(super) fn lacks(&self, key: &Key) -> bool {
        self.lacks.contains(key)
    }
}

impl Held {
    fn of(object: &ObjectType, links: Links) -> Self {
        let mut object = object.clone();
        let raw = if let ObjectType::Unknown {
            raw_dxf_codes,
            raw_dwg_data,
            raw_dwg_version,
            ..
        } = &mut object
        {
            Some(Raw {
                dxf: raw_dxf_codes.take(),
                dwg: raw_dwg_data.take(),
                version: raw_dwg_version.take(),
            })
        } else {
            None
        };
        Self { object, raw, links }
    }

    pub(super) const fn links(&self) -> &Links {
        &self.links
    }

    pub(super) fn object(&self) -> ObjectType {
        let mut out = self.object.clone();
        if let (
            ObjectType::Unknown {
                raw_dxf_codes,
                raw_dwg_data,
                raw_dwg_version,
                ..
            },
            Some(raw),
        ) = (&mut out, &self.raw)
        {
            raw_dxf_codes.clone_from(&raw.dxf);
            raw_dwg_data.clone_from(&raw.dwg);
            *raw_dwg_version = raw.version;
        }
        out
    }
}

impl State {
    pub(super) fn of(doc: &CadDocument, index: &Index, key: &Key) -> Option<Self> {
        match key {
            Key::Entity(handle) => entity_of(doc, index, Handle::new(*handle)),
            Key::Layer(name) => doc
                .layers
                .iter()
                .find(|own| Name::new(&own.name) == *name)
                .map(|own| Self::Layer(Box::new(own.clone()))),
            Key::Linetype(name) => doc
                .line_types
                .iter()
                .find(|own| Name::new(&own.name) == *name)
                .map(|own| Self::Linetype(Box::new(own.clone()))),
            Key::Block(_) => block_of(doc, key),
            Key::Object(handle) => block_of(doc, key).or_else(|| {
                let object = doc.objects.get(&Handle::new(*handle))?;
                Some(Self::Object(Box::new(Held::of(
                    object,
                    index.get(Handle::new(*handle)),
                ))))
            }),
            Key::CurrentLayer => Some(Self::Current(doc.header.current_layer_name.clone())),
        }
    }

    pub(super) fn needs(&self, doc: &CadDocument) -> Vec<Key> {
        match self {
            Self::Entity(drawn) => {
                let mut out = worn(&drawn.entity);
                out.extend(drawn.picture.map(|own| Key::Object(own.value())));
                if let EntityType::Insert(own) = &drawn.entity
                    && drawn.picture.is_none()
                {
                    out.push(Key::block(&own.block_name));
                }
                let owner = drawn.entity.common().owner_handle;
                let owner = doc.block_records.iter().find(|own| own.handle == owner);
                out.extend(owner.map(block_key));
                out
            }
            Self::Layer(layer) => line_key(&layer.line_type).into_iter().collect(),
            Self::Current(name) => vec![Key::layer(name)],
            Self::Linetype(_) | Self::Block(_) | Self::Object(_) => Vec::new(),
        }
    }

    pub(super) fn lasts(&self) -> bool {
        let back = serde_json::to_vec(self)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok());
        back.is_some_and(|back| alike(self, &back))
    }
}

pub(super) fn worn(entity: &EntityType) -> Vec<Key> {
    let mut out = Vec::new();
    let mut wear = |common: &EntityCommon| {
        out.push(Key::layer(&common.layer));
        out.extend(line_key(&common.linetype));
    };
    wear(entity.common());
    if let EntityType::Insert(own) = entity {
        own.attributes.iter().for_each(|held| wear(&held.common));
    }
    out
}

fn line_key(name: &str) -> Option<Key> {
    let plain = name.is_empty()
        || ["ByLayer", "ByBlock", "Continuous"]
            .iter()
            .any(|kept| kept.eq_ignore_ascii_case(name));
    (!plain).then(|| Key::linetype(name))
}

pub(super) fn block_key(record: &BlockRecord) -> Key {
    let space = record.is_model_space() || record.is_paper_space();
    if record.name.starts_with('*') && !space {
        Key::Object(record.handle.value())
    } else {
        Key::block(&record.name)
    }
}

pub(super) fn record_of<'d>(doc: &'d CadDocument, key: &Key) -> Option<&'d BlockRecord> {
    doc.block_records.iter().find(|own| match key {
        Key::Object(handle) => own.handle.value() == *handle,
        Key::Block(name) => Name::new(&own.name) == *name,
        _ => false,
    })
}

pub(super) fn holds(doc: &CadDocument, key: &Key) -> bool {
    let named = |own: &str, name: &Name| Name::new(own) == *name;
    match key {
        Key::Entity(handle) => doc.get_entity(Handle::new(*handle)).is_some(),
        Key::Layer(name) => doc.layers.names().any(|own| named(own, name)),
        Key::Linetype(name) => doc.line_types.names().any(|own| named(own, name)),
        Key::Block(_) => record_of(doc, key).is_some(),
        Key::Object(handle) => {
            record_of(doc, key).is_some() || doc.objects.contains_key(&Handle::new(*handle))
        }
        Key::CurrentLayer => true,
    }
}

fn block_of(doc: &CadDocument, key: &Key) -> Option<State> {
    let mut record = record_of(doc, key)?.clone();
    record.entity_handles.clear();
    let held = |handle: Handle| doc.get_entity(handle).cloned();
    Some(State::Block(Box::new(Definition {
        head: held(record.block_entity_handle),
        tail: held(record.block_end_handle),
        record,
    })))
}

fn block_name(entity: &mut EntityType) -> Option<&mut String> {
    match entity {
        EntityType::Insert(own) => Some(&mut own.block_name),
        EntityType::Table(own) => Some(&mut own.block_name),
        EntityType::Dimension(own) => Some(&mut own.base_mut().block_name),
        _ => None,
    }
}

fn entity_of(doc: &CadDocument, index: &Index, handle: Handle) -> Option<State> {
    let mut entity = doc.get_entity(handle)?.clone();
    let mut picture = None;
    if let Some(name) = block_name(&mut entity)
        && let Some(record) = doc.block_records.get(name)
        && matches!(block_key(record), Key::Object(_))
    {
        picture = Some(record.handle);
        name.clear();
    }
    let after = seat::before(doc, entity.common().owner_handle, handle);
    let lacks = worn(&entity)
        .into_iter()
        .filter(|key| !holds(doc, key))
        .collect();
    Some(State::Entity(Box::new(Drawn {
        entity,
        picture,
        after,
        links: index.get(handle),
        lacks,
    })))
}

fn plain_common(common: &mut EntityCommon) {
    common.layer_handle = None;
    common.linetype_handle = None;
    common.graphic_data = None;
    common.has_ds_data = false;
    common.raw_record = None;
    common.reactors.clear();
    common.extended_data.raw_dwg_eed.clear();
}

fn plain(entity: &EntityType) -> EntityType {
    let mut out = entity.clone();
    plain_common(out.common_mut());
    if let EntityType::Hatch(own) = &mut out {
        own.is_associative = false;
        for path in &mut own.paths {
            path.boundary_handles.clear();
        }
    }
    if let EntityType::Insert(own) = &mut out {
        for held in &mut own.attributes {
            plain_common(&mut held.common);
        }
    }
    out
}

pub(super) fn alike(a: &State, b: &State) -> bool {
    match (a, b) {
        (State::Entity(a), State::Entity(b)) => {
            a.picture == b.picture && (a.entity == b.entity || plain(&a.entity) == plain(&b.entity))
        }
        (State::Block(a), State::Block(b)) => {
            let ends = |a: &Option<EntityType>, b: &Option<EntityType>| match (a, b) {
                (Some(a), Some(b)) => a.common().handle == b.common().handle,
                (a, b) => a.is_none() == b.is_none(),
            };
            let mut record = b.record.clone();
            record.insert_handles.clone_from(&a.record.insert_handles);
            if a.record.name.starts_with('*') {
                record.name.clone_from(&a.record.name);
            }
            a.record == record && ends(&a.head, &b.head) && ends(&a.tail, &b.tail)
        }
        (State::Object(a), State::Object(b)) => a.object == b.object && a.raw == b.raw,
        (a, b) => a == b,
    }
}

const fn sealed(entity: &EntityType) -> bool {
    matches!(
        entity,
        EntityType::Unknown(_)
            | EntityType::Extended(_)
            | EntityType::Ole2Frame(_)
            | EntityType::Solid3D(_)
            | EntityType::Region(_)
            | EntityType::Body(_)
            | EntityType::Surface(_)
    )
}

pub(super) fn set_entity(doc: &mut CadDocument, handle: Handle, drawn: &Drawn) -> bool {
    let mut entity = drawn.entity.clone();
    let picture = drawn
        .picture
        .and_then(|own| doc.block_records.iter().find(|held| held.handle == own))
        .map(|record| record.name.clone());
    if let (Some(name), Some(picture)) = (block_name(&mut entity), picture) {
        *name = picture;
    }
    let Some(held) = doc.get_entity_mut(handle) else {
        doc.restore_entity_arc(std::sync::Arc::new(entity));
        return true;
    };
    let was = held.common();
    let (graphic, stored) = (was.graphic_data.clone(), was.has_ds_data);
    if sealed(held) {
        *held.common_mut() = entity.common().clone();
    } else {
        *held = entity;
    }
    let common = held.common_mut();
    common.graphic_data = graphic;
    common.has_ds_data = stored;
    false
}

pub(super) fn set_layer(doc: &mut CadDocument, layer: &Layer) {
    if !doc.layers.contains(&layer.name) {
        let old = doc
            .layers
            .iter()
            .find(|own| own.handle == layer.handle)
            .map(|own| own.name.clone());
        let moved = old.is_some_and(|old| doc.layers.rename(&old, layer.name.clone()).is_ok());
        if !moved {
            doc.layers.add_or_replace(layer.clone());
            return;
        }
    }
    if let Some(own) = doc.layers.get_mut(&layer.name) {
        own.clone_from(layer);
    }
}

pub(super) fn set_current(doc: &mut CadDocument, name: &str) {
    name.clone_into(&mut doc.header.current_layer_name);
    if let Some(handle) = doc.layers.get(name).map(|own| own.handle) {
        doc.header.current_layer_handle = handle;
    }
}

pub(super) fn set_block(doc: &mut CadDocument, block: &Definition) {
    let mut record = block.record.clone();
    let held = doc
        .block_records
        .iter()
        .find(|own| own.handle == record.handle);
    if let Some(held) = held {
        let name = held.name.clone();
        record.entity_handles.clone_from(&held.entity_handles);
        record.insert_handles.clone_from(&held.insert_handles);
        if name.starts_with('*') {
            record.name.clone_from(&name);
        }
        if let Some(own) = doc.block_records.get_mut(&name) {
            *own = record;
        }
        return;
    }
    if doc.block_records.contains(&record.name)
        && let Some(name) = spare(doc, &record.name)
    {
        record.name = name;
    }
    for end in [&block.head, &block.tail].into_iter().flatten() {
        let mut end = end.clone();
        if let EntityType::Block(own) = &mut end {
            own.name.clone_from(&record.name);
        }
        doc.restore_entity_arc(std::sync::Arc::new(end));
    }
    doc.block_records.add_or_replace(record);
}

fn spare(doc: &CadDocument, name: &str) -> Option<String> {
    let stem = name.trim_end_matches(|letter: char| letter.is_ascii_digit());
    (1..100_000_u32)
        .map(|at| format!("{stem}{at}"))
        .find(|name| !doc.block_records.contains(name))
}
