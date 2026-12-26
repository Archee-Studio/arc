use std::collections::HashMap;

use super::syntax::Cursor;

const MAX_RANGE_LEN: usize = 4096;

#[derive(Clone, Copy, Debug)]
struct Range2 {
    start: u16,
    end: u16,
    dst: u16,
}

#[derive(Clone, Debug)]
struct RawRange2 {
    start: u16,
    end: u16,
    dst: u16,
    seq: u32,
}

#[derive(Clone, Debug)]
struct RangeOther {
    start: Vec<u8>,
    end: Vec<u8>,
    dst: Vec<u8>,
    seq: u32,
}

#[derive(Clone, Debug, Default)]
pub(super) struct CMap {
    lut1: Vec<Option<String>>,
    singles2: HashMap<u16, String>,
    ranges2: Vec<Range2>,
    singles_other: HashMap<Vec<u8>, String>,
    ranges_other: Vec<RangeOther>,
    single_seq_other: HashMap<Vec<u8>, u32>,
    key_lens: Vec<usize>,
}

struct Builder {
    lut1: Vec<Option<String>>,
    singles2: HashMap<u16, (String, u32)>,
    ranges2: Vec<RawRange2>,
    singles_other: HashMap<Vec<u8>, (String, u32)>,
    ranges_other: Vec<RangeOther>,
    other_lens: Vec<usize>,
    seq: u32,
}

impl Builder {
    fn new() -> Self {
        Self {
            lut1: Vec::new(),
            singles2: HashMap::new(),
            ranges2: Vec::new(),
            singles_other: HashMap::new(),
            ranges_other: Vec::new(),
            other_lens: Vec::new(),
            seq: 0,
        }
    }

    fn next_seq(&mut self) -> u32 {
        let current = self.seq;
        self.seq = self.seq.saturating_add(1);
        current
    }

    fn insert_lut1(&mut self, key: u8, text: String) {
        if self.lut1.is_empty() {
            self.lut1.resize(256, None);
        }
        if let Some(slot) = self.lut1.get_mut(usize::from(key)) {
            *slot = Some(text);
        }
    }

    fn insert_single(&mut self, key: Vec<u8>, text: String, seq: u32) {
        match *key.as_slice() {
            [byte] => self.insert_lut1(byte, text),
            [b0, b1] => {
                self.singles2
                    .insert(u16::from_be_bytes([b0, b1]), (text, seq));
            }
            _ => {
                let key_len = key.len();
                if !self.other_lens.contains(&key_len) {
                    self.other_lens.push(key_len);
                }
                self.singles_other.insert(key, (text, seq));
            }
        }
    }

    fn insert_range(&mut self, start: Vec<u8>, end: Vec<u8>, mut dst: Vec<u8>, span: usize) {
        let seq = self.next_seq();
        if start.len() == 1 && end.len() == 1 {
            let Some(&s0) = start.first() else {
                return;
            };
            let mut key = s0;
            for _ in 0..span {
                let mut text = String::new();
                push_utf16be(&dst, &mut text);
                self.insert_lut1(key, text);
                key = key.wrapping_add(1);
                increment_bytes(&mut dst);
            }
            return;
        }
        if let (&[s0, s1], &[e0, e1], &[d0, d1]) =
            (start.as_slice(), end.as_slice(), dst.as_slice())
        {
            self.ranges2.push(RawRange2 {
                start: u16::from_be_bytes([s0, s1]),
                end: u16::from_be_bytes([e0, e1]),
                dst: u16::from_be_bytes([d0, d1]),
                seq,
            });
            return;
        }
        let key_len = start.len();
        if !self.other_lens.contains(&key_len) {
            self.other_lens.push(key_len);
        }
        self.ranges_other.push(RangeOther {
            start,
            end,
            dst,
            seq,
        });
    }

