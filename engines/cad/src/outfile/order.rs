use acadrust::objects::{ObjectType, SortEntitiesTable};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::{CadDocument, EntityType, Handle};

use crate::flat::Path2;
use crate::paper::Item;

const FINISH_SIGN: &str = "ARC_FINISH";
const DIMASZ_CODE: i16 = 41;

fn draw_tier(entity: &EntityType) -> u8 {
    match entity {
        EntityType::Hatch(_) => 0,
        EntityType::Wipeout(_) => 1,
        EntityType::Dimension(_) | EntityType::Text(_) | EntityType::MText(_) => 3,
        _ => 2,
    }
}

pub(super) fn apply_draw_order(doc: &mut CadDocument) {
    let Some((ms_handle, original)) = doc
        .block_records
        .get("*Model_Space")
        .map(|br| (br.handle, br.entity_handles.clone()))
    else {
        return;
    };
    if original.is_empty() {
        return;
    }
    let mut ranked: Vec<(Handle, u8)> = original
        .into_iter()
        .map(|handle| {
            let tier = doc.get_entity(handle).map_or(2, draw_tier);
            (handle, tier)
        })
        .collect();
    let has_mask = ranked.iter().any(|(_, tier)| *tier == 1);
    let has_hatch = ranked.iter().any(|(_, tier)| *tier == 0);
    ranked.sort_by_key(|(_, tier)| *tier);
    let ordered: Vec<Handle> = ranked.into_iter().map(|(handle, _)| handle).collect();
    if let Some(br) = doc.block_records.get_mut("*Model_Space") {
        br.entity_handles.clone_from(&ordered);
    }
    if !(has_mask || has_hatch) {
        return;
    }
    let dict_handle = doc.ensure_extension_dictionary(ms_handle);
    let table_handle = doc.allocate_handle();
    let mut table = SortEntitiesTable::for_block(ms_handle);
    table.handle = table_handle;
    table.owner_handle = dict_handle;
    for entity_handle in ordered {
        let sort_handle = doc.allocate_handle();
        table.add_entry(entity_handle, sort_handle);
    }
    doc.objects
        .insert(table_handle, ObjectType::SortEntitiesTable(table));
    if let Some(ObjectType::Dictionary(dict)) = doc.objects.get_mut(&dict_handle) {
        dict.add_entry(SortEntitiesTable::DICTIONARY_KEY.to_owned(), table_handle);
    }
}

pub(super) fn leader_arrow_xdata(arrow_paper: f64) -> ExtendedDataRecord {
    let mut record = ExtendedDataRecord::new("ACAD");
    record.values.push(XDataValue::String("DSTYLE".to_owned()));
    record
        .values
        .push(XDataValue::ControlString("{".to_owned()));
    record.values.push(XDataValue::Integer16(DIMASZ_CODE));
    record.values.push(XDataValue::Real(arrow_paper));
    record
        .values
        .push(XDataValue::ControlString("}".to_owned()));
    record
}

pub(super) fn skip_redundant_parens(items: &[Item]) -> Vec<bool> {
    let mut skip = vec![false; items.len()];
    let finishes: Vec<_> = items
        .iter()
        .filter_map(|item| match item {
            Item::Sign(sign) if sign.name == FINISH_SIGN => Some(sign.at),
            _ => None,
        })
        .collect();
    if finishes.is_empty() {
        return skip;
    }
    for origin in finishes {
        let y_lo = origin.y - 2.0;
        let y_hi = origin.y + 15.0;
        let open = items.iter().enumerate().find_map(|(idx, item)| match item {
            Item::Words(w)
                if w.text == "("
                    && w.at.y >= y_lo
                    && w.at.y <= y_hi
                    && w.at.x >= origin.x
                    && w.at.x <= origin.x + 80.0 =>
            {
                Some((idx, w.at))
            }
            _ => None,
        });
        let Some((oi, op)) = open else {
            continue;
        };
        let close = items.iter().enumerate().find_map(|(idx, item)| match item {
            Item::Words(w)
                if w.text == ")"
                    && (w.at.y - op.y).abs() <= 3.0
                    && w.at.x > op.x
                    && w.at.x <= op.x + 40.0 =>
            {
                Some((idx, w.at))
            }
            _ => None,
        });
        let Some((ci, cp)) = close else {
            continue;
        };
        let has_mark = items.iter().any(|item| {
            let Item::Stroke(stroke) = item else {
                return false;
            };
            let Path2::Line(a, b) = stroke.path else {
                return false;
            };
            a.x > op.x
                && a.x < cp.x
                && b.x > op.x
                && b.x < cp.x
                && a.y >= y_lo
                && a.y <= y_hi
                && b.y >= y_lo
                && b.y <= y_hi
        });
        if !has_mark {
            if let Some(slot) = skip.get_mut(oi) {
                *slot = true;
            }
            if let Some(slot) = skip.get_mut(ci) {
                *slot = true;
            }
        }
    }
    skip
}

#[cfg(test)]
#[path = "order.test.rs"]
mod tests;
