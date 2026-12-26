use std::fmt::{self, Write as _};

pub(super) const EMPTY_SLOT: u32 = u32::MAX;

pub(super) fn push_fmt(out: &mut String, args: fmt::Arguments<'_>) {
    if out.write_fmt(args).is_ok() {
        out.push('\n');
    }
}

pub(super) fn push_part(out: &mut String, args: fmt::Arguments<'_>) {
    if out.write_fmt(args).is_ok() {}
}

pub(super) fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub(super) fn hash_ascii_ci(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte.to_ascii_lowercase());
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[derive(Default)]
pub(super) struct PartTotals {
    pub(super) cost_usd: f64,
    pub(super) mass_kg: f64,
}

pub(super) struct NameEntry<'a> {
    pub(super) name: &'a str,
    hash: u64,
    pub(super) totals: PartTotals,
}

pub(super) struct NameTable<'a> {
    pub(super) entries: Vec<NameEntry<'a>>,
    slots: Vec<u32>,
    mask: usize,
}

impl<'a> NameTable<'a> {
    pub(super) fn with_capacity(hint: usize) -> Self {
        let cap = hint.saturating_mul(2).next_power_of_two().max(16);
        Self {
            entries: Vec::with_capacity(hint),
            slots: vec![EMPTY_SLOT; cap],
            mask: cap.saturating_sub(1),
        }
    }

    fn grow(&mut self) {
        let new_cap = self.slots.len().saturating_mul(2).max(16);
        let new_mask = new_cap.saturating_sub(1);
        let mut new_slots = vec![EMPTY_SLOT; new_cap];
        for (idx, entry) in self.entries.iter().enumerate() {
            let Ok(idx_u32) = u32::try_from(idx) else {
                continue;
            };
            let mut pos = usize::try_from(entry.hash).unwrap_or(0) & new_mask;
            while let Some(&slot) = new_slots.get(pos) {
                if slot == EMPTY_SLOT {
                    if let Some(cell) = new_slots.get_mut(pos) {
                        *cell = idx_u32;
                    }
                    break;
                }
                pos = pos.wrapping_add(1) & new_mask;
            }
        }
        self.slots = new_slots;
        self.mask = new_mask;
    }

    pub(super) fn add(&mut self, name: &'a str, cost_usd: f64, mass_kg: f64) {
        if self.entries.len().saturating_mul(2) >= self.slots.len() {
            self.grow();
        }
        let hash = hash_bytes(name.as_bytes());
        let mut pos = usize::try_from(hash).unwrap_or(0) & self.mask;
        while let Some(&slot) = self.slots.get(pos) {
            if slot == EMPTY_SLOT {
                break;
            }
            if let Ok(idx) = usize::try_from(slot)
                && let Some(entry) = self.entries.get_mut(idx)
                && entry.hash == hash
                && entry.name == name
            {
                entry.totals.cost_usd += cost_usd;
                entry.totals.mass_kg += mass_kg;
                return;
            }
            pos = pos.wrapping_add(1) & self.mask;
        }
        let Ok(new_idx) = u32::try_from(self.entries.len()) else {
            return;
        };
        self.entries.push(NameEntry {
            name,
            hash,
            totals: PartTotals { cost_usd, mass_kg },
        });
        if let Some(cell) = self.slots.get_mut(pos) {
            *cell = new_idx;
        }
    }
}

#[derive(Clone, Copy)]
enum TokenEnd {
    Start,
    AfterX,
    AfterOther,
}

fn push_ascii_token(bytes: &[u8], prev: TokenEnd, out: &mut String) -> TokenEnd {
    let starts_x = bytes
        .first()
        .is_some_and(|&first| first == b'x' || first == b'X');
    if matches!(prev, TokenEnd::AfterOther) && !starts_x {
        out.push(' ');
    }
    let mut last_x = false;
    for &byte in bytes {
        let upper = byte.to_ascii_uppercase();
        out.push(char::from(upper));
        last_x = upper == b'X';
    }
    if last_x {
        TokenEnd::AfterX
    } else {
        TokenEnd::AfterOther
    }
}

