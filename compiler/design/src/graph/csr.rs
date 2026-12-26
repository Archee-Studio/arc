use std::collections::{BTreeSet, HashMap};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct CsrGraph {
    names: Vec<String>,
    fwd_offsets: Vec<u32>,
    fwd_edges: Vec<u32>,
    rev_offsets: Vec<u32>,
    rev_edges: Vec<u32>,
}

pub(super) struct CsrBuilder {
    ids: HashMap<String, u32>,
    names: Vec<String>,
    edges: Vec<(u32, u32)>,
}

impl CsrBuilder {
    pub(super) fn new() -> Self {
        Self {
            ids: HashMap::new(),
            names: Vec::new(),
            edges: Vec::new(),
        }
    }

    pub(super) fn intern(&mut self, name: &str) -> u32 {
        if let Some(&id) = self.ids.get(name) {
            return id;
        }
        let id = u32::try_from(self.names.len()).unwrap_or(u32::MAX);
        let owned = name.to_owned();
        self.ids.insert(owned.clone(), id);
        self.names.push(owned);
        id
    }

    pub(super) fn name_of(&self, id: u32) -> Option<&str> {
        let idx = usize::try_from(id).ok()?;
        self.names.get(idx).map(String::as_str)
    }

    pub(super) fn add_edge(&mut self, from: u32, to: u32) {
        if from != to {
            self.edges.push((from, to));
        }
    }

    pub(super) fn finish(self) -> CsrGraph {
        self.finish_with_map().0
    }

    pub(super) fn finish_with_map(self) -> (CsrGraph, Vec<u32>) {
        let n = self.names.len();
        if n == 0 {
            return (CsrGraph::default(), Vec::new());
        }
        let mut perm: Vec<usize> = (0..n).collect();
        perm.sort_unstable_by(|&a, &b| {
            let sa = self.names.get(a).map_or("", String::as_str);
            let sb = self.names.get(b).map_or("", String::as_str);
            sa.cmp(sb)
        });
        let mut inv_perm = vec![0u32; n];
        let mut sorted_names = Vec::with_capacity(n);
        let mut raw_names = self.names;
        for (new_idx, &old_idx) in perm.iter().enumerate() {
            if let (Some(inv_slot), Ok(nid)) = (inv_perm.get_mut(old_idx), u32::try_from(new_idx)) {
                *inv_slot = nid;
            }
            if let Some(name_slot) = raw_names.get_mut(old_idx) {
                sorted_names.push(std::mem::take(name_slot));
            }
        }
        let edges = remap_and_dedup_edges(self.edges, &inv_perm);
        let (fwd_offsets, fwd_edges, rev_offsets, rev_edges) = build_adj_csr(n, edges);
        (
            CsrGraph {
                names: sorted_names,
                fwd_offsets,
                fwd_edges,
                rev_offsets,
                rev_edges,
            },
            inv_perm,
        )
    }
}

fn remap_and_dedup_edges(raw: Vec<(u32, u32)>, inv_perm: &[u32]) -> Vec<(u32, u32)> {
    let mut edges = Vec::with_capacity(raw.len());
    for (u_old, v_old) in raw {
        let u = usize::try_from(u_old)
            .ok()
            .and_then(|i| inv_perm.get(i).copied())
            .unwrap_or(0);
        let v = usize::try_from(v_old)
            .ok()
            .and_then(|i| inv_perm.get(i).copied())
            .unwrap_or(0);
        if u != v {
            edges.push((u, v));
        }
    }
    edges.sort_unstable();
    edges.dedup();
    edges
}

