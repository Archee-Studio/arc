use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;

use super::Tag;

pub(super) type Key = (Vec<u8>, i32, usize);
pub(super) type Found<T> = Result<T, String>;

pub(super) struct HandleMap {
    slots: Vec<(u64, u32)>,
    mask: u64,
    len: usize,
}

impl HandleMap {
    pub(super) fn with_capacity(expected: usize) -> Self {
        let cap = expected.saturating_mul(2).max(16).next_power_of_two();
        let mask = u64::try_from(cap.saturating_sub(1)).unwrap_or(0);
        Self {
            slots: vec![(0, 0); cap],
            mask,
            len: 0,
        }
    }

    fn slot_of(key: u64, mask: u64) -> usize {
        let mixed = key.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        usize::try_from((mixed ^ (mixed >> 27)) & mask).unwrap_or(0)
    }

    fn grow(&mut self) {
        let next_cap = self.slots.len().saturating_mul(2).max(16);
        let next_mask = u64::try_from(next_cap.saturating_sub(1)).unwrap_or(0);
        let mask_usize = usize::try_from(next_mask).unwrap_or(0);
        let mut next = vec![(0_u64, 0_u32); next_cap];
        for &(k, v) in &self.slots {
            if v == 0 {
                continue;
            }
            let mut idx = Self::slot_of(k, next_mask);
            loop {
                if let Some(entry) = next.get_mut(idx)
                    && entry.1 == 0
                {
                    *entry = (k, v);
                    break;
                }
                idx = (idx + 1) & mask_usize;
            }
        }
        self.slots = next;
        self.mask = next_mask;
    }

    pub(super) fn insert(&mut self, key: u64, rec_idx: usize) {
        let Ok(raw_idx) = u32::try_from(rec_idx) else {
            return;
        };
        let Some(encoded) = raw_idx.checked_add(1) else {
            return;
        };
        if self.len.saturating_mul(10) >= self.slots.len().saturating_mul(7) {
            self.grow();
        }
        let mask_usize = usize::try_from(self.mask).unwrap_or(0);
        let mut idx = Self::slot_of(key, self.mask);
        loop {
            if let Some(entry) = self.slots.get_mut(idx) {
                if entry.1 == 0 {
                    *entry = (key, encoded);
                    self.len += 1;
                    return;
                }
                if entry.0 == key {
                    entry.1 = encoded;
                    return;
                }
            }
            idx = (idx + 1) & mask_usize;
        }
    }

    pub(super) fn get(&self, key: u64) -> Option<usize> {
        if self.len == 0 {
            return None;
        }
        let mask_usize = usize::try_from(self.mask).unwrap_or(0);
        let mut idx = Self::slot_of(key, self.mask);
        loop {
            let entry = self.slots.get(idx)?;
            if entry.1 == 0 {
                return None;
            }
            if entry.0 == key {
                return usize::try_from(entry.1 - 1).ok();
            }
            idx = (idx + 1) & mask_usize;
        }
    }
}

pub(super) fn find_nl(bytes: &[u8]) -> Option<usize> {
    const LO: u64 = 0x0101_0101_0101_0101;
    const HI: u64 = 0x8080_8080_8080_8080;
    const NL: u64 = 0x0a0a_0a0a_0a0a_0a0a;
    let mut offset = 0_usize;
    let (chunks, remainder) = bytes.as_chunks::<8>();
    for &arr in chunks {
        let x = u64::from_le_bytes(arr) ^ NL;
        let hit = x.wrapping_sub(LO) & !x & HI;
        if hit != 0 {
            let pos = usize::try_from(hit.trailing_zeros() >> 3).unwrap_or(0);
            return Some(offset + pos);
        }
        offset += 8;
    }
    remainder
        .iter()
        .position(|b| *b == b'\n')
        .map(|p| offset + p)
}

pub(super) fn trimmed(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\r").unwrap_or(line)
}

pub(super) fn next_line<'b>(bytes: &'b [u8], at: &mut usize) -> Option<(&'b [u8], usize, usize)> {
    let rest = bytes.get(*at..).filter(|rest| !rest.is_empty())?;
    let size = find_nl(rest);
    let own = rest.get(..size.unwrap_or(rest.len()))?;
    let start = *at;
    *at += size.map_or(rest.len(), |size| size + 1);
    Some((trimmed(own), start, *at))
}

