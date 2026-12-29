use std::collections::BTreeMap;

use crate::query::{DepSet, QueryDb, QueryError, Reads, Stage};
use crate::store::{CacheKeyBuilder, ObjectStore, StoreKey};
use arc_sys_fs::{Fs, FsError, TrackedFs, normalize_path};

use crate::host::error::SessionError;

pub const FS_PATH_KEY_DOMAIN: &str = "arc.drive.fs.path.0.1.0";

const EXISTS_SENTINEL: &[u8] = b"__arc_fs_exists__";

pub fn path_key(path: &str) -> Result<StoreKey, SessionError> {
    let norm = normalize_path(path)?;
    let mut builder = CacheKeyBuilder::new(FS_PATH_KEY_DOMAIN);
    builder.put_str(&norm);
    Ok(builder.finish())
}

pub(crate) fn sync_key_from_fs<F: Fs, S: ObjectStore + 'static>(
    fs: &TrackedFs<F>,
    db: &mut QueryDb<S>,
    key: StoreKey,
    path: &str,
) -> Result<bool, SessionError> {
    let prev_rev = db.revision();
    match fs.read(path) {
        Ok(bytes) => {
            db.set_input(key, bytes);
        }
        Err(FsError::NotFound { .. }) => {
            let _removed = db.remove_input(&key);
        }
        Err(err) => return Err(SessionError::Fs(err)),
    }
    Ok(db.revision() != prev_rev)
}

#[derive(Debug)]
pub struct FsReadsAdapter<F: Fs> {
    fs: TrackedFs<F>,
    paths: BTreeMap<StoreKey, String>,
    deps: DepSet,
}

impl<F: Fs> FsReadsAdapter<F> {
    pub fn new(fs: TrackedFs<F>) -> Self {
        Self {
            fs,
            paths: BTreeMap::new(),
            deps: DepSet::new(),
        }
    }

    pub fn from_fs(inner: F) -> Self {
        Self::new(TrackedFs::new(inner))
    }

    pub const fn inner(&self) -> &TrackedFs<F> {
        &self.fs
    }

    pub const fn inner_mut(&mut self) -> &mut TrackedFs<F> {
        &mut self.fs
    }

    pub fn into_inner(self) -> TrackedFs<F> {
        self.fs
    }

    pub fn deps(&self) -> &DepSet {
        &self.deps
    }

    pub fn clear_deps(&mut self) {
        self.deps = DepSet::new();
    }

    pub fn watched_paths(&self) -> &BTreeMap<StoreKey, String> {
        &self.paths
    }

    pub fn path_for_key(&self, key: &StoreKey) -> Option<&str> {
        self.paths.get(key).map(String::as_str)
    }

    pub fn register_path(&mut self, path: &str) -> Result<StoreKey, SessionError> {
        let norm = normalize_path(path)?;
        let key = path_key(&norm)?;
        let _prev = self.paths.insert(key, norm);
        Ok(key)
    }

    pub fn read_path(&mut self, path: &str) -> Result<Option<Vec<u8>>, SessionError> {
        let key = self.register_path(path)?;
        let norm = normalize_path(path)?;
        match self.fs.read(&norm) {
            Ok(bytes) => {
                self.deps.record_present(key, StoreKey::hash_bytes(&bytes));
                Ok(Some(bytes))
            }
            Err(FsError::NotFound { .. }) => {
                self.deps.record_absent(key);
                Ok(None)
            }
            Err(err) => Err(SessionError::Fs(err)),
        }
    }

    pub fn exists_path(&mut self, path: &str) -> Result<bool, SessionError> {
        let key = self.register_path(path)?;
        let norm = normalize_path(path)?;
        let present = self.fs.exists(&norm)?;
        if present {
            if !matches!(self.deps.get(&key), Some(Some(_))) {
                self.deps
                    .record_present(key, StoreKey::hash_bytes(EXISTS_SENTINEL));
            }
        } else {
            self.deps.record_absent(key);
        }
        Ok(present)
    }

    pub fn trace_count(&self) -> Result<usize, SessionError> {
        Ok(self.fs.trace_count()?)
    }

    pub fn trace_digest(&self) -> Result<[u8; 32], SessionError> {
        Ok(self.fs.digest()?)
    }

    pub fn reset_trace(&mut self) -> Result<(), SessionError> {
        Ok(self.fs.reset_trace()?)
    }

    pub fn sync_into_db<S: ObjectStore + 'static>(
        &mut self,
        db: &mut QueryDb<S>,
    ) -> Result<usize, SessionError> {
        let mut changed = 0usize;
        for (&key, path) in &self.paths {
            if sync_key_from_fs(&self.fs, db, key, path)? {
                changed = changed.saturating_add(1);
            }
        }
        Ok(changed)
    }
}

impl<F: Fs> Reads for FsReadsAdapter<F> {
    fn read_input(&mut self, key: &StoreKey) -> Result<Option<Vec<u8>>, QueryError> {
        let Some(path) = self.paths.get(key).cloned() else {
            return Err(QueryError::MissingInput { key: key.to_hex() });
        };
        match self.fs.read(&path) {
            Ok(bytes) => {
                self.deps.record_present(*key, StoreKey::hash_bytes(&bytes));
                Ok(Some(bytes))
            }
            Err(FsError::NotFound { .. }) => {
                self.deps.record_absent(*key);
                Ok(None)
            }
            Err(err) => Err(QueryError::Codec(err.to_string())),
        }
    }

    fn input_digest(&mut self, key: &StoreKey) -> Result<Option<StoreKey>, QueryError> {
        Ok(self
            .read_input(key)?
            .map(|bytes| StoreKey::hash_bytes(&bytes)))
    }

    fn exists(&mut self, key: &StoreKey) -> Result<bool, QueryError> {
        let Some(path) = self.paths.get(key).cloned() else {
            return Err(QueryError::MissingInput { key: key.to_hex() });
        };
        let present = self
            .fs
            .exists(&path)
            .map_err(|err| QueryError::Codec(err.to_string()))?;
        if present {
            if !matches!(self.deps.get(key), Some(Some(_))) {
                self.deps
                    .record_present(*key, StoreKey::hash_bytes(EXISTS_SENTINEL));
            }
        } else {
            self.deps.record_absent(*key);
        }
        Ok(present)
    }

    fn read_stage<St>(&mut self, _stage: &St, _input: &St::Input) -> Result<St::Output, QueryError>
    where
        St: Stage + Clone + 'static,
        St::Input: 'static,
        St::Output: 'static,
    {
        Err(QueryError::Codec(
            "standalone FsReadsAdapter requires QueryDb to execute nested stages".to_owned(),
        ))
    }
}