    fn finish(mut self) -> Option<CMap> {
        let ranges2 = flatten_ranges2(&self.ranges2);
        let mut singles2 = HashMap::new();
        for (cid, (text, seq)) in self.singles2 {
            let key = cid.to_be_bytes();
            let overridden = self
                .ranges2
                .iter()
                .any(|r| cid >= r.start && cid <= r.end && r.seq > seq)
                || self.ranges_other.iter().any(|r| {
                    r.start.len() == 2
                        && key.as_slice() >= r.start.as_slice()
                        && key.as_slice() <= r.end.as_slice()
                        && r.seq > seq
                });
            if !overridden {
                singles2.insert(cid, text);
            }
        }
        let mut singles_other = HashMap::new();
        let mut single_seq_other = HashMap::new();
        let keep_seq = !self.ranges_other.is_empty();
        for (key, (text, seq)) in self.singles_other {
            if keep_seq {
                single_seq_other.insert(key.clone(), seq);
            }
            singles_other.insert(key, text);
        }
        self.ranges_other.sort_by(|a, b| {
            a.start
                .len()
                .cmp(&b.start.len())
                .then_with(|| a.start.cmp(&b.start))
        });
        let mut key_lens = self.other_lens;
        if !self.lut1.is_empty() {
            key_lens.push(1);
        }
        if !singles2.is_empty() || !ranges2.is_empty() {
            key_lens.push(2);
        }
        if key_lens.is_empty() {
            return None;
        }
        key_lens.sort_unstable_by(|a, b| b.cmp(a));
        key_lens.dedup();
        Some(CMap {
            lut1: self.lut1,
            singles2,
            ranges2,
            singles_other,
            ranges_other: self.ranges_other,
            single_seq_other,
            key_lens,
        })
    }
}

fn flatten_ranges2(raw: &[RawRange2]) -> Vec<Range2> {
    if raw.is_empty() {
        return Vec::new();
    }
    let mut bounds = Vec::with_capacity(raw.len().saturating_mul(2));
    for r in raw {
        bounds.push(u32::from(r.start));
        bounds.push(u32::from(r.end) + 1);
    }
    bounds.sort_unstable();
    bounds.dedup();
    let mut out: Vec<Range2> = Vec::new();
    for pair in bounds.windows(2) {
        let [lo, hi] = *pair else {
            continue;
        };
        if lo >= hi {
            continue;
        }
        let mut winner: Option<&RawRange2> = None;
        for r in raw {
            if u32::from(r.start) <= lo
                && lo <= u32::from(r.end)
                && winner.is_none_or(|best| r.seq > best.seq)
            {
                winner = Some(r);
            }
        }
        let Some(r) = winner else {
            continue;
        };
        let Some(seg_start) = u16::try_from(lo).ok() else {
            continue;
        };
        let Some(seg_end) = u16::try_from(hi - 1).ok() else {
            continue;
        };
        let seg_dst = r.dst.wrapping_add(seg_start - r.start);
        if let Some(last) = out.last_mut()
            && last.end.checked_add(1) == Some(seg_start)
            && last.dst.wrapping_add(last.end - last.start).wrapping_add(1) == seg_dst
        {
            last.end = seg_end;
        } else {
            out.push(Range2 {
                start: seg_start,
                end: seg_end,
                dst: seg_dst,
            });
        }
    }
    out
}

fn push_utf16be_u16(code: u16, out: &mut String) {
    out.push(char::from_u32(u32::from(code)).unwrap_or('\u{FFFD}'));
}

fn push_utf16be(bytes: &[u8], out: &mut String) {
    let (pairs, _) = bytes.as_chunks::<2>();
    if pairs.is_empty() {
        out.extend(bytes.iter().copied().map(char::from));
        return;
    }
    let units = pairs.iter().map(|&pair| u16::from_be_bytes(pair));
    out.extend(char::decode_utf16(units).map(|ch| ch.unwrap_or('\u{FFFD}')));
}

fn increment_bytes(bytes: &mut [u8]) {
    for byte in bytes.iter_mut().rev() {
        let (next, overflow) = byte.overflowing_add(1);
        *byte = next;
        if !overflow {
            break;
        }
    }
}

fn add_offset_be(base: &[u8], offset: usize, out: &mut Vec<u8>) {
    out.clear();
    out.extend_from_slice(base);
    let mut carry = offset;
    for byte in out.iter_mut().rev() {
        if carry == 0 {
            break;
        }
        let sum = usize::from(*byte) + (carry & 0xFF);
        *byte = u8::try_from(sum & 0xFF).unwrap_or(0);
        carry = (carry >> 8) + (sum >> 8);
    }
}

