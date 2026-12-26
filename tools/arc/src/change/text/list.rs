use std::collections::BTreeMap;

use acadrust::entities::EntityType;
use acadrust::{CadDocument, Handle, Vector3};
use arc_drawing::{Hold, Line};

use super::balloon::write;
use crate::change::sizes::size::drawn;
use crate::change::want::Done;

fn picture(
    doc: &CadDocument,
    table: &acadrust::entities::Table,
    (row, column): (usize, usize),
) -> Option<Handle> {
    let x: f64 = table.columns.iter().take(column).map(|own| own.width).sum();
    let y: f64 = table.rows.iter().take(row).map(|own| own.height).sum();
    let wide = table.columns.get(column)?.width;
    let high = table.rows.get(row)?.height;
    let record = table.block_record_handle?;
    let mut held = doc.entities().filter(|own| {
        let area = own.as_entity().bounding_box();
        let at = crate::change::give::spot(own).unwrap_or(area.min);
        let inside = at.x >= x - 1e-6 && at.x <= x + wide + 1e-6;
        own.common().owner_handle == record
            && drawn(own).is_some()
            && inside
            && at.y <= 1e-6 - y
            && at.y >= -y - high - 1e-6
    });
    let found = held.next()?.common().handle;
    held.next().is_none().then_some(found)
}

pub(in crate::change) fn cell(
    doc: &mut CadDocument,
    handle: Handle,
    (row, column): (usize, usize),
    new: &str,
) -> Done<()> {
    let Some(EntityType::Table(table)) = doc.get_entity(handle) else {
        return Err("it was deleted before".to_owned());
    };
    let shown = picture(doc, table, (row, column));
    let has = table.block_record_handle.is_some();
    if let Some(shown) = shown {
        if let Some(held) = doc.get_entity_mut(shown) {
            crate::change::sizes::size::write(held, new.to_owned());
        }
    } else if has && !new.is_empty() {
        return Err(
            "the picture of the parts list does not match its cells, so the list cannot be changed safely"
                .to_owned(),
        );
    }
    let Some(EntityType::Table(table)) = doc.get_entity_mut(handle) else {
        return Ok(());
    };
    let held = table.rows.get_mut(row);
    let held = held.and_then(|row| row.cells.get_mut(column));
    if let Some(content) = held.and_then(|cell| cell.contents.first_mut()) {
        new.clone_into(&mut content.value.text);
        new.clone_into(&mut content.value.formatted_value);
    }
    Ok(())
}

fn rising(list: &[Line]) -> Option<bool> {
    let pairs = || list.iter().zip(list.iter().skip(1));
    if list.len() < 2 {
        None
    } else if pairs().all(|(a, b)| a.number < b.number) {
        Some(true)
    } else {
        pairs().all(|(a, b)| a.number > b.number).then_some(false)
    }
}

fn swap(doc: &mut CadDocument, from: &Line, to: &Line) -> Done<bool> {
    let worded = |line: &Line| !matches!(line.hold, Hold::Text(_));
    if !worded(from) {
        let by = Vector3::new(0.0, to.at.y - from.at.y, 0.0);
        let way = acadrust::types::Transform::from_translation(by);
        for (hold, ..) in &from.cells {
            crate::change::act::carry(doc, hold.handle(), &way);
        }
        return Ok(true);
    }
    if from.cells.len() != to.cells.len() {
        return Ok(false);
    }
    for ((_, text, _), (hold, old, _)) in from.cells.iter().zip(&to.cells) {
        if text != old {
            write(doc, *hold, text)?;
        }
    }
    Ok(true)
}

pub(in crate::change) fn renumber(
    doc: &mut CadDocument,
    list: &[Line],
    new: &BTreeMap<usize, usize>,
    way: &str,
) -> Done<Option<String>> {
    if list.is_empty() {
        return Ok(Some(
            "the drawing has no parts list Arc can read; if it has one elsewhere, change it too"
                .to_owned(),
        ));
    }
    let of = |line: &Line| new.get(&line.number).copied().unwrap_or(line.number);
    let same = list.iter().zip(list.iter().skip(1));
    let same = same.fold(true, |ok, (a, b)| {
        ok && std::mem::discriminant(&a.hold) == std::mem::discriminant(&b.hold)
            && (!matches!(a.hold, Hold::Field(..)) || a.cells.len() == b.cells.len())
    });
    let rising = rising(list).filter(|_| way == "around" && same);
    let mut ranked: Vec<&Line> = list.iter().collect();
    if let Some(up) = rising {
        ranked.sort_by_key(|line| of(line));
        if !up {
            ranked.reverse();
        }
    }
    let mut count = 0;
    for (slot, line) in list.iter().zip(&ranked) {
        let number = of(line);
        if number != slot.number {
            write(doc, slot.hold, &number.to_string())?;
            count += 1;
        }
        if slot.hold != line.hold && !swap(doc, line, slot)? {
            return Err(
                "the rows of the parts list do not have the same cells, so they cannot trade places; use order = \"list\""
                    .to_owned(),
            );
        }
    }
    Ok(Some(if rising.is_some() {
        "the rows of the parts list follow the new numbers".to_owned()
    } else {
        format!("{count} numbers changed in the parts list; its rows stay where they are")
    }))
}
