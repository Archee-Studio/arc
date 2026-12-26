use super::{CompiledBranch, NodeSlot};

struct DegBuckets {
    head: Vec<usize>,
    next: Vec<usize>,
    prev: Vec<usize>,
    min_deg: usize,
    sentinel: usize,
}

impl DegBuckets {
    fn new(n: usize, deg: &[usize]) -> Self {
        let sentinel = n;
        let mut head = vec![sentinel; n + 1];
        let mut next = vec![sentinel; n];
        let mut prev = vec![sentinel; n];
        let mut min_deg = n;
        for (u, &d) in deg.iter().enumerate() {
            let h = head.get(d).copied().unwrap_or(sentinel);
            if let Some(slot) = next.get_mut(u) {
                *slot = h;
            }
            if let Some(slot) = prev.get_mut(u) {
                *slot = sentinel;
            }
            if h != sentinel
                && let Some(slot) = prev.get_mut(h)
            {
                *slot = u;
            }
            if let Some(slot) = head.get_mut(d) {
                *slot = u;
            }
            if d < min_deg {
                min_deg = d;
            }
        }
        Self {
            head,
            next,
            prev,
            min_deg,
            sentinel,
        }
    }

    fn pop_min(&mut self) -> Option<usize> {
        while self.min_deg <= self.sentinel {
            if let Some(&h) = self.head.get(self.min_deg)
                && h != self.sentinel
            {
                let nh = self.next.get(h).copied().unwrap_or(self.sentinel);
                if let Some(slot) = self.head.get_mut(self.min_deg) {
                    *slot = nh;
                }
                if nh != self.sentinel
                    && let Some(slot) = self.prev.get_mut(nh)
                {
                    *slot = self.sentinel;
                }
                return Some(h);
            }
            self.min_deg += 1;
        }
        None
    }

    fn remove(&mut self, v: usize, old_d: usize) {
        let p = self.prev.get(v).copied().unwrap_or(self.sentinel);
        let nx = self.next.get(v).copied().unwrap_or(self.sentinel);
        if p != self.sentinel {
            if let Some(slot) = self.next.get_mut(p) {
                *slot = nx;
            }
        } else if let Some(slot) = self.head.get_mut(old_d) {
            *slot = nx;
        }
        if nx != self.sentinel
            && let Some(slot) = self.prev.get_mut(nx)
        {
            *slot = p;
        }
    }

    fn push(&mut self, v: usize, new_d: usize) {
        let h = self.head.get(new_d).copied().unwrap_or(self.sentinel);
        if let Some(slot) = self.next.get_mut(v) {
            *slot = h;
        }
        if let Some(slot) = self.prev.get_mut(v) {
            *slot = self.sentinel;
        }
        if h != self.sentinel
            && let Some(slot) = self.prev.get_mut(h)
        {
            *slot = v;
        }
        if let Some(slot) = self.head.get_mut(new_d) {
            *slot = v;
        }
        if new_d < self.min_deg {
            self.min_deg = new_d;
        }
    }
}

pub(super) fn minimum_degree_order(n: usize, branches: &[CompiledBranch]) -> Vec<usize> {
    if n == 0 {
        return Vec::new();
    }
    let words = n.div_ceil(64);
    let mut adj_bits = vec![0u64; n * words];
    let mut deg = vec![0usize; n];
    for branch in branches {
        if let (NodeSlot::Free(u), NodeSlot::Free(v)) = (branch.from, branch.to)
            && u != v
        {
            let bit_v = 1u64 << (v & 63);
            if let Some(word) = adj_bits.get_mut(u * words + (v >> 6))
                && (*word & bit_v) == 0
            {
                *word |= bit_v;
                if let Some(d) = deg.get_mut(u) {
                    *d += 1;
                }
            }
            let bit_u = 1u64 << (u & 63);
            if let Some(word) = adj_bits.get_mut(v * words + (u >> 6))
                && (*word & bit_u) == 0
            {
                *word |= bit_u;
                if let Some(d) = deg.get_mut(v) {
                    *d += 1;
                }
            }
        }
    }
    let mut active = vec![1u8; n];
    let mut perm = Vec::with_capacity(n);
    let mut nbrs = Vec::with_capacity(64);
    let mut buckets = DegBuckets::new(n, &deg);
    for _ in 0..n {
        let Some(best) = buckets.pop_min() else {
            break;
        };
        if let Some(flag) = active.get_mut(best) {
            *flag = 0;
        }
        perm.push(best);
        nbrs.clear();
        let base_b = best * words;
        for w in 0..words {
            let mut mask = adj_bits.get(base_b + w).copied().unwrap_or(0);
            while mask != 0 {
                let tz = usize::try_from(mask.trailing_zeros()).unwrap_or(0);
                let v = (w << 6) + tz;
                if active.get(v).copied().unwrap_or(0) == 1 {
                    nbrs.push(v);
                }
                mask &= mask - 1;
            }
        }
        if let [single] = nbrs.as_slice() {
            let v = *single;
            let old_d = deg.get(v).copied().unwrap_or(0);
            buckets.remove(v, old_d);
            if let Some(word) = adj_bits.get_mut(v * words + (best >> 6)) {
                *word &= !(1u64 << (best & 63));
            }
            let new_d = old_d.saturating_sub(1);
            if let Some(d) = deg.get_mut(v) {
                *d = new_d;
            }
            buckets.push(v, new_d);
        } else {
            for &v in &nbrs {
                let old_d = deg.get(v).copied().unwrap_or(0);
                buckets.remove(v, old_d);
                let base_v = v * words;
                let mut new_d = 0usize;
                for w in 0..words {
                    let b_word = adj_bits.get(base_b + w).copied().unwrap_or(0);
                    let v_word = adj_bits.get(base_v + w).copied().unwrap_or(0);
                    let mut val = v_word | b_word;
                    if (best >> 6) == w {
                        val &= !(1u64 << (best & 63));
                    }
                    if (v >> 6) == w {
                        val &= !(1u64 << (v & 63));
                    }
                    if let Some(slot) = adj_bits.get_mut(base_v + w) {
                        *slot = val;
                    }
                    new_d += usize::try_from(val.count_ones()).unwrap_or(0);
                }
                if let Some(d) = deg.get_mut(v) {
                    *d = new_d;
                }
                buckets.push(v, new_d);
            }
        }
        if let Some(row) = adj_bits.get_mut(base_b..base_b + words) {
            row.fill(0);
        }
    }
    perm
}
