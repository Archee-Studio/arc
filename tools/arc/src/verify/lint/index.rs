use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

const FX_K: u64 = 0x517c_c1b7_2722_0a95;

#[derive(Default)]
pub(super) struct FxHasher(u64);

impl FxHasher {
    fn mix(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(FX_K);
    }
}

impl Hasher for FxHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let (chunks, remainder) = bytes.as_chunks::<8>();
        for &arr in chunks {
            self.mix(u64::from_ne_bytes(arr));
        }
        for &byte in remainder {
            self.mix(u64::from(byte));
        }
    }

    fn write_usize(&mut self, value: usize) {
        self.mix(u64::try_from(value).unwrap_or(0));
    }

    fn write_u64(&mut self, value: u64) {
        self.mix(value);
    }
}

pub(super) type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;
pub(super) type FastSet<K> = HashSet<K, BuildHasherDefault<FxHasher>>;

pub(super) struct LineIndex {
    newlines: Vec<usize>,
}

impl LineIndex {
    pub(super) fn new(text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut newlines = Vec::with_capacity(bytes.len() / 32 + 4);
        let mut offset = 0usize;
        let nl_word = 0x0a0a_0a0a_0a0a_0a0au64;
        let ones = 0x0101_0101_0101_0101u64;
        let highs = 0x8080_8080_8080_8080u64;
        let (chunks, remainder) = bytes.as_chunks::<8>();
        for &arr in chunks {
            let word = u64::from_le_bytes(arr);
            let xor = word ^ nl_word;
            let mut mask = xor.wrapping_sub(ones) & !xor & highs;
            while mask != 0 {
                let pos = usize::try_from(mask.trailing_zeros() / 8).unwrap_or(0);
                newlines.push(offset + pos);
                mask &= mask - 1;
            }
            offset += 8;
        }
        for (i, &byte) in remainder.iter().enumerate() {
            if byte == b'\n' {
                newlines.push(offset + i);
            }
        }
        Self { newlines }
    }

    pub(super) fn line_count(&self) -> usize {
        self.newlines.len() + 1
    }

    pub(super) fn line_at(&self, text: &str, offset: usize) -> usize {
        if offset > text.len() || !text.is_char_boundary(offset) {
            return 1;
        }
        self.newlines.partition_point(|&pos| pos < offset) + 1
    }
}

pub(super) struct LineBitSet {
    words: Vec<u64>,
}

impl LineBitSet {
    pub(super) fn with_max_line(max_line: usize) -> Self {
        Self {
            words: vec![0u64; max_line / 64 + 1],
        }
    }

    pub(super) fn insert(&mut self, line: usize) {
        if let Some(word) = self.words.get_mut(line / 64) {
            *word |= 1u64 << (line % 64);
        }
    }

    pub(super) fn contains(&self, line: usize) -> bool {
        self.words
            .get(line / 64)
            .is_some_and(|&word| (word & (1u64 << (line % 64))) != 0)
    }
}