fn key_offset(start: &[u8], key: &[u8]) -> Option<usize> {
    if start.len() != key.len() || key < start {
        return None;
    }
    let mut diff: usize = 0;
    for (&s, &k) in start.iter().zip(key.iter()) {
        diff = diff.checked_mul(256)?.checked_add(usize::from(k))?;
        diff = diff.checked_sub(usize::from(s))?;
    }
    Some(diff)
}

fn range_span(start: &[u8], end: &[u8]) -> Option<usize> {
    if start.len() != end.len() || start > end {
        return None;
    }
    let mut diff: usize = 0;
    for (s, e) in start.iter().zip(end.iter()) {
        diff = diff.checked_mul(256)?.checked_add(usize::from(*e))?;
        diff = diff.checked_sub(usize::from(*s))?;
        if diff >= MAX_RANGE_LEN {
            return None;
        }
    }
    diff.checked_add(1)
}

fn read_hex_token(cursor: &mut Cursor<'_>) -> Option<Vec<u8>> {
    cursor.skip_ws();
    if cursor.peek() != Some(b'<') || cursor.starts_with(b"<<") {
        return None;
    }
    cursor.read_hex_str()
}

fn parse_bfchar(cursor: &mut Cursor<'_>, builder: &mut Builder) {
    loop {
        cursor.skip_ws();
        if cursor.peek().is_none() {
            break;
        }
        if cursor.peek() == Some(b'<') && !cursor.starts_with(b"<<") {
            let Some(src) = read_hex_token(cursor) else {
                break;
            };
            let Some(dst) = read_hex_token(cursor) else {
                break;
            };
            if !src.is_empty() && !dst.is_empty() {
                let mut text = String::new();
                push_utf16be(&dst, &mut text);
                let seq = builder.next_seq();
                builder.insert_single(src, text, seq);
            }
            continue;
        }
        let Some(word) = cursor.read_word() else {
            cursor.pos += 1;
            continue;
        };
        if word == b"endbfchar" {
            break;
        }
    }
}

fn parse_bfrange_array(cursor: &mut Cursor<'_>, start: &[u8], end: &[u8], builder: &mut Builder) {
    cursor.pos += 1;
    let Some(span) = range_span(start, end) else {
        while let Some(byte) = cursor.peek() {
            cursor.pos += 1;
            if byte == b']' {
                break;
            }
        }
        return;
    };
    let mut key = start.to_vec();
    let mut index: usize = 0;
    loop {
        cursor.skip_ws();
        match cursor.peek() {
            Some(b']') => {
                cursor.pos += 1;
                break;
            }
            Some(b'<') if !cursor.starts_with(b"<<") => {
                let Some(dst) = cursor.read_hex_str() else {
                    break;
                };
                if index < span {
                    if !dst.is_empty() {
                        let mut text = String::new();
                        push_utf16be(&dst, &mut text);
                        let seq = builder.next_seq();
                        builder.insert_single(key.clone(), text, seq);
                    }
                    increment_bytes(&mut key);
                    index += 1;
                }
            }
            Some(_) => cursor.pos += 1,
            None => break,
        }
    }
}

fn parse_bfrange(cursor: &mut Cursor<'_>, builder: &mut Builder) {
    loop {
        cursor.skip_ws();
        if cursor.peek().is_none() {
            break;
        }
        if cursor.peek() == Some(b'<') && !cursor.starts_with(b"<<") {
            let Some(start) = read_hex_token(cursor) else {
                break;
            };
            let Some(end) = read_hex_token(cursor) else {
                break;
            };
            cursor.skip_ws();
            if cursor.peek() == Some(b'[') {
                parse_bfrange_array(cursor, &start, &end, builder);
                continue;
            }
            let Some(dst) = read_hex_token(cursor) else {
                break;
            };
            let Some(span) = range_span(&start, &end) else {
                continue;
            };
            builder.insert_range(start, end, dst, span);
            continue;
        }
        let Some(word) = cursor.read_word() else {
            cursor.pos += 1;
            continue;
        };
        if word == b"endbfrange" {
            break;
        }
    }
}

