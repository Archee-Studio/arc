use std::collections::BTreeMap;

use crate::query::{QueryDb, QueryStats, Stage};
use crate::store::{ObjectStore, PruneReport, StoreKey};
use arc_sys_fs::{Fs, FsError, TrackedFs, normalize_path};
use arc_sys_hw::{DeterministicPool, HwProfile};
use arc_sys_io::{DiagSink, Diagnostic, VecSink};

use crate::host::adapter::{path_key, sync_key_from_fs};
use crate::host::error::SessionError;
use crate::host::config::{HostConfig, host_config_input_key};

#[derive(Debug)]
pub struct Session<F: Fs, S: ObjectStore> {
    config: HostConfig,
    config_digest: [u8; 32],
    fs: TrackedFs<F>,
    db: QueryDb<S>,
    hw: HwProfile,
    pool: DeterministicPool,
    diags: VecSink,
    watched_paths: BTreeMap<StoreKey, String>,
}

impl<F: Fs, S: ObjectStore + 'static> Session<F, S> {
    pub fn new(config: HostConfig, fs: F, store: S) -> Result<Self, SessionError> {
        let hw = HwProfile::detect();
        Self::with_hw_profile(config, fs, store, hw)
    }

    pub fn with_hw_profile(
        config: HostConfig,
        fs: F,
        store: S,
        hw: HwProfile,
    ) -> Result<Self, SessionError> {
        config.validate()?;
        let config_digest = config.config_digest();
        let pool = DeterministicPool::new(config.workers);
        let mut db = QueryDb::new(store);
        db.set_input(host_config_input_key(), config_digest.to_vec());
        Ok(Self {
            config,
            config_digest,
            fs: TrackedFs::new(fs),
            db,
            hw,
            pool,
            diags: VecSink::new(),
            watched_paths: BTreeMap::new(),
        })
    }

    pub const fn config(&self) -> &HostConfig {
        &self.config
    }

    pub const fn config_digest(&self) -> [u8; 32] {
        self.config_digest
    }

    pub fn host_config_key(&self) -> StoreKey {
        host_config_input_key()
    }

    pub fn set_config(&mut self, config: HostConfig) -> Result<bool, SessionError> {
        config.validate()?;
        let next_digest = config.config_digest();
        if self.config_digest == next_digest {
            return Ok(false);
        }
        self.pool = DeterministicPool::new(config.workers);
        self.config = config;
        self.config_digest = next_digest;
        self.db
            .set_input(host_config_input_key(), next_digest.to_vec());
        Ok(true)
    }

    pub const fn fs(&self) -> &TrackedFs<F> {
        &self.fs
    }

    pub const fn fs_mut(&mut self) -> &mut TrackedFs<F> {
        &mut self.fs
    }

    pub const fn db(&self) -> &QueryDb<S> {
        &self.db
    }

    pub const fn db_mut(&mut self) -> &mut QueryDb<S> {
        &mut self.db
    }

    pub const fn hw(&self) -> &HwProfile {
        &self.hw
    }

    pub const fn pool(&self) -> &DeterministicPool {
        &self.pool
    }

    pub const fn diags(&self) -> &VecSink {
        &self.diags
    }

    pub const fn diags_mut(&mut self) -> &mut VecSink {
        &mut self.diags
    }

    pub fn emit_diag(&mut self, diag: Diagnostic) {
        self.diags.emit(diag);
    }

    pub fn clear_diags(&mut self) {
        self.diags.clear();
    }

    pub fn query_stats(&self) -> QueryStats {
        self.db.stats()
    }

    pub fn reset_query_stats(&mut self) {
        self.db.reset_stats();
    }

    pub fn fs_trace_count(&self) -> Result<usize, SessionError> {
        Ok(self.fs.trace_count()?)
    }

    pub fn fs_trace_digest(&self) -> Result<[u8; 32], SessionError> {
        Ok(self.fs.digest()?)
    }

    pub fn reset_fs_trace(&mut self) -> Result<(), SessionError> {
        Ok(self.fs.reset_trace()?)
    }

    pub fn watched_paths(&self) -> &BTreeMap<StoreKey, String> {
        &self.watched_paths
    }

    pub fn watch_path(&mut self, path: &str) -> Result<StoreKey, SessionError> {
        self.sync_path(path)
    }

    pub fn sync_path(&mut self, path: &str) -> Result<StoreKey, SessionError> {
        let norm = normalize_path(path)?;
        let key = path_key(&norm)?;
        let _prev = self.watched_paths.insert(key, norm.clone());
        let _changed = sync_key_from_fs(&self.fs, &mut self.db, key, &norm)?;
        Ok(key)
    }

    pub fn sync_all(&mut self) -> Result<usize, SessionError> {
        let mut changed = 0usize;
        for (&key, path) in &self.watched_paths {
            if sync_key_from_fs(&self.fs, &mut self.db, key, path)? {
                changed = changed.saturating_add(1);
            }
        }
        Ok(changed)
    }

    pub fn read_file(&mut self, path: &str) -> Result<Vec<u8>, SessionError> {
        let norm = normalize_path(path)?;
        let key = path_key(&norm)?;
        let _prev = self.watched_paths.insert(key, norm.clone());
        match self.fs.read(&norm) {
            Ok(bytes) => {
                self.db.set_input(key, bytes.clone());
                Ok(bytes)
            }
            Err(FsError::NotFound { path: missing }) => {
                let _removed = self.db.remove_input(&key);
                Err(SessionError::Fs(FsError::NotFound { path: missing }))
            }
            Err(err) => Err(SessionError::Fs(err)),
        }
    }

    pub fn write_file(&mut self, path: &str, data: &[u8]) -> Result<StoreKey, SessionError> {
        let norm = normalize_path(path)?;
        self.fs.write_atomic(&norm, data)?;
        let key = path_key(&norm)?;
        let _prev = self.watched_paths.insert(key, norm);
        self.db.set_input(key, data.to_vec());
        Ok(key)
    }

    pub fn remove_file(&mut self, path: &str) -> Result<StoreKey, SessionError> {
        let norm = normalize_path(path)?;
        self.fs.remove(&norm)?;
        let key = path_key(&norm)?;
        let _prev = self.watched_paths.insert(key, norm);
        let _removed = self.db.remove_input(&key);
        Ok(key)
    }

    pub fn query<St>(&mut self, stage: &St, input: &St::Input) -> Result<St::Output, SessionError>
    where
        St: Stage + Clone + 'static,
        St::Input: 'static,
        St::Output: 'static,
    {
        let _changed = self.sync_all()?;
        Ok(self.db.query(stage, input)?)
    }

    pub fn prune_cache(&mut self) -> Result<PruneReport, SessionError> {
        Ok(self
            .db
            .store_mut()
            .prune_to_budget(self.config.cache_budget_bytes)?)
    }
}
