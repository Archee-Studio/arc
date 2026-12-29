use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

pub(crate) use crate::ink::flat::P2;
use crate::project::part::ring::index::Index;
use crate::project::part::ring::weigh::{leader_cost_memo, seg_penalty};
use crate::project::part::ring::{Field, Pick, Side};

const MAX_CACHE: usize = 65_536;

#[derive(Default)]
pub(crate) struct FastHash(u64);

impl Hasher for FastHash {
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

    fn write_usize(&mut self, value: usize) {
        let v = u64::try_from(value).unwrap_or(u64::MAX);
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

pub(crate) type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHash>>;
pub(crate) type SegKey = [u64; 4];

fn seg_key(a: P2, b: P2) -> SegKey {
    [a.x.to_bits(), a.y.to_bits(), b.x.to_bits(), b.y.to_bits()]
}

#[derive(Default)]
pub(crate) struct Memo<'a> {
    base: Option<&'a FastMap<SegKey, f64>>,
    local: FastMap<SegKey, f64>,
}

impl<'a> Memo<'a> {
    pub(crate) fn with_base(base: &'a FastMap<SegKey, f64>) -> Self {
        Self {
            base: Some(base),
            local: FastMap::default(),
        }
    }

    pub(crate) fn penalty(&mut self, a: P2, b: P2, index: &Index<'_>) -> f64 {
        let key = seg_key(a, b);
        if let Some(&val) = self.base.and_then(|map| map.get(&key)) {
            return val;
        }
        if let Some(&val) = self.local.get(&key) {
            return val;
        }
        let val = seg_penalty((a, b), index);
        if self.local.len() < MAX_CACHE {
            self.local.insert(key, val);
        }
        val
    }

    pub(crate) fn into_local(self) -> FastMap<SegKey, f64> {
        self.local
    }
}

pub(crate) fn merge_into(dst: &mut FastMap<SegKey, f64>, src: FastMap<SegKey, f64>) {
    if dst.len() >= MAX_CACHE {
        return;
    }
    let room = MAX_CACHE - dst.len();
    for (k, v) in src.into_iter().take(room) {
        dst.entry(k).or_insert(v);
    }
}

pub(crate) type HitKey = ([u64; 6], usize, u8);

#[derive(Default)]
pub(crate) struct HitCache {
    map: FastMap<HitKey, usize>,
}

impl HitCache {
    pub(crate) fn get_or(&mut self, key: HitKey, compute: impl FnOnce() -> usize) -> usize {
        if let Some(&val) = self.map.get(&key) {
            return val;
        }
        let val = compute();
        if self.map.len() < MAX_CACHE {
            self.map.insert(key, val);
        }
        val
    }
}

pub(crate) fn best_tips(
    picks: &[Pick<'_>],
    open: &[Side],
    field: &Field<'_>,
    index: &Index<'_>,
    memo: &mut Memo<'_>,
) -> Vec<[Option<P2>; 4]> {
    picks
        .iter()
        .map(|pick| {
            let mut row = [None; 4];
            for &side in open {
                let mut chosen: Option<(f64, P2)> = None;
                for tip in &pick.wish.tips {
                    let c = leader_cost_memo(
                        field,
                        tip,
                        field.straight(side, tip.at),
                        pick.form,
                        side,
                        index,
                        memo,
                    );
                    if chosen.is_none_or(|(b, _)| c < b) {
                        chosen = Some((c, tip.at));
                    }
                }
                if let Some(slot) = row.get_mut(side.slot()) {
                    *slot = chosen.map(|(_, tip)| tip);
                }
            }
            row
        })
        .collect()
}
