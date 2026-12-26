use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use arc_solid::V3;

use super::{NEAR, PARALLEL};
use crate::marks::Size;

#[derive(Default)]
pub(super) struct FxHash {
    state: u64,
}

impl Hasher for FxHash {
    fn finish(&self) -> u64 {
        self.state
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut h = self.state;
        for &b in bytes {
            h = (h.rotate_left(5) ^ u64::from(b)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
        self.state = h;
    }

    fn write_u64(&mut self, i: u64) {
        self.state = (self.state.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_i64(&mut self, i: i64) {
        self.write_u64(u64::from_ne_bytes(i.to_ne_bytes()));
    }
}

pub(super) type FxMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHash>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sheet) enum FitLabel<'a> {
    Combined {
        nominal: &'a str,
        hole: &'a str,
        pin: &'a str,
    },
    Single {
        nominal: &'a str,
        class: &'a str,
    },
}

pub(in crate::sheet) fn is_fit_class(token: &str) -> bool {
    let Some(at) = token.find(|c: char| c.is_ascii_digit()) else {
        return false;
    };
    let (letters, digits) = token.split_at(at);
    if letters.is_empty() || !letters.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    let all_lower = letters.bytes().all(|b| b.is_ascii_lowercase());
    let all_upper = letters.bytes().all(|b| b.is_ascii_uppercase());
    if !(all_lower || all_upper) {
        return false;
    }
    let low = letters.to_ascii_lowercase();
    let known = matches!(
        low.as_str(),
        "a" | "b"
            | "c"
            | "cd"
            | "d"
            | "e"
            | "ef"
            | "f"
            | "fg"
            | "g"
            | "h"
            | "j"
            | "js"
            | "k"
            | "m"
            | "n"
            | "p"
            | "r"
            | "s"
            | "t"
            | "u"
            | "v"
            | "x"
            | "y"
            | "z"
            | "za"
            | "zb"
            | "zc"
    );
    let grade = digits
        .parse::<u32>()
        .ok()
        .is_some_and(|g| (1..=18).contains(&g));
    known && grade
}

pub(in crate::sheet) fn parse_fit_label(label: &str) -> Option<FitLabel<'_>> {
    let rest = label.trim().strip_prefix('\u{2300}')?;
    let mut parts = rest.split_whitespace();
    let nominal = parts.next()?;
    let fit = parts.next()?;
    if parts.next().is_some()
        || nominal.is_empty()
        || !nominal.as_bytes().first().is_some_and(u8::is_ascii_digit)
    {
        return None;
    }
    if let Some((hole, pin)) = fit.split_once('/') {
        if !pin.contains('/') && is_fit_class(hole) && is_fit_class(pin) {
            Some(FitLabel::Combined { nominal, hole, pin })
        } else {
            None
        }
    } else if !fit.starts_with('M') && is_fit_class(fit) {
        Some(FitLabel::Single {
            nominal,
            class: fit,
        })
    } else {
        None
    }
}

#[cfg(test)]
pub(in crate::sheet) fn fit_covers(combined: &str, single: &str) -> bool {
    let Some(FitLabel::Combined {
        nominal: c_nom,
        hole,
        pin,
    }) = parse_fit_label(combined)
    else {
        return false;
    };
    let Some(FitLabel::Single {
        nominal: s_nom,
        class,
    }) = parse_fit_label(single)
    else {
        return false;
    };
    c_nom == s_nom && (class == hole || class == pin)
}

const COVER_GAP_RATIO: f64 = 0.10;
const COVER_GAP_MAX: f64 = 15.0;

fn coaxial_within(
    (af, at): (V3, V3),
    (bf, bt): (V3, V3),
    (parallel, near): (f64, f64),
    axial_gap: f64,
) -> bool {
    let raw_a = at - af;
    let raw_b = bt - bf;
    if raw_a.size() < 1e-6 || raw_b.size() < 1e-6 {
        return false;
    }
    let wa = raw_a.unit();
    let wb = raw_b.unit();
    if wa.cross(wb).size() >= parallel {
        return false;
    }
    let delta = bf - af;
    let off = delta - wa * wa.dot(delta);
    if off.size() >= near {
        return false;
    }
    let a_long = raw_a.dot(wa);
    let (a_lo, a_hi) = (a_long.min(0.0), a_long.max(0.0));
    let b0 = delta.dot(wa);
    let b1 = (bt - af).dot(wa);
    let (b_lo, b_hi) = (b0.min(b1), b0.max(b1));
    a_lo <= b_hi + axial_gap && b_lo <= a_hi + axial_gap
}

pub(in crate::sheet) fn coaxial_overlap(a: (V3, V3), b: (V3, V3), tol: (f64, f64)) -> bool {
    coaxial_within(a, b, tol, tol.1)
}

pub(in crate::sheet) fn coaxial_covered(a: (V3, V3), b: (V3, V3), r: f64) -> bool {
    let axial_gap = (2.0 * r * COVER_GAP_RATIO).clamp(NEAR, COVER_GAP_MAX);
    coaxial_within(a, b, (PARALLEL, NEAR), axial_gap)
}

pub(super) struct CombinedEntry<'a> {
    pub(super) idx: usize,
    from: V3,
    to: V3,
    r: f64,
    nominal: &'a str,
    hole: &'a str,
    pin: &'a str,
}