impl CMap {
    pub(super) fn parse(data: &[u8]) -> Option<Self> {
        let mut cursor = Cursor::new(data, 0);
        let mut builder = Builder::new();
        while let Some(byte) = {
            cursor.skip_ws();
            cursor.peek()
        } {
            match byte {
                b'<' if cursor.starts_with(b"<<") => cursor.pos += 2,
                b'<' => {
                    let _skipped = cursor.read_hex_str();
                }
                b'(' => {
                    let _skipped = cursor.read_literal_str();
                }
                b'/' => {
                    let _skipped = cursor.read_name();
                }
                b'[' | b']' | b'{' | b'}' | b')' | b'>' => cursor.pos += 1,
                _ => {
                    let Some(word) = cursor.read_word() else {
                        cursor.pos += 1;
                        continue;
                    };
                    match word {
                        b"beginbfchar" => parse_bfchar(&mut cursor, &mut builder),
                        b"beginbfrange" => parse_bfrange(&mut cursor, &mut builder),
                        _ => {}
                    }
                }
            }
        }
        builder.finish()
    }

    fn lookup_other(&self, key: &[u8], out: &mut String, scratch: &mut Vec<u8>) -> bool {
        let single_hit = self.singles_other.get(key);
        let single_seq = self.single_seq_other.get(key).copied();
        let mut best_range: Option<&RangeOther> = None;
        for r in &self.ranges_other {
            if r.start.len() == key.len()
                && key >= r.start.as_slice()
                && key <= r.end.as_slice()
                && best_range.is_none_or(|b| r.seq > b.seq)
            {
                best_range = Some(r);
            }
        }
        if let Some(r) = best_range
            && single_seq.is_none_or(|s| r.seq > s)
            && let Some(off) = key_offset(&r.start, key)
        {
            add_offset_be(&r.dst, off, scratch);
            push_utf16be(scratch, out);
            return true;
        }
        if let Some(text) = single_hit {
            out.push_str(text);
            return true;
        }
        false
    }

    pub(super) fn decode(&self, bytes: &[u8]) -> String {
        let mut out = String::with_capacity(bytes.len());
        let mut scratch = Vec::new();
        let mut pos: usize = 0;
        let fallback_step = self.key_lens.last().copied().unwrap_or(1);
        while pos < bytes.len() {
            let mut matched = false;
            for &len in &self.key_lens {
                let Some(key) = bytes.get(pos..pos.saturating_add(len)) else {
                    continue;
                };
                match *key {
                    [b] => {
                        if let Some(text) = self.lut1.get(usize::from(b)).and_then(Option::as_deref)
                        {
                            out.push_str(text);
                            pos += 1;
                            matched = true;
                            break;
                        }
                    }
                    [b0, b1] => {
                        let cid = u16::from_be_bytes([b0, b1]);
                        if !self.singles2.is_empty()
                            && let Some(text) = self.singles2.get(&cid)
                        {
                            out.push_str(text);
                            pos += 2;
                            matched = true;
                            break;
                        }
                        if !self.ranges2.is_empty() {
                            let idx = self.ranges2.partition_point(|r| r.end < cid);
                            if let Some(r) = self.ranges2.get(idx)
                                && cid >= r.start
                            {
                                push_utf16be_u16(r.dst.wrapping_add(cid - r.start), &mut out);
                                pos += 2;
                                matched = true;
                                break;
                            }
                        }
                        if !self.ranges_other.is_empty()
                            && self.lookup_other(key, &mut out, &mut scratch)
                        {
                            pos += 2;
                            matched = true;
                            break;
                        }
                    }
                    _ => {
                        if self.lookup_other(key, &mut out, &mut scratch) {
                            pos += len;
                            matched = true;
                            break;
                        }
                    }
                }
            }
            if !matched {
                if fallback_step == 2
                    && let Some(pair) = bytes.get(pos..pos.saturating_add(2))
                {
                    push_utf16be(pair, &mut out);
                    pos += 2;
                } else if let Some(&byte) = bytes.get(pos) {
                    out.push(char::from(byte));
                    pos += 1;
                } else {
                    break;
                }
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "cmap.test.rs"]
mod tests;
