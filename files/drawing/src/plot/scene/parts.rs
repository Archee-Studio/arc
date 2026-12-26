use std::collections::{BTreeMap, HashMap};

use acadrust::objects::ObjectType;
use acadrust::xdata::XDataValue;
use acadrust::{CadDocument, EntityType, Handle};
use arc_geom::sheet::Label;

use super::Reader;
use super::mark::{all_finite, hex};

const MOST_PART_REFS: usize = 40_000;
pub(super) const TAG_APP: &str = "ARCHEE";

pub(super) struct Tag {
    pub(super) id: String,
    pub(super) item: Option<u32>,
    pub(super) role: String,
}

pub(super) fn tagged(entity: &EntityType) -> Option<Tag> {
    let record = entity.common().extended_data.get_record(TAG_APP)?;
    let mut fields: HashMap<&str, &str> = HashMap::new();
    for value in &record.values {
        if let XDataValue::String(text) = value
            && let Some((key, field)) = text.split_once('=')
            && key != "src"
            && key != "also"
        {
            fields.insert(key, field);
        }
    }
    let id = fields.get("id").filter(|id| !id.is_empty())?;
    let item = fields
        .get("item")
        .filter(|item| !item.is_empty() && item.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|item| item.parse().ok());
    Some(Tag {
        id: (*id).to_owned(),
        item,
        role: fields.get("role").copied().unwrap_or_default().to_owned(),
    })
}

fn tag(entity: &EntityType) -> Option<String> {
    tagged(entity).map(|tag| tag.id)
}

pub(super) fn part_map(ids: &[Vec<String>], reader: &mut Reader<'_>) -> Vec<(String, Vec<u32>)> {
    let mut out: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut kept = 0usize;
    for (index, names) in ids.iter().enumerate() {
        for name in names {
            if kept >= MOST_PART_REFS {
                reader.skip("part reference over the cap");
                continue;
            }
            out.entry(name.clone())
                .or_default()
                .push(u32::try_from(index).unwrap_or(u32::MAX));
            kept += 1;
        }
    }
    let mut out: Vec<(String, Vec<u32>)> = out.into_iter().collect();
    out.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    out
}

pub(super) fn entity_groups(
    parts: &[(String, Vec<u32>)],
    of_part: &[u32],
    drawn: usize,
) -> Vec<Option<u32>> {
    let mut out = vec![None; drawn];
    for ((_, entities), group) in parts.iter().zip(of_part) {
        for entity in entities {
            if let Some(slot) = usize::try_from(*entity)
                .ok()
                .and_then(|at| out.get_mut(at))
                .filter(|slot| slot.is_none())
            {
                *slot = Some(*group);
            }
        }
    }
    out
}

impl Reader<'_> {
    pub(super) fn part_ids(
        &self,
        entity: &EntityType,
        by_block: &mut HashMap<String, Vec<String>>,
    ) -> Vec<String> {
        if let Some(own) = tag(entity) {
            return vec![own];
        }
        let EntityType::Insert(insert) = entity else {
            return Vec::new();
        };
        by_block
            .entry(insert.block_name.clone())
            .or_insert_with(|| {
                let mut ids: Vec<String> = self
                    .doc
                    .block_records
                    .iter()
                    .find(|block| block.name.eq_ignore_ascii_case(&insert.block_name))
                    .map(|block| {
                        block
                            .entity_handles
                            .iter()
                            .filter_map(|handle| self.doc.get_entity(*handle).and_then(tag))
                            .collect()
                    })
                    .unwrap_or_default();
                ids.sort();
                ids.dedup();
                ids
            })
            .clone()
    }
}

pub(super) fn dashes(doc: &CadDocument) -> Vec<(String, Vec<f64>)> {
    let scale = doc.header.linetype_scale;
    let mut out: Vec<(String, Vec<f64>)> = doc
        .line_types
        .iter()
        .map(|line| {
            let parts = line.elements.iter().map(|part| part.length * scale);
            (line.name.to_uppercase(), parts.collect::<Vec<f64>>())
        })
        .filter(|(_, parts)| all_finite(parts) && parts.iter().any(|part| *part < 0.0))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn names(doc: &CadDocument) -> HashMap<Handle, &str> {
    let named = doc.objects.values().filter_map(|object| match object {
        ObjectType::Dictionary(names) => Some(names.entries.iter()),
        _ => None,
    });
    named
        .flatten()
        .filter(|(_, own)| matches!(doc.objects.get(own), Some(ObjectType::Group(_))))
        .map(|(name, own)| (*own, name.as_str()))
        .collect()
}

pub(super) fn bundles(doc: &CadDocument) -> (Vec<Vec<String>>, Vec<Label>) {
    let names = names(doc);
    let mut out: Vec<(Vec<String>, Label)> = doc
        .objects
        .values()
        .filter_map(|object| match object {
            ObjectType::Group(group) if group.selectable => Some(group),
            _ => None,
        })
        .filter(|group| !group.entities.is_empty())
        .map(|group| {
            let name = names.get(&group.handle).copied().unwrap_or(&group.name);
            let named = !group.unnamed && !name.starts_with('*');
            let label = Label {
                name: if named {
                    name.to_owned()
                } else {
                    String::new()
                },
                about: group.description.clone(),
            };
            let members = group.entities.iter().map(|handle| hex(*handle));
            (members.collect(), label)
        })
        .collect();
    out.sort();
    out.into_iter().unzip()
}
