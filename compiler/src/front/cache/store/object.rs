use std::collections::BTreeMap;

use crate::front::cache::store::error::StoreError;
use crate::front::cache::store::key::StoreKey;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PruneReport {
    pub evicted_entries: u64,
    pub evicted_bytes: u64,
    pub remaining_bytes: u64,
}

pub trait ObjectStore {
    fn get(&mut self, key: &StoreKey) -> Result<Option<Vec<u8>>, StoreError>;
    fn put(&mut self, key: &StoreKey, data: &[u8]) -> Result<(), StoreError>;
    fn contains(&self, key: &StoreKey) -> Result<bool, StoreError>;
    fn remove(&mut self, key: &StoreKey) -> Result<bool, StoreError>;
    fn total_bytes(&self) -> Result<u64, StoreError>;
    fn prune_to_budget(&mut self, max_bytes: u64) -> Result<PruneReport, StoreError>;
}

#[derive(Clone, Debug)]
struct MemEntry {
    data: Vec<u8>,
    last_access: u64,
}

#[derive(Clone, Debug, Default)]
pub struct MemStore {
    entries: BTreeMap<StoreKey, MemEntry>,
    clock: u64,
    total_bytes: u64,
}

impl MemStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn next_tick(&mut self) -> u64 {
        self.clock = self.clock.saturating_add(1);
        self.clock
    }
}

fn data_len_u64(data: &[u8]) -> u64 {
    u64::try_from(data.len()).unwrap_or(u64::MAX)
}

impl ObjectStore for MemStore {
    fn get(&mut self, key: &StoreKey) -> Result<Option<Vec<u8>>, StoreError> {
        let tick = self.next_tick();
        if let Some(entry) = self.entries.get_mut(key) {
            entry.last_access = tick;
            return Ok(Some(entry.data.clone()));
        }
        Ok(None)
    }

    fn put(&mut self, key: &StoreKey, data: &[u8]) -> Result<(), StoreError> {
        let tick = self.next_tick();
        let incoming_len = data_len_u64(data);
        if let Some(prev) = self.entries.insert(
            *key,
            MemEntry {
                data: data.to_vec(),
                last_access: tick,
            },
        ) {
            self.total_bytes = self.total_bytes.saturating_sub(data_len_u64(&prev.data));
        }
        self.total_bytes = self.total_bytes.saturating_add(incoming_len);
        Ok(())
    }

    fn contains(&self, key: &StoreKey) -> Result<bool, StoreError> {
        Ok(self.entries.contains_key(key))
    }

    fn remove(&mut self, key: &StoreKey) -> Result<bool, StoreError> {
        if let Some(removed) = self.entries.remove(key) {
            self.total_bytes = self
                .total_bytes
                .saturating_sub(data_len_u64(&removed.data));
            return Ok(true);
        }
        Ok(false)
    }

    fn total_bytes(&self) -> Result<u64, StoreError> {
        Ok(self.total_bytes)
    }

    fn prune_to_budget(&mut self, max_bytes: u64) -> Result<PruneReport, StoreError> {
        if self.total_bytes <= max_bytes {
            return Ok(PruneReport {
                evicted_entries: 0,
                evicted_bytes: 0,
                remaining_bytes: self.total_bytes,
            });
        }
        let mut order: Vec<(u64, StoreKey)> = self
            .entries
            .iter()
            .map(|(k, v)| (v.last_access, *k))
            .collect();
        order.sort_unstable();
        let mut evicted_entries = 0u64;
        let mut evicted_bytes = 0u64;
        for (_, key) in order {
            if self.total_bytes <= max_bytes {
                break;
            }
            if let Some(removed) = self.entries.remove(&key) {
                let len = data_len_u64(&removed.data);
                self.total_bytes = self.total_bytes.saturating_sub(len);
                evicted_bytes = evicted_bytes.saturating_add(len);
                evicted_entries = evicted_entries.saturating_add(1);
            }
        }
        Ok(PruneReport {
            evicted_entries,
            evicted_bytes,
            remaining_bytes: self.total_bytes,
        })
    }
}
