#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod disk;
mod key;

use std::collections::HashMap;
use std::sync::Arc;

use arc_solid::Trim;

use crate::eval::{Engine, Found};
use crate::ground::tested;
use crate::kind::Raw;
use crate::model::{Check, Fact, Node};
use crate::value::Value;

pub(crate) use key::{part_key, solid_key};

pub(crate) const MAX_ENTRIES: usize = 32_768;
pub(crate) const MAX_CONFIGURED_ENTRIES: usize = 262_144;
pub(crate) const ENV_MAX_ENTRIES: &str = "ARC_MEMO_CAP";

#[must_use]
pub(crate) fn configured_capacity() -> usize {
    std::env::var(ENV_MAX_ENTRIES)
        .ok()
        .and_then(|raw| raw.trim().parse::<usize>().ok())
        .map_or(MAX_ENTRIES, |cap| cap.min(MAX_CONFIGURED_ENTRIES))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Key([u8; 32]);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemoStats {
    pub hits: u64,
    pub misses: u64,
}

impl MemoStats {
    #[must_use]
    pub fn hit_rate(&self) -> f64 {
        let mut hits = self.hits;
        let mut total = self.hits.saturating_add(self.misses);
        if total == 0 {
            return 0.0;
        }
        while total > u64::from(u32::MAX) {
            hits >>= 1;
            total >>= 1;
        }
        let hits = f64::from(u32::try_from(hits).unwrap_or(u32::MAX));
        let total = f64::from(u32::try_from(total).unwrap_or(u32::MAX));
        hits / total
    }
}

#[derive(Clone)]
struct Slot<V> {
    key: Key,
    value: V,
    prev: Option<usize>,
    next: Option<usize>,
}

#[derive(Clone)]
struct Lru<V> {
    capacity: usize,
    map: HashMap<Key, usize>,
    slots: Vec<Option<Slot<V>>>,
    free: Vec<usize>,
    head: Option<usize>,
    tail: Option<usize>,
}

impl<V> Lru<V> {
    fn capacity(&self) -> usize {
        self.capacity
    }

    fn new(capacity: usize) -> Self {
        Self {
            capacity,
            map: HashMap::new(),
            slots: Vec::new(),
            free: Vec::new(),
            head: None,
            tail: None,
        }
    }

    fn len(&self) -> usize {
        self.map.len()
    }

    fn clear(&mut self) {
        self.map.clear();
        self.slots.clear();
        self.free.clear();
        self.head = None;
        self.tail = None;
    }

    fn unlink(&mut self, idx: usize) {
        let (prev, next) = match self.slots.get(idx).and_then(Option::as_ref) {
            Some(slot) => (slot.prev, slot.next),
            None => return,
        };
        if let Some(p) = prev {
            if let Some(Some(slot)) = self.slots.get_mut(p) {
                slot.next = next;
            }
        } else {
            self.head = next;
        }
        if let Some(n) = next {
            if let Some(Some(slot)) = self.slots.get_mut(n) {
                slot.prev = prev;
            }
        } else {
            self.tail = prev;
        }
        if let Some(Some(slot)) = self.slots.get_mut(idx) {
            slot.prev = None;
            slot.next = None;
        }
    }

    fn push_front(&mut self, idx: usize) {
        let old_head = self.head;
        if let Some(Some(slot)) = self.slots.get_mut(idx) {
            slot.prev = None;
            slot.next = old_head;
        }
        if let Some(h) = old_head {
            if let Some(Some(slot)) = self.slots.get_mut(h) {
                slot.prev = Some(idx);
            }
        } else {
            self.tail = Some(idx);
        }
        self.head = Some(idx);
    }

    fn get(&mut self, key: Key) -> Option<&V> {
        let idx = *self.map.get(&key)?;
        if self.head != Some(idx) {
            self.unlink(idx);
            self.push_front(idx);
        }
        self.slots.get(idx)?.as_ref().map(|slot| &slot.value)
    }

    fn insert(&mut self, key: Key, value: V) {
        if self.capacity == 0 {
            return;
        }
        if let Some(&idx) = self.map.get(&key) {
            if let Some(Some(slot)) = self.slots.get_mut(idx) {
                slot.value = value;
            }
            if self.head != Some(idx) {
                self.unlink(idx);
                self.push_front(idx);
            }
            return;
        }
        if self.map.len() >= self.capacity
            && let Some(evict) = self.tail
        {
            self.unlink(evict);
            if let Some(slot) = self.slots.get_mut(evict).and_then(Option::take) {
                self.map.remove(&slot.key);
            }
            self.free.push(evict);
        }
        let slot = Slot {
            key,
            value,
            prev: None,
            next: None,
        };
        let idx = if let Some(reuse) = self.free.pop() {
            if let Some(target) = self.slots.get_mut(reuse) {
                *target = Some(slot);
            }
            reuse
        } else {
            let idx = self.slots.len();
            self.slots.push(Some(slot));
            idx
        };
        self.map.insert(key, idx);
        self.push_front(idx);
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct CachedPart {
    pub(crate) prefix: String,
    pub(crate) file_name: String,
    pub(crate) file_id: usize,
    pub(crate) base_line: usize,
    pub(crate) base_offset: usize,
    pub(crate) node: Node,
    pub(crate) checks: Vec<Check>,
    pub(crate) overlaps: Vec<(String, String)>,
    pub(crate) bases: Vec<(String, String)>,
    pub(crate) meets: Vec<Vec<String>>,
    pub(crate) reads: Vec<(String, String)>,
    pub(crate) check_base: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct ShiftOrigin<'a> {
    pub(crate) file_name: &'a str,
    pub(crate) file_id: usize,
    pub(crate) old_line: usize,
    pub(crate) new_line: usize,
    pub(crate) old_offset: usize,
    pub(crate) new_offset: usize,
}

fn shift_usize(value: usize, old: usize, new: usize) -> usize {
    if new >= old {
        value.saturating_add(new - old)
    } else {
        value.saturating_sub(old - new)
    }
}

pub(crate) struct Restored {
    pub(crate) node: Node,
    pub(crate) checks: Vec<Check>,
    pub(crate) overlaps: Vec<(String, String)>,
    pub(crate) bases: Vec<(String, String)>,
    pub(crate) meets: Vec<Vec<String>>,
    pub(crate) reads: Vec<(String, String)>,
}

#[derive(Clone)]
pub struct PartMemo {
    keep_root: bool,
    parts: Lru<Arc<CachedPart>>,
    solids: Lru<Arc<[Raw]>>,
    stats: MemoStats,
    solid_stats: MemoStats,
    #[cfg(not(target_arch = "wasm32"))]
    disk: Option<Arc<disk::DiskCache>>,
}

impl std::fmt::Debug for PartMemo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PartMemo")
            .field("entries", &self.parts.len())
            .field("solids", &self.solids.len())
            .field("capacity", &self.parts.capacity())
            .field("stats", &self.stats)
            .field("solid_stats", &self.solid_stats)
            .finish()
    }
}

impl Default for PartMemo {
    fn default() -> Self {
        Self::new()
    }
}

impl PartMemo {
    pub(crate) fn temporary() -> Self {
        Self {
            keep_root: false,
            ..Self::default()
        }
    }

    pub(crate) fn keeps_root(&self) -> bool {
        self.keep_root
    }

    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity(configured_capacity())
    }

    #[must_use]
    pub fn with_capacity(max_entries: usize) -> Self {
        Self {
            keep_root: true,
            parts: Lru::new(max_entries),
            solids: Lru::new(max_entries),
            stats: MemoStats::default(),
            solid_stats: MemoStats::default(),
            #[cfg(not(target_arch = "wasm32"))]
            disk: None,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn with_disk_cache(dir: std::path::PathBuf, cap_bytes: u64) -> Self {
        let mut memo = Self::new();
        memo.disk = Some(Arc::new(disk::DiskCache::new(dir, cap_bytes)));
        memo
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn with_default_disk_cache() -> Self {
        let mut memo = Self::new();
        memo.disk = disk::DiskCache::open_default().map(Arc::new);
        memo
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn semantic_hash(text: &str) -> String {
        disk::semantic_sha256(text)
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn part_semantic_hash(
        part_source: &str,
        inputs_tag: &str,
        mode: disk::CacheMode,
    ) -> String {
        disk::part_semantic_sha256(part_source, inputs_tag, mode)
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn disk_stats(&self) -> Option<MemoStats> {
        self.disk.as_ref().map(|cache| cache.stats())
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn disk_info(&self) -> Option<(&std::path::Path, u64, usize, u64)> {
        self.disk.as_ref().map(|cache| {
            (
                cache.dir(),
                cache.cap_bytes(),
                cache.len(),
                cache.total_bytes(),
            )
        })
    }

    #[must_use]
    pub const fn stats(&self) -> MemoStats {
        self.stats
    }

    #[must_use]
    pub const fn solid_stats(&self) -> MemoStats {
        self.solid_stats
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.parts.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.parts.len() == 0
    }

    pub(crate) fn enabled(&self) -> bool {
        self.parts.capacity() > 0
    }

    pub fn clear(&mut self) {
        self.parts.clear();
        self.solids.clear();
        self.stats = MemoStats::default();
        self.solid_stats = MemoStats::default();
    }

    pub(crate) fn get_part(&mut self, key: Key) -> Option<Arc<CachedPart>> {
        if let Some(entry) = self.parts.get(key) {
            self.stats.hits = self.stats.hits.saturating_add(1);
            return Some(Arc::clone(entry));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(cache) = self.disk.clone() {
            let hex = disk::hex_encode(&key.0);
            if let Some(entry) = cache.get(&hex) {
                let arc = Arc::new(entry);
                self.parts.insert(key, Arc::clone(&arc));
                self.stats.hits = self.stats.hits.saturating_add(1);
                return Some(arc);
            }
        }
        self.stats.misses = self.stats.misses.saturating_add(1);
        None
    }

    pub(crate) fn put_part(&mut self, key: Key, entry: CachedPart) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(cache) = &self.disk {
            let hex = disk::hex_encode(&key.0);
            let _ignored = cache.put(&hex, &entry);
        }
        self.parts.insert(key, Arc::new(entry));
    }

    pub(crate) fn get_solid(&mut self, key: Key) -> Option<Vec<Raw>> {
        match self.solids.get(key) {
            Some(raws) => {
                self.solid_stats.hits = self.solid_stats.hits.saturating_add(1);
                Some(raws.to_vec())
            }
            None => {
                self.solid_stats.misses = self.solid_stats.misses.saturating_add(1);
                None
            }
        }
    }

    pub(crate) fn put_solid(&mut self, key: Key, raws: Vec<Raw>) {
        self.solids.insert(key, Arc::from(raws));
    }
}

pub(crate) fn cached_raws<F>(
    cache: Option<&std::cell::RefCell<PartMemo>>,
    kind: &'static str,
    fields: &[(String, Value)],
    build: F,
) -> Found<Vec<Raw>>
where
    F: FnOnce() -> Found<Vec<Raw>>,
{
    let active = cache.filter(|c| c.borrow().enabled());
    let key = active.and_then(|_| solid_key(kind, fields));
    if let Some((k, c)) = key.zip(active)
        && let Some(raws) = c.borrow_mut().get_solid(k)
    {
        return Ok(raws);
    }
    let raws = build()?;
    if let Some((k, c)) = key.zip(active) {
        c.borrow_mut().put_solid(k, raws.clone());
    }
    Ok(raws)
}

pub(crate) fn refill_under(
    engine: &Engine<'_>,
    refills: &HashMap<usize, Vec<Vec<Trim>>>,
    id: usize,
) -> bool {
    for &solid in refills.keys() {
        let mut cursor = Some(solid);
        while let Some(cur) = cursor {
            if cur == id {
                return true;
            }
            cursor = engine.scope(cur).ok().and_then(|scope| scope.home);
        }
    }
    false
}

fn in_scope(text: &str, prefix: &str) -> bool {
    text == prefix
        || text
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with(['.', ' ', '#']))
}

pub(crate) fn capture_reads(
    engine: &Engine<'_>,
    mark: usize,
    prefix: &str,
) -> Vec<(String, String)> {
    engine
        .reads
        .since(mark)
        .into_iter()
        .filter(|(key, user)| in_scope(key, prefix) && in_scope(user, prefix))
        .collect()
}

fn rebase_path(text: &str, old_prefix: &str, new_prefix: &str) -> String {
    if text == old_prefix {
        return new_prefix.to_owned();
    }
    if let Some(rest) = text.strip_prefix(old_prefix)
        && rest.starts_with(['.', ' ', '#'])
    {
        return format!("{new_prefix}{rest}");
    }
    text.to_owned()
}

fn rebase_check_step(
    text: &str,
    old_prefix: &str,
    new_prefix: &str,
    old_base: usize,
    new_base: usize,
    count: usize,
) -> String {
    let rebased = rebase_path(text, old_prefix, new_prefix);
    let Some((path, tail)) = rebased.rsplit_once(" check ") else {
        return rebased;
    };
    let Ok(index) = tail.parse::<usize>() else {
        return rebased;
    };
    if index >= old_base && index < old_base.saturating_add(count) {
        tested(path, new_base + (index - old_base))
    } else {
        rebased
    }
}

fn rebase_value(value: &mut Value, old_prefix: &str, new_prefix: &str) {
    match value {
        Value::List(items) => {
            for item in items {
                rebase_value(item, old_prefix, new_prefix);
            }
        }
        Value::Record(fields) => {
            for (_, item) in fields {
                rebase_value(item, old_prefix, new_prefix);
            }
        }
        Value::Thing { path, .. } => {
            *path = rebase_path(path, old_prefix, new_prefix);
        }
        Value::Number(_) | Value::Text(_) | Value::Flag(_) => {}
    }
}

fn rebase_node(node: &mut Node, old_prefix: &str, new_prefix: &str, shift: ShiftOrigin<'_>) {
    node.path = rebase_path(&node.path, old_prefix, new_prefix);
    if let Some(host) = &mut node.host {
        *host = rebase_path(host, old_prefix, new_prefix);
    }
    let shifted = shift.old_line != shift.new_line || shift.old_offset != shift.new_offset;
    for fact in &mut node.facts {
        rebase_value(&mut fact.value, old_prefix, new_prefix);
        if shifted && fact.file == shift.file_name {
            fact.line = shift_usize(fact.line, shift.old_line, shift.new_line);
            if let Some(spot) = &mut fact.spot
                && spot.file == shift.file_id
            {
                spot.start = shift_usize(spot.start, shift.old_offset, shift.new_offset);
            }
        }
    }
    for child in &mut node.nodes {
        rebase_node(child, old_prefix, new_prefix, shift);
    }
}

pub(crate) fn part_origin(
    engine: &Engine<'_>,
    scope: &crate::eval::Scope<'_>,
) -> (usize, usize, usize) {
    match scope.of {
        crate::library::Of::Part(file, idx) => {
            let offset = engine
                .library
                .part((file, idx))
                .map_or(0, |part| part.name.span.start);
            (file, offset, engine.source_line(file, offset))
        }
        crate::library::Of::Solid(_) => (scope.file, 0, 1),
    }
}

pub(crate) fn restore(
    cached: &CachedPart,
    new_prefix: &str,
    new_name: &str,
    new_check_base: usize,
    (new_line, new_offset): (usize, usize),
) -> Restored {
    let old_prefix = cached.prefix.as_str();
    let shift = ShiftOrigin {
        file_name: cached.file_name.as_str(),
        file_id: cached.file_id,
        old_line: cached.base_line,
        new_line,
        old_offset: cached.base_offset,
        new_offset,
    };
    let shifted = shift.old_line != shift.new_line || shift.old_offset != shift.new_offset;
    if old_prefix == new_prefix && !shifted && cached.check_base == new_check_base {
        let mut node = cached.node.clone();
        if node.name != new_name {
            new_name.clone_into(&mut node.name);
        }
        return Restored {
            node,
            checks: cached.checks.clone(),
            overlaps: cached.overlaps.clone(),
            bases: cached.bases.clone(),
            meets: cached.meets.clone(),
            reads: cached.reads.clone(),
        };
    }
    let mut node = cached.node.clone();
    new_name.clone_into(&mut node.name);
    rebase_node(&mut node, old_prefix, new_prefix, shift);
    let shifted = shift.old_line != shift.new_line;
    let count = cached.checks.len();
    let checks = cached
        .checks
        .iter()
        .enumerate()
        .map(|(offset, check)| {
            let mut next = check.clone();
            next.path = rebase_path(&next.path, old_prefix, new_prefix);
            if shifted && next.file == shift.file_name {
                next.line = shift_usize(next.line, shift.old_line, shift.new_line);
            }
            if let Some(tried) = &mut next.tried {
                tried.step = tested(&next.path, new_check_base + offset);
            }
            next
        })
        .collect();
    let overlaps = cached
        .overlaps
        .iter()
        .map(|(a, b)| {
            (
                rebase_path(a, old_prefix, new_prefix),
                rebase_path(b, old_prefix, new_prefix),
            )
        })
        .collect();
    let bases = cached
        .bases
        .iter()
        .map(|(path, basis)| (rebase_path(path, old_prefix, new_prefix), basis.clone()))
        .collect();
    let meets = cached.meets.clone();
    let reads = cached
        .reads
        .iter()
        .map(|(key, user)| {
            (
                rebase_path(key, old_prefix, new_prefix),
                rebase_check_step(
                    user,
                    old_prefix,
                    new_prefix,
                    cached.check_base,
                    new_check_base,
                    count,
                ),
            )
        })
        .collect();
    Restored {
        node,
        checks,
        overlaps,
        bases,
        meets,
        reads,
    }
}

pub(crate) fn refresh_facts(
    engine: &Engine<'_>,
    id: usize,
    facts: &mut [Fact],
    overlay: &dyn Fn(&str) -> Found<Option<Fact>>,
) -> Found<()> {
    let scope = engine.scope(id)?;
    let done = scope.values(&engine.symbols.borrow());
    for fact in facts.iter_mut() {
        if let Some(Value::Thing { id: real, .. }) = done.get(&fact.name)
            && let Value::Thing { id: slot, .. } = &mut fact.value
        {
            *slot = *real;
        }
        if !fact.hidden
            && let Some(updated) = overlay(&fact.name)?
        {
            *fact = updated;
        }
    }
    Ok(())
}
