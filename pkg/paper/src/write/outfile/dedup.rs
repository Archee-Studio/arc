use std::collections::BTreeMap;

pub(crate) use crate::ink::flat::{Ink, Path2, line_coord};
pub(crate) use crate::ink::paper::Item;

type Key = ((u64, u64), (u64, u64));

pub(crate) const ROLE_MADE: u8 = 1;
pub(crate) const ROLE_AXIS: u8 = 2;
pub(crate) const ROLE_THIN: u8 = 4;

fn line_key(path: &Path2, size: f64) -> Option<Key> {
    let Path2::Line(a, b) = path else {
        return None;
    };
    let qa = (line_coord(a.x * size)?, line_coord(a.y * size)?);
    let qb = (line_coord(b.x * size)?, line_coord(b.y * size)?);
    (qa != qb).then_some(if qa <= qb { (qa, qb) } else { (qb, qa) })
}

pub(crate) const fn role(ink: Ink) -> u8 {
    match ink {
        Ink::Outline | Ink::Hidden => ROLE_MADE,
        Ink::Center => ROLE_AXIS,
        Ink::Thin => ROLE_THIN,
        Ink::Dim | Ink::Hatch | Ink::Text | Ink::Frame => 0,
    }
}

pub(crate) fn plan(items: &[Item], size: f64) -> Vec<(bool, u8)> {
    let mut out: Vec<(bool, u8)> = items
        .iter()
        .map(|item| match item {
            Item::Stroke(stroke) => (false, role(stroke.ink)),
            _ => (false, 0),
        })
        .collect();
    let mut seen: BTreeMap<Key, (usize, u8)> = BTreeMap::new();
    for (idx, item) in items.iter().enumerate() {
        let Item::Stroke(stroke) = item else {
            continue;
        };
        let Some(key) = line_key(&stroke.path, size) else {
            continue;
        };
        let item_rank = stroke.ink.rank();
        let Some((prev, best)) = seen.get_mut(&key) else {
            seen.insert(key, (idx, item_rank));
            continue;
        };
        let (win, lose) = if item_rank > *best {
            let old = *prev;
            *prev = idx;
            *best = item_rank;
            (idx, old)
        } else {
            (*prev, idx)
        };
        let lost = out.get_mut(lose).map_or(0, |entry| {
            entry.0 = true;
            std::mem::take(&mut entry.1)
        });
        if let Some(entry) = out.get_mut(win) {
            entry.1 |= lost;
        }
    }
    out
}