fn build_adj_csr(n: usize, edges: Vec<(u32, u32)>) -> (Vec<u32>, Vec<u32>, Vec<u32>, Vec<u32>) {
    let m = edges.len();
    let mut fwd_offsets = vec![0u32; n.saturating_add(1)];
    let mut rev_offsets = vec![0u32; n.saturating_add(1)];
    for &(u, v) in &edges {
        if let Some(slot) = usize::try_from(u)
            .ok()
            .and_then(|i| fwd_offsets.get_mut(i.saturating_add(1)))
        {
            *slot = slot.saturating_add(1);
        }
        if let Some(slot) = usize::try_from(v)
            .ok()
            .and_then(|i| rev_offsets.get_mut(i.saturating_add(1)))
        {
            *slot = slot.saturating_add(1);
        }
    }
    for i in 0..n {
        let fp = fwd_offsets.get(i).copied().unwrap_or(0);
        if let Some(slot) = fwd_offsets.get_mut(i.saturating_add(1)) {
            *slot = slot.saturating_add(fp);
        }
        let rp = rev_offsets.get(i).copied().unwrap_or(0);
        if let Some(slot) = rev_offsets.get_mut(i.saturating_add(1)) {
            *slot = slot.saturating_add(rp);
        }
    }
    let mut fwd_edges = Vec::with_capacity(m);
    let mut rev_edges = vec![0u32; m];
    let mut rev_cursor = rev_offsets.get(..n).map_or_else(Vec::new, <[u32]>::to_vec);
    for (u, v) in edges {
        fwd_edges.push(v);
        if let Some(pos_ref) = usize::try_from(v)
            .ok()
            .and_then(|vi| rev_cursor.get_mut(vi))
        {
            let pos = usize::try_from(*pos_ref).unwrap_or(0);
            if let Some(slot) = rev_edges.get_mut(pos) {
                *slot = u;
            }
            *pos_ref = pos_ref.saturating_add(1);
        }
    }
    (fwd_offsets, fwd_edges, rev_offsets, rev_edges)
}

pub(super) fn build_csr_from_ids(fcount: usize, owner_of_item: &[u32]) -> (Vec<u32>, Vec<u32>) {
    let mut offsets = vec![0u32; fcount.saturating_add(1)];
    for &fid in owner_of_item {
        if let Some(slot) = usize::try_from(fid)
            .ok()
            .and_then(|i| offsets.get_mut(i.saturating_add(1)))
        {
            *slot = slot.saturating_add(1);
        }
    }
    for i in 0..fcount {
        let prev = offsets.get(i).copied().unwrap_or(0);
        if let Some(slot) = offsets.get_mut(i.saturating_add(1)) {
            *slot = slot.saturating_add(prev);
        }
    }
    let mut ids = vec![0u32; owner_of_item.len()];
    let mut cursor = offsets.get(..fcount).map_or_else(Vec::new, <[u32]>::to_vec);
    for (pid, &fid) in owner_of_item.iter().enumerate() {
        if let (Some(pos_ref), Ok(pid_u32)) = (
            usize::try_from(fid).ok().and_then(|i| cursor.get_mut(i)),
            u32::try_from(pid),
        ) {
            let pos = usize::try_from(*pos_ref).unwrap_or(0);
            if let Some(slot) = ids.get_mut(pos) {
                *slot = pid_u32;
            }
            *pos_ref = pos_ref.saturating_add(1);
        }
    }
    (offsets, ids)
}

pub(super) fn slice_csr<'a>(offsets: &[u32], items: &'a [u32], id: u32) -> &'a [u32] {
    let Ok(idx) = usize::try_from(id) else {
        return &[];
    };
    let start = offsets
        .get(idx)
        .copied()
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(0);
    let end = offsets
        .get(idx.saturating_add(1))
        .copied()
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(0);
    items.get(start..end).unwrap_or(&[])
}

fn mark_bit(words: &mut [u64], id: u32) -> bool {
    let Ok(idx) = usize::try_from(id) else {
        return false;
    };
    let word_idx = idx / 64;
    let bit_idx = u32::try_from(idx % 64).unwrap_or(0);
    let mask = 1u64.wrapping_shl(bit_idx);
    let Some(word) = words.get_mut(word_idx) else {
        return false;
    };
    if (*word & mask) != 0 {
        return false;
    }
    *word |= mask;
    true
}

impl CsrGraph {
    pub(super) fn names(&self) -> &[String] {
        &self.names
    }