pub(super) fn parse_code(raw: &[u8], start: usize) -> Found<i32> {
    if let &[a, b, c] = raw
        && c.is_ascii_digit()
    {
        let d0 = i32::from(c - b'0');
        if a == b' ' && b == b' ' {
            return Ok(d0);
        }
        if a == b' ' && b.is_ascii_digit() {
            return Ok(i32::from(b - b'0') * 10 + d0);
        }
        if a.is_ascii_digit() && b.is_ascii_digit() {
            return Ok(i32::from(a - b'0') * 100 + i32::from(b - b'0') * 10 + d0);
        }
    }
    let s = raw.trim_ascii();
    if let Some((&first, rest)) = s.split_first() {
        let (neg, digits) = match first {
            b'-' => (true, rest),
            b'+' => (false, rest),
            _ => (false, s),
        };
        if !digits.is_empty() && digits.len() <= 9 {
            let mut acc: i64 = 0;
            let mut ok = true;
            for &b in digits {
                if !b.is_ascii_digit() {
                    ok = false;
                    break;
                }
                acc = acc * 10 + i64::from(b - b'0');
            }
            if ok && let Ok(code) = i32::try_from(if neg { -acc } else { acc }) {
                return Ok(code);
            }
        }
    }
    shown(raw)
        .parse()
        .map_err(|err| format!("byte {start} of the DXF holds no group code: {err}"))
}

pub(super) fn hex(value: &[u8]) -> Option<u64> {
    let s = value.trim_ascii();
    if s.is_empty() || s.len() > 16 {
        return None;
    }
    let mut acc: u64 = 0;
    for &b in s {
        let d = match b {
            b'0'..=b'9' => b - b'0',
            b'A'..=b'F' => b - b'A' + 10,
            b'a'..=b'f' => b - b'a' + 10,
            _ => return None,
        };
        acc = (acc << 4) | u64::from(d);
    }
    Some(acc)
}

pub(super) fn parse_f64_trim(value: &[u8]) -> Option<f64> {
    std::str::from_utf8(value).ok()?.trim().parse::<f64>().ok()
}

pub(super) fn shown(value: &[u8]) -> String {
    String::from_utf8_lossy(value).trim().to_owned()
}

pub(super) fn equal(a: &[u8], b: &[u8]) -> bool {
    a == b
        || matches!(
            (parse_f64_trim(a), parse_f64_trim(b)),
            (Some(a), Some(b)) if a.to_bits() == b.to_bits()
        )
}

pub(super) fn near(a: &[u8], b: &[u8]) -> bool {
    matches!(
        (parse_f64_trim(a), parse_f64_trim(b)),
        (Some(a), Some(b)) if (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
    )
}

pub(super) fn alike(a: &[Tag<'_>], b: &[Tag<'_>]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(a, b)| a.code == b.code && equal(a.value, b.value))
}

pub(super) fn upper_ascii_or_string(value: &[u8]) -> String {
    let s = value.trim_ascii();
    if s.is_ascii() {
        let mut out = String::with_capacity(s.len());
        for &b in s {
            out.push(char::from(b.to_ascii_uppercase()));
        }
        out
    } else {
        shown(value).to_uppercase()
    }
}

pub(super) fn format_hex_upper(mut val: u64, buf: &mut [u8; 16]) -> &[u8] {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    if val == 0 {
        return b"0";
    }
    let mut at = buf.len();
    while val > 0 && at > 0 {
        at -= 1;
        let idx = usize::try_from(val & 0xf).unwrap_or(0);
        if let (Some(dst), Some(ch)) = (buf.get_mut(at), HEX.get(idx)) {
            *dst = *ch;
        }
        val >>= 4;
    }
    buf.get(at..).unwrap_or(b"0")
}

pub(super) fn push_code3(code: i32, out: &mut Vec<u8>) {
    if (0..10000).contains(&code)
        && let Ok(n) = usize::try_from(code)
    {
        if n < 10 {
            let d = u8::try_from(n).unwrap_or(0);
            out.extend_from_slice(&[b' ', b' ', b'0' + d]);
            return;
        }
        if n < 100 {
            let d1 = u8::try_from(n / 10).unwrap_or(0);
            let d0 = u8::try_from(n % 10).unwrap_or(0);
            out.extend_from_slice(&[b' ', b'0' + d1, b'0' + d0]);
            return;
        }
        if n < 1000 {
            let d2 = u8::try_from(n / 100).unwrap_or(0);
            let d1 = u8::try_from((n / 10) % 10).unwrap_or(0);
            let d0 = u8::try_from(n % 10).unwrap_or(0);
            out.extend_from_slice(&[b'0' + d2, b'0' + d1, b'0' + d0]);
            return;
        }
        let d3 = u8::try_from(n / 1000).unwrap_or(0);
        let d2 = u8::try_from((n / 100) % 10).unwrap_or(0);
        let d1 = u8::try_from((n / 10) % 10).unwrap_or(0);
        let d0 = u8::try_from(n % 10).unwrap_or(0);
        out.extend_from_slice(&[b'0' + d3, b'0' + d2, b'0' + d1, b'0' + d0]);
        return;
    }
    write!(out, "{code:>3}").unwrap_or(());
}

