use super::{Cause, Problem};
use crate::gap::unchecked::{self, Unchecked};

fn mix64(mut value: u64) -> u64 {
    value ^= value >> 30;
    value = value.wrapping_mul(13_787_848_793_156_543_929);
    value ^= value >> 27;
    value = value.wrapping_mul(10_723_151_780_598_845_931);
    value ^ (value >> 31)
}

fn hash_step(hash: u64, word: u64) -> u64 {
    (hash ^ word).wrapping_mul(1_099_511_628_211)
}

fn hash_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash = hash_step(hash, u64::from(byte));
    }
    hash_step(hash, u64::try_from(bytes.len()).unwrap_or(u64::MAX))
}

pub(super) fn sample_text_hash(text: &str) -> u64 {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let head = bytes.get(..len.min(32)).unwrap_or(bytes);
    let tail = bytes.get(len.saturating_sub(32)..).unwrap_or(bytes);
    let hash = hash_step(
        14_695_981_039_346_656_037_u64,
        u64::try_from(len).unwrap_or(u64::MAX),
    );
    mix64(hash_bytes(hash_bytes(hash, head), tail))
}

fn cause_tag(cause: Cause) -> u64 {
    match cause {
        Cause::Text => 0,
        Cause::Check => 1,
        Cause::Rule => 2,
        Cause::Clash => 3,
        Cause::Miss => 4,
        Cause::Engine => 5,
        Cause::Assembly => 6,
        Cause::Strength => 7,
    }
}

fn skip_tag(kind: unchecked::Skip) -> u64 {
    match kind {
        unchecked::Skip::Strength => 0,
        unchecked::Skip::Rule => 1,
        unchecked::Skip::Record => 2,
        unchecked::Skip::Judged => 3,
        unchecked::Skip::Engine => 4,
        unchecked::Skip::Never => 5,
    }
}

pub(crate) fn hash_problem(problem: &Problem) -> u64 {
    let mut hash = 14_695_981_039_346_656_037_u64;
    hash = hash_step(hash, cause_tag(problem.cause));
    hash = hash_step(hash, u64::try_from(problem.line).unwrap_or(u64::MAX));
    hash = hash_bytes(hash, problem.file.as_bytes());
    hash = hash_bytes(hash, problem.at.as_bytes());
    hash = hash_bytes(hash, problem.message.as_bytes());
    hash = hash_bytes(hash, problem.fix.as_bytes());
    mix64(hash)
}

pub(crate) fn hash_unchecked(item: &Unchecked) -> u64 {
    let mut hash = 14_695_981_039_346_656_037_u64;
    hash = hash_step(hash, skip_tag(item.kind));
    hash = hash_bytes(hash, item.name.as_bytes());
    hash = hash_bytes(hash, item.why.as_bytes());
    match item.fix.as_deref() {
        Some(fix) => hash = hash_bytes(hash_step(hash, 1), fix.as_bytes()),
        None => hash = hash_step(hash, 0),
    }
    mix64(hash)
}

pub(crate) struct SeenIndex {
    slots: Vec<u32>,
}

impl SeenIndex {
    pub(crate) fn with_capacity(need: usize) -> Self {
        let cap = need
            .saturating_mul(2)
            .max(16)
            .checked_next_power_of_two()
            .unwrap_or(16);
        Self {
            slots: vec![0; cap],
        }
    }

    pub(crate) fn from_items<T>(items: &[T], hash_item: impl Fn(&T) -> u64) -> Self {
        let mut index = Self::with_capacity(items.len());
        index.fill_from(items, &hash_item);
        index
    }

    fn fill_from<T>(&mut self, items: &[T], hash_item: &impl Fn(&T) -> u64) {
        let mask = self.slots.len().saturating_sub(1);
        let mask_u64 = u64::try_from(mask).unwrap_or(u64::MAX);
        for (i, item) in items.iter().enumerate() {
            let Ok(encoded) = u32::try_from(i.saturating_add(1)) else {
                continue;
            };
            let mut pos = usize::try_from(hash_item(item) & mask_u64).unwrap_or(0);
            while let Some(slot) = self.slots.get_mut(pos) {
                if *slot == 0 {
                    *slot = encoded;
                    break;
                }
                pos = pos.wrapping_add(1) & mask;
            }
        }
    }

    fn grow<T>(&mut self, items: &[T], hash_item: &impl Fn(&T) -> u64) {
        let next_cap = self.slots.len().saturating_mul(2).max(16);
        self.slots = vec![0; next_cap];
        self.fill_from(items, hash_item);
    }

    pub(crate) fn push_unique<T: Eq>(
        &mut self,
        items: &mut Vec<T>,
        candidate: T,
        hash_item: impl Fn(&T) -> u64,
    ) {
        if items.len().saturating_mul(2) >= self.slots.len() {
            self.grow(items, &hash_item);
        }
        let mask = self.slots.len().saturating_sub(1);
        let mask_u64 = u64::try_from(mask).unwrap_or(u64::MAX);
        let mut pos = usize::try_from(hash_item(&candidate) & mask_u64).unwrap_or(0);
        let next_idx = items.len();
        loop {
            let Some(slot) = self.slots.get_mut(pos) else {
                if !items.contains(&candidate) {
                    items.push(candidate);
                }
                return;
            };
            if *slot == 0 {
                if let Ok(encoded) = u32::try_from(next_idx.saturating_add(1)) {
                    *slot = encoded;
                    items.push(candidate);
                } else if !items.contains(&candidate) {
                    items.push(candidate);
                }
                return;
            }
            let Some(prev) = usize::try_from(slot.saturating_sub(1)).ok() else {
                return;
            };
            if items.get(prev) == Some(&candidate) {
                return;
            }
            pos = pos.wrapping_add(1) & mask;
        }
    }
}