pub(super) struct CombinedIndex<'a> {
    entries: Vec<CombinedEntry<'a>>,
    by_key: FxMap<(&'a str, &'a str), Vec<usize>>,
}

impl<'a> CombinedIndex<'a> {
    pub(super) fn new() -> Self {
        Self {
            entries: Vec::new(),
            by_key: FxMap::default(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub(super) fn push(&mut self, idx: usize, (from, to, r): (V3, V3, f64), label: &'a str) {
        let Some(FitLabel::Combined { nominal, hole, pin }) = parse_fit_label(label) else {
            return;
        };
        let pos = self.entries.len();
        self.entries.push(CombinedEntry {
            idx,
            from,
            to,
            r,
            nominal,
            hole,
            pin,
        });
        self.by_key.entry((nominal, hole)).or_default().push(pos);
        if pin != hole {
            self.by_key.entry((nominal, pin)).or_default().push(pos);
        }
    }

    pub(super) fn first_cover(&self, (from, to, r): (V3, V3, f64), label: &str) -> Option<usize> {
        let Some(FitLabel::Single { nominal, class }) = parse_fit_label(label) else {
            return None;
        };
        let bucket = self.by_key.get(&(nominal, class))?;
        bucket
            .iter()
            .filter_map(|&pos| {
                let entry = self.entries.get(pos)?;
                let matches = entry.nominal == nominal
                    && (entry.hole == class || entry.pin == class)
                    && (entry.r - r).abs() < NEAR
                    && coaxial_covered((entry.from, entry.to), (from, to), r);
                matches.then_some(entry.idx)
            })
            .min()
    }
}

pub(super) struct OwnerTable {
    pub(super) owners: super::super::ledger::Owners,
    index: FxMap<String, usize>,
    seen: Vec<std::collections::HashSet<String, BuildHasherDefault<FxHash>>>,
}

impl OwnerTable {
    pub(super) fn new() -> Self {
        Self {
            owners: Vec::new(),
            index: FxMap::default(),
            seen: Vec::new(),
        }
    }

    pub(super) fn record<'a>(&mut self, label: &str, paths: impl Iterator<Item = &'a str>) {
        let at = if let Some(&idx) = self.index.get(label) {
            idx
        } else {
            let idx = self.owners.len();
            self.owners.push((label.to_owned(), Vec::new()));
            self.seen.push(std::collections::HashSet::default());
            self.index.insert(label.to_owned(), idx);
            idx
        };
        if let (Some((_, out)), Some(seen)) = (self.owners.get_mut(at), self.seen.get_mut(at)) {
            for path in paths {
                if seen.insert(path.to_owned()) {
                    out.push(path.to_owned());
                }
            }
        }
    }
}

pub(super) struct RadBodies {
    by_rad: FxMap<i64, Vec<usize>>,
    fallback: Vec<usize>,
}

impl RadBodies {
    pub(super) fn new() -> Self {
        Self {
            by_rad: FxMap::default(),
            fallback: Vec::new(),
        }
    }

    pub(super) fn insert(&mut self, body: usize, r: f64) {
        match crate::flat::cell_coord(r, 2.0 * NEAR) {
            Some(bucket) => self.by_rad.entry(bucket).or_default().push(body),
            None => self.fallback.push(body),
        }
    }

    pub(super) fn finish(&mut self) {
        for list in self.by_rad.values_mut() {
            list.sort_unstable();
            list.dedup();
        }
        self.fallback.sort_unstable();
        self.fallback.dedup();
    }

    pub(super) fn fill(&self, r: f64, out: &mut Vec<usize>) {
        out.clear();
        if let Some(b) = crate::flat::cell_coord(r, 2.0 * NEAR) {
            for nb in [b - 1, b, b + 1] {
                if let Some(list) = self.by_rad.get(&nb) {
                    out.extend_from_slice(list);
                }
            }
        }
        out.extend_from_slice(&self.fallback);
        out.sort_unstable();
        out.dedup();
    }
}

pub(in crate::sheet) fn prune_covered_rounds(sizes: &mut Vec<Size>) {
    let mut index = CombinedIndex::new();
    for (idx, size) in sizes.iter().enumerate() {
        if let Size::Round {
            from, to, r, label, ..
        } = size
        {
            index.push(idx, (*from, *to, *r), label);
        }
    }
    if index.is_empty() {
        return;
    }
    let keep: Vec<bool> = sizes
        .iter()
        .map(|size| {
            let Size::Round {
                from, to, r, label, ..
            } = size
            else {
                return true;
            };
            index.first_cover((*from, *to, *r), label).is_none()
        })
        .collect();
    let mut flags = keep.into_iter();
    sizes.retain(|_| flags.next().unwrap_or(true));
}

#[cfg(test)]
#[path = "class.test.rs"]
mod tests;