    pub(super) fn len(&self) -> usize {
        self.names.len()
    }

    pub(super) fn id_of(&self, name: &str) -> Option<u32> {
        let idx = self.names.binary_search_by(|s| s.as_str().cmp(name)).ok()?;
        u32::try_from(idx).ok()
    }

    pub(super) fn name_of(&self, id: u32) -> Option<&str> {
        let idx = usize::try_from(id).ok()?;
        self.names.get(idx).map(String::as_str)
    }

    pub(super) fn fwd_set_by_id(&self, id: u32) -> BTreeSet<String> {
        slice_csr(&self.fwd_offsets, &self.fwd_edges, id)
            .iter()
            .filter_map(|&nid| self.name_of(nid).map(str::to_owned))
            .collect()
    }

    pub(super) fn fwd_set(&self, name: &str) -> BTreeSet<String> {
        self.id_of(name)
            .map_or_else(BTreeSet::new, |id| self.fwd_set_by_id(id))
    }

    pub(super) fn closure_rev_by_id(&self, start: u32) -> BTreeSet<String> {
        let n = self.names.len();
        let word_count = n.saturating_add(63) / 64;
        let mut visited = vec![0u64; word_count];
        let mut queue = Vec::new();
        if mark_bit(&mut visited, start) {
            queue.push(start);
        }
        let mut head = 0usize;
        while let Some(&u) = queue.get(head) {
            head = head.saturating_add(1);
            for &v in slice_csr(&self.rev_offsets, &self.rev_edges, u) {
                if mark_bit(&mut visited, v) {
                    queue.push(v);
                }
            }
        }
        queue.sort_unstable();
        queue
            .into_iter()
            .filter_map(|nid| self.name_of(nid).map(str::to_owned))
            .collect()
    }

    pub(super) fn closure_rev(&self, name: &str) -> BTreeSet<String> {
        self.id_of(name)
            .map_or_else(BTreeSet::new, |id| self.closure_rev_by_id(id))
    }

    pub(super) fn topo_waves(&self) -> Result<Vec<Vec<String>>, Vec<String>> {
        let n = self.names.len();
        if n == 0 {
            return Ok(Vec::new());
        }
        let mut deg = vec![0u32; n];
        let mut ready = Vec::new();
        let mut next_ready = Vec::new();
        for i in 0..n {
            let start = self.fwd_offsets.get(i).copied().unwrap_or(0);
            let end = self
                .fwd_offsets
                .get(i.saturating_add(1))
                .copied()
                .unwrap_or(0);
            let count = end.saturating_sub(start);
            if let Some(slot) = deg.get_mut(i) {
                *slot = count;
            }
            if count == 0
                && let Ok(id) = u32::try_from(i)
            {
                ready.push(id);
            }
        }
        let mut waves = Vec::new();
        let mut seen = 0usize;
        while !ready.is_empty() {
            let mut wave = Vec::with_capacity(ready.len());
            for &u in &ready {
                seen = seen.saturating_add(1);
                if let Some(name) = self.name_of(u) {
                    wave.push(name.to_owned());
                }
                for &v in slice_csr(&self.rev_offsets, &self.rev_edges, u) {
                    if let Some(slot) = usize::try_from(v).ok().and_then(|vi| deg.get_mut(vi)) {
                        *slot = slot.saturating_sub(1);
                        if *slot == 0 {
                            next_ready.push(v);
                        }
                    }
                }
            }
            waves.push(wave);
            if next_ready.len() > 1 {
                next_ready.sort_unstable();
            }
            std::mem::swap(&mut ready, &mut next_ready);
            next_ready.clear();
        }
        if seen != n {
            let mut stuck = Vec::new();
            for (i, &d) in deg.iter().enumerate() {
                if d > 0
                    && let Ok(id) = u32::try_from(i)
                    && let Some(name) = self.name_of(id)
                {
                    stuck.push(name.to_owned());
                }
            }
            return Err(stuck);
        }
        Ok(waves)
    }
}
