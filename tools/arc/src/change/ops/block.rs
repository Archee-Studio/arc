use std::collections::BTreeMap;

use acadrust::entities::EntityType;
use acadrust::{CadDocument, Handle};
use arc_geom::sheet::ops::{AttValue, SheetOp, XrefAction, XrefVerb};

use super::super::act::delete;
use super::super::find::Target;
use super::Done;
use super::Use;
use super::hex;
use super::open;
use super::targets;

pub(super) fn xref(doc: &mut CadDocument, action: &XrefAction) -> Done<()> {
    match action.action {
        XrefVerb::List => Ok(()),
        XrefVerb::Attach => Err("attach a reference by uploading its drawing".to_owned()),
        XrefVerb::Detach => {
            let record = doc
                .block_records
                .get(&action.name)
                .filter(|record| record.flags.is_xref || record.flags.is_xref_overlay)
                .map(|record| record.name.clone())
                .ok_or_else(|| format!("{} is not an external reference", action.name))?;
            let placed: Vec<Handle> = doc
                .entities()
                .filter(|entity| {
                    matches!(entity, EntityType::Insert(own) if own.block_name.eq_ignore_ascii_case(&record))
                })
                .map(|entity| entity.common().handle)
                .collect();
            for handle in placed {
                delete(doc, &Target::Drawn(handle))?;
            }
            if let Some(gone) = doc.block_records.remove(&record) {
                let ends = [gone.block_entity_handle, gone.block_end_handle];
                for held in gone.entity_handles.into_iter().chain(ends) {
                    doc.remove_entity(held);
                }
            }
            Ok(())
        }
    }
}

pub(super) fn attributed(
    doc: &mut CadDocument,
    op: &SheetOp,
    names: &BTreeMap<String, String>,
    value: &AttValue,
) -> Done<()> {
    for handle in targets(doc, op, names, Use::Change)? {
        let Some(EntityType::Insert(insert)) = doc.get_entity(handle) else {
            return Err(format!("{} is not a block with fields", hex(handle)));
        };
        let at = insert
            .attributes
            .iter()
            .position(|field| field.tag.eq_ignore_ascii_case(&value.tag))
            .ok_or_else(|| format!("this block has no field {}", value.tag))?;
        let layer = insert
            .attributes
            .get(at)
            .map(|field| field.common.layer.clone())
            .unwrap_or_default();
        open(doc, &layer)?;
        if let Some(EntityType::Insert(insert)) = doc.get_entity_mut(handle)
            && let Some(field) = insert.attributes.get_mut(at)
        {
            field.value.clone_from(&value.value);
        }
    }
    Ok(())
}