pub(super) fn keyed<'b>(tags: &[Tag<'b>]) -> Vec<(Key, Tag<'b>)> {
    let mut class: &[u8] = b"";
    let mut seen: BTreeMap<(i32, &[u8]), usize> = BTreeMap::new();
    let mut out = Vec::with_capacity(tags.len());
    for tag in tags {
        if matches!(tag.code, 100 | 1001) {
            class = tag.value;
            seen.clear();
        }
        let count = seen.entry((tag.code, class)).or_default();
        out.push(((class.to_vec(), tag.code, *count), *tag));
        *count += 1;
    }
    out
}

fn sections<'t, 'b>(tags: &'t [Tag<'b>]) -> Vec<&'t [Tag<'b>]> {
    tags.chunk_by(|_, next| !matches!(next.code, 100 | 1001))
        .collect()
}

const fn lifted(code: i32) -> bool {
    matches!(code, 10..=18 | 110..=112 | 210 | 211 | 1010..=1013)
}

pub(super) fn patched<'b>(own: &[Tag<'b>], was: &[Tag<'b>], now: &[Tag<'b>]) -> Vec<Tag<'b>> {
    let marked = own.iter().any(|tag| tag.code == 100);
    let seen = |tags: &[Tag<'b>]| -> Vec<Tag<'b>> {
        tags.iter()
            .filter(|tag| marked || tag.code != 100)
            .copied()
            .collect()
    };
    let (was, now) = (seen(was), seen(now));
    let (own, was, now) = (sections(own), sections(&was), sections(&now));
    let named = |list: &[&[Tag<'b>]], at: usize, own: &[Tag<'b>]| {
        let head = own.first().filter(|tag| matches!(tag.code, 100 | 1001));
        list.iter()
            .enumerate()
            .position(|(other, held)| match head {
                Some(head) => held
                    .first()
                    .is_some_and(|tag| tag.code == head.code && equal(tag.value, head.value)),
                None => other == 0 && at == 0,
            })
    };
    let mut out = Vec::new();
    for (at, mine) in own.iter().enumerate() {
        let old = named(&was, at, mine).and_then(|at| was.get(at));
        let new = named(&now, at, mine).and_then(|at| now.get(at));
        match (old, new) {
            (Some(old), Some(new)) if !alike(old, new) => out.extend(mended(mine, old, new)),
            (Some(_), None) => {}
            _ => out.extend_from_slice(mine),
        }
    }
    let mut xdata_at = out
        .iter()
        .position(|tag| tag.code == 1001)
        .unwrap_or(out.len());
    for (at, new) in now.iter().enumerate() {
        if named(&own, at, new).is_none() && named(&was, at, new).is_none() {
            if new.first().is_some_and(|tag| tag.code == 1001) {
                out.extend_from_slice(new);
            } else {
                let len = new.len();
                out.splice(xdata_at..xdata_at, new.iter().copied());
                xdata_at += len;
            }
        }
    }
    out
}

fn block_end(own: &[Tag<'_>], start: usize) -> Option<usize> {
    let mut depth = 1_usize;
    let mut end = start + 1;
    while let Some(inner) = own.get(end) {
        if inner.code == 102 {
            let text = inner.value.trim_ascii();
            if text.starts_with(b"{") {
                depth += 1;
            } else if text == b"}" {
                depth = depth.saturating_sub(1);
            }
        }
        end += 1;
        if depth == 0 {
            return Some(end);
        }
    }
    None
}

fn foreign_blocks<'b>(
    own: &[Tag<'b>],
    was: &[Tag<'b>],
    now: &[Tag<'b>],
) -> (Vec<bool>, Vec<Tag<'b>>) {
    let mut skip = vec![false; own.len()];
    let mut kept = Vec::new();
    let has_open = |tags: &[Tag<'b>], value: &[u8]| {
        let wanted = value.trim_ascii();
        tags.iter()
            .any(|tag| tag.code == 102 && tag.value.trim_ascii() == wanted)
    };
    let mut at = 0;
    while let Some(tag) = own.get(at) {
        let opens = tag.code == 102 && tag.value.trim_ascii_start().starts_with(b"{");
        if !opens || has_open(was, tag.value) || has_open(now, tag.value) {
            at += 1;
            continue;
        }
        if let Some(end) = block_end(own, at) {
            for flag in skip.iter_mut().take(end).skip(at) {
                *flag = true;
            }
            if let Some(slice) = own.get(at..end) {
                kept.extend_from_slice(slice);
            }
            at = end;
        } else {
            at += 1;
        }
    }
    (skip, kept)
}

fn mended<'b>(own: &[Tag<'b>], was: &[Tag<'b>], now: &[Tag<'b>]) -> Vec<Tag<'b>> {
    let codes = |tags: &[Tag<'b>]| -> Vec<i32> { tags.iter().map(|tag| tag.code).collect() };
    let (mine, before, after) = (codes(own), codes(was), codes(now));
    let listed = [&mine, &before, &after].iter().any(|codes| {
        let once: BTreeSet<&i32> = codes.iter().collect();
        once.len() < codes.len()
    });
    if listed && (mine != before || before != after) {
        let (skip, blocks) = foreign_blocks(own, was, now);
        let known = |tag: &Tag<'b>| before.contains(&tag.code) || after.contains(&tag.code);
        let strange = own
            .iter()
            .zip(skip)
            .filter(|(tag, skipped)| !skipped && !known(tag))
            .map(|(tag, _)| *tag);
        let mut out: Vec<Tag<'b>> = now.to_vec();
        if !blocks.is_empty() {
            let spot = out
                .iter()
                .rposition(|tag| tag.code == 102)
                .map(|at| at + 1)
                .or_else(|| out.iter().position(|tag| tag.code == 5).map(|at| at + 1))
                .unwrap_or(out.len());
            out.splice(spot..spot, blocks);
        }
        out.extend(strange);
        return out;
    }
    let mut out = keyed(own);
    let olds: BTreeMap<Key, Tag<'b>> = keyed(was).into_iter().collect();
    let news = keyed(now);
    let held: BTreeSet<&Key> = news.iter().map(|(key, _)| key).collect();
    out.retain(|(key, _)| !olds.contains_key(key) || held.contains(key));
    let mut last = 0;
    let mut whole = 0;
    for (key, tag) in &news {
        let spot = out.iter().position(|(own, _)| own == key);
        let same =
            |key: &Key, tag: &Tag<'b>| olds.get(key).is_some_and(|old| equal(old.value, tag.value));
        let rest = news
            .iter()
            .filter(|(other, _)| lifted(key.1) && (other.1 == key.1 + 10 || other.1 == key.1 + 20));
        let moved = !same(key, tag) || rest.clone().any(|(key, tag)| !same(key, tag));
        if spot.is_none() && lifted(key.1) && moved {
            whole = key.1;
        }
        let along = whole > 0 && (key.1 == whole || key.1 == whole + 10 || key.1 == whole + 20);
        if !along {
            whole = 0;
        }
        if let Some(spot) = spot {
            if let Some(held) = out.get_mut(spot).filter(|_| !same(key, tag)) {
                held.1 = *tag;
            }
            last = spot;
        } else if along || !same(key, tag) {
            last = (last + 1).min(out.len());
            out.insert(last, (key.clone(), *tag));
        }
    }
    out.into_iter().map(|(_, tag)| tag).collect()
}

const COUNTS: [(&[u8], i32, i32); 4] = [
    (b"SPLINE", 72, 40),
    (b"SPLINE", 73, 10),
    (b"SPLINE", 74, 11),
    (b"LWPOLYLINE", 90, 10),
];

fn parse_usize_ascii(value: &[u8]) -> Option<usize> {
    let s = value.trim_ascii();
    if s.is_empty() {
        return None;
    }
    let mut acc: usize = 0;
    for &b in s {
        if !b.is_ascii_digit() {
            return None;
        }
        acc = acc.checked_mul(10)?.checked_add(usize::from(b - b'0'))?;
    }
    Some(acc)
}

pub(super) fn broken(tags: &[Tag<'_>], word: &[u8]) -> Option<String> {
    let half = tags.iter().zip(tags.iter().skip(1).map(Some).chain([None]));
    let half = half
        .filter(|(tag, _)| lifted(tag.code))
        .find(|(tag, next)| next.is_none_or(|next| next.code != tag.code + 10));
    if let Some((tag, _)) = half {
        return Some(format!("group {} has no group {}", tag.code, tag.code + 10));
    }
    if word != b"SPLINE" && word != b"LWPOLYLINE" {
        return None;
    }
    COUNTS.iter().find_map(|(own, count, item)| {
        if *own != word {
            return None;
        }
        let told = tags.iter().find(|tag| tag.code == *count)?;
        let held = tags.iter().filter(|tag| tag.code == *item).count();
        let matches =
            parse_usize_ascii(told.value) == Some(held) || shown(told.value) == held.to_string();
        (!matches).then(|| {
            format!(
                "group {count} says {}, and it has {held}",
                shown(told.value)
            )
        })
    })
}