fn push_unicode_token(tok: &str, prev: TokenEnd, out: &mut String) -> TokenEnd {
    let starts_x = tok
        .chars()
        .next()
        .is_some_and(|first| first == '×' || first == 'x' || first == 'X');
    if matches!(prev, TokenEnd::AfterOther) && !starts_x {
        out.push(' ');
    }
    let mut last_x = false;
    for ch in tok.chars() {
        let mapped = if ch == '×' {
            'X'
        } else {
            ch.to_ascii_uppercase()
        };
        out.push(mapped);
        last_x = mapped == 'X';
    }
    if last_x {
        TokenEnd::AfterX
    } else {
        TokenEnd::AfterOther
    }
}

fn normalize_fastener_into(raw: &str, out: &mut String) {
    out.clear();
    let mut prev = TokenEnd::Start;
    for tok in raw.split_whitespace() {
        prev = if tok.is_ascii() {
            push_ascii_token(tok.as_bytes(), prev, out)
        } else {
            push_unicode_token(tok, prev, out)
        };
    }
}

pub(super) struct FastenerSet {
    arena: String,
    spans: Vec<(usize, usize, u64)>,
    slots: Vec<u32>,
    mask: usize,
    scratch: String,
}

impl FastenerSet {
    pub(super) fn new() -> Self {
        Self {
            arena: String::new(),
            spans: Vec::new(),
            slots: Vec::new(),
            mask: 0,
            scratch: String::with_capacity(32),
        }
    }

    fn grow(&mut self) {
        let new_cap = self.slots.len().saturating_mul(2).max(16);
        let new_mask = new_cap.saturating_sub(1);
        let mut new_slots = vec![EMPTY_SLOT; new_cap];
        for (idx, &(_, _, hash)) in self.spans.iter().enumerate() {
            let Ok(idx_u32) = u32::try_from(idx) else {
                continue;
            };
            let mut pos = usize::try_from(hash).unwrap_or(0) & new_mask;
            while let Some(&slot) = new_slots.get(pos) {
                if slot == EMPTY_SLOT {
                    if let Some(cell) = new_slots.get_mut(pos) {
                        *cell = idx_u32;
                    }
                    break;
                }
                pos = pos.wrapping_add(1) & new_mask;
            }
        }
        self.slots = new_slots;
        self.mask = new_mask;
    }

    pub(super) fn insert_raw(&mut self, raw: &str) -> bool {
        normalize_fastener_into(raw, &mut self.scratch);
        if self.scratch.is_empty() {
            return false;
        }
        if self.slots.is_empty() || self.spans.len().saturating_mul(2) >= self.slots.len() {
            self.grow();
        }
        let key = self.scratch.as_str();
        let hash = hash_bytes(key.as_bytes());
        let mut pos = usize::try_from(hash).unwrap_or(0) & self.mask;
        while let Some(&slot) = self.slots.get(pos) {
            if slot == EMPTY_SLOT {
                break;
            }
            if let Ok(idx) = usize::try_from(slot)
                && let Some(&(start, len, existing_hash)) = self.spans.get(idx)
                && existing_hash == hash
                && self.arena.get(start..start.saturating_add(len)) == Some(key)
            {
                return true;
            }
            pos = pos.wrapping_add(1) & self.mask;
        }
        let Ok(new_idx) = u32::try_from(self.spans.len()) else {
            return true;
        };
        let start = self.arena.len();
        self.arena.push_str(key);
        self.spans.push((start, key.len(), hash));
        if let Some(cell) = self.slots.get_mut(pos) {
            *cell = new_idx;
        }
        true
    }

    pub(super) fn len(&self) -> usize {
        self.spans.len()
    }
}
