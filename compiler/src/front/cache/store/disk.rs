use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::front::cache::store::error::StoreError;
use crate::front::cache::store::key::StoreKey;
use crate::front::cache::store::object::{ObjectStore, PruneReport};

const CACHE_VERSION_DIR: &str = "0.1.0";
const HEADER_LEN: usize = 32;

#[derive(Clone, Copy, Debug)]
struct DiskEntry {
    size: u64,
    last_access: u128,
}

#[derive(Debug)]
pub struct DiskStore {
    root: PathBuf,
    entries: BTreeMap<StoreKey, DiskEntry>,
    clock: u128,
    total_bytes: u64,
}

impl DiskStore {
    pub fn for_workspace(workspace_key: &StoreKey) -> Result<Self, StoreError> {
        let base = if let Some(dir) = std::env::var_os("ARC_CACHE_DIR") {
            PathBuf::from(dir)
        } else {
            let home = std::env::var_os("HOME").ok_or(StoreError::MissingHomeDir)?;
            PathBuf::from(home).join(".cache").join("arc")
        };
        let root = base
            .join(CACHE_VERSION_DIR)
            .join("ws")
            .join(workspace_key.to_hex());
        Self::at_root(root)
    }

    pub fn at_root(root: PathBuf) -> Result<Self, StoreError> {
        fs::create_dir_all(&root).map_err(|source| StoreError::Io {
            path: root.clone(),
            source,
        })?;
        let mut store = Self {
            root,
            entries: BTreeMap::new(),
            clock: 0,
            total_bytes: 0,
        };
        store.scan_existing()?;
        Ok(store)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn object_path(&self, key: &StoreKey) -> PathBuf {
        self.root.join(key.shard_prefix()).join(key.to_hex())
    }

    fn temp_path(&self, key: &StoreKey, tick: u128) -> PathBuf {
        let pid = std::process::id();
        self.root
            .join(key.shard_prefix())
            .join(format!("{}.tmp.{pid}.{tick}", key.to_hex()))
    }

    fn next_tick(&mut self) -> u128 {
        self.clock = self.clock.saturating_add(1);
        self.clock
    }

    fn scan_existing(&mut self) -> Result<(), StoreError> {
        let top = fs::read_dir(&self.root).map_err(|source| StoreError::Io {
            path: self.root.clone(),
            source,
        })?;
        for shard_res in top {
            let shard_entry = shard_res.map_err(|source| StoreError::Io {
                path: self.root.clone(),
                source,
            })?;
            let shard_path = shard_entry.path();
            if !shard_path.is_dir() {
                continue;
            }
            let files = fs::read_dir(&shard_path).map_err(|source| StoreError::Io {
                path: shard_path.clone(),
                source,
            })?;
            for file_res in files {
                let file_entry = file_res.map_err(|source| StoreError::Io {
                    path: shard_path.clone(),
                    source,
                })?;
                let file_path = file_entry.path();
                if !file_path.is_file() {
                    continue;
                }
                let Some(name) = file_path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if let Ok(key) = StoreKey::from_hex(name) {
                    let meta = file_entry.metadata().map_err(|source| StoreError::Io {
                        path: file_path.clone(),
                        source,
                    })?;
                    let modified = meta.modified().map_err(|source| StoreError::Io {
                        path: file_path.clone(),
                        source,
                    })?;
                    let nanos = modified
                        .duration_since(UNIX_EPOCH)
                        .map_err(|source| StoreError::Clock { source })?
                        .as_nanos();
                    if nanos > self.clock {
                        self.clock = nanos;
                    }
                    let size = meta.len();
                    self.total_bytes = self.total_bytes.saturating_add(size);
                    self.entries.insert(
                        key,
                        DiskEntry {
                            size,
                            last_access: nanos,
                        },
                    );
                }
            }
        }
        Ok(())
    }

    fn verify_and_unpack(key: &StoreKey, raw: Vec<u8>) -> Result<Vec<u8>, StoreError> {
        let Some(header) = raw.get(0..HEADER_LEN) else {
            return Err(StoreError::TruncatedObject {
                key: key.to_hex(),
                len: raw.len(),
            });
        };
        let payload = raw.get(HEADER_LEN..).unwrap_or_default();
        let actual = StoreKey::hash_bytes(payload);
        if actual.as_bytes().as_slice() != header {
            let mut expected_bytes = [0u8; 32];
            expected_bytes.copy_from_slice(header);
            let expected = StoreKey::from_bytes(expected_bytes);
            return Err(StoreError::CorruptObject {
                key: key.to_hex(),
                expected: expected.to_hex(),
                actual: actual.to_hex(),
            });
        }
        Ok(payload.to_vec())
    }
}

impl ObjectStore for DiskStore {
    fn get(&mut self, key: &StoreKey) -> Result<Option<Vec<u8>>, StoreError> {
        if !self.entries.contains_key(key) {
            return Ok(None);
        }
        let path = self.object_path(key);
        let raw = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                if let Some(removed) = self.entries.remove(key) {
                    self.total_bytes = self.total_bytes.saturating_sub(removed.size);
                }
                return Ok(None);
            }
            Err(source) => return Err(StoreError::Io { path, source }),
        };
        let payload = Self::verify_and_unpack(key, raw)?;
        let tick = self.next_tick();
        if let Some(entry) = self.entries.get_mut(key) {
            entry.last_access = tick;
        }
        Ok(Some(payload))
    }

    fn put(&mut self, key: &StoreKey, data: &[u8]) -> Result<(), StoreError> {
        let path = self.object_path(key);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| StoreError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let digest = StoreKey::hash_bytes(data);
        let mut frame = Vec::with_capacity(HEADER_LEN.saturating_add(data.len()));
        frame.extend_from_slice(digest.as_bytes());
        frame.extend_from_slice(data);
        let frame_len = u64::try_from(frame.len()).unwrap_or(u64::MAX);
        let tick = self.next_tick();
        let tmp = self.temp_path(key, tick);
        fs::write(&tmp, &frame).map_err(|source| StoreError::Io {
            path: tmp.clone(),
            source,
        })?;
        if let Err(source) = fs::rename(&tmp, &path) {
            let _cleanup = fs::remove_file(&tmp);
            return Err(StoreError::Io { path, source });
        }
        if let Some(prev) = self.entries.insert(
            *key,
            DiskEntry {
                size: frame_len,
                last_access: tick,
            },
        ) {
            self.total_bytes = self.total_bytes.saturating_sub(prev.size);
        }
        self.total_bytes = self.total_bytes.saturating_add(frame_len);
        Ok(())
    }

    fn contains(&self, key: &StoreKey) -> Result<bool, StoreError> {
        Ok(self.entries.contains_key(key))
    }

    fn remove(&mut self, key: &StoreKey) -> Result<bool, StoreError> {
        let Some(entry) = self.entries.remove(key) else {
            return Ok(false);
        };
        self.total_bytes = self.total_bytes.saturating_sub(entry.size);
        let path = self.object_path(key);
        match fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(source) => Err(StoreError::Io { path, source }),
        }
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
        let mut order: Vec<(u128, StoreKey)> = self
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
            if let Some(entry) = self.entries.remove(&key) {
                let path = self.object_path(&key);
                match fs::remove_file(&path) {
                    Ok(()) => {}
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                    Err(source) => return Err(StoreError::Io { path, source }),
                }
                self.total_bytes = self.total_bytes.saturating_sub(entry.size);
                evicted_bytes = evicted_bytes.saturating_add(entry.size);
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
