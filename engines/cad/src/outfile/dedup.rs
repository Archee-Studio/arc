use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use crate::flat::{Ink, Path2, line_coord};
use crate::paper::Item;

type Key = ((u64, u64), (u64, u64));

#[derive(Default)]
struct DedupHash(u64);

impl Hasher for DedupHash {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.0;
        for &b in bytes {
            h = (h.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
        self.0 = h;
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<DedupHash>>;

pub(super) const ROLE_MADE: u8 = 1;
pub(super) const ROLE_AXIS: u8 = 2;
pub(super) const ROLE_THIN: u8 = 4;

fn line_key(path: &Path2, size: f64) -> Option<Key> {
    let Path2::Line(a, b) = path else {
        return None;
    };
    let qa = (line_coord(a.x * size)?, line_coord(a.y * size)?);
    let qb = (line_coord(b.x * size)?, line_coord(b.y * size)?);
    (qa != qb).then_some(if qa <= qb { (qa, qb) } else { (qb, qa) })
}

pub(super) const fn role(ink: Ink) -> u8 {
    match ink {
        Ink::Outline | Ink::Hidden => ROLE_MADE,
        Ink::Center => ROLE_AXIS,
        Ink::Thin | Ink::Cut | Ink::Phantom => ROLE_THIN,
        Ink::Dim | Ink::Hatch | Ink::Text | Ink::Frame => 0,
    }
}

pub(super) fn plan(items: &[Item], size: f64) -> Vec<(bool, u8)> {
    let mut out: Vec<(bool, u8)> = items
        .iter()
        .map(|item| match item {
            Item::Stroke(stroke) => (false, role(stroke.ink)),
            _ => (false, 0),
        })
        .collect();
    let mut seen: FastMap<Key, (usize, u8)> =
        FastMap::with_capacity_and_hasher(items.len(), BuildHasherDefault::default());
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

#[cfg(test)]
#[path = "dedup.test.rs"]
mod tests;
