use std::collections::{BTreeMap, BTreeSet};

use crate::fs::error::FsError;
use crate::fs::path::{child_name, is_strict_descendant, normalize_path, parent_path};
use crate::fs::traits::Fs;

#[derive(Clone, Debug, Default)]
pub struct MemFs {
    files: BTreeMap<String, Vec<u8>>,
}

impl MemFs {
    pub fn new() -> Self {
        Self {
            files: BTreeMap::new(),
        }
    }

    pub fn from_entries(
        entries: impl IntoIterator<Item = (String, Vec<u8>)>,
    ) -> Result<Self, FsError> {
        let mut fs = Self::new();
        for (path, data) in entries {
            fs.write_atomic(&path, &data)?;
        }
        Ok(fs)
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    fn has_dir(&self, norm: &str) -> bool {
        if norm.is_empty() {
            return true;
        }
        self.files
            .keys()
            .any(|key| is_strict_descendant(norm, key))
    }

    fn ensure_ancestors_not_files(&self, norm: &str) -> Result<(), FsError> {
        let mut cur = parent_path(norm);
        while !cur.is_empty() {
            if self.files.contains_key(cur) {
                return Err(FsError::NotDirectory {
                    path: cur.to_owned(),
                });
            }
            cur = parent_path(cur);
        }
        Ok(())
    }
}

impl Fs for MemFs {
    fn read(&self, path: &str) -> Result<Vec<u8>, FsError> {
        let norm = normalize_path(path)?;
        if norm.is_empty() {
            return Err(FsError::IsDirectory { path: norm });
        }
        if let Some(bytes) = self.files.get(&norm) {
            return Ok(bytes.clone());
        }
        if self.has_dir(&norm) {
            return Err(FsError::IsDirectory { path: norm });
        }
        Err(FsError::NotFound { path: norm })
    }

    fn exists(&self, path: &str) -> Result<bool, FsError> {
        let norm = normalize_path(path)?;
        Ok(norm.is_empty() || self.files.contains_key(&norm) || self.has_dir(&norm))
    }

    fn write_atomic(&mut self, path: &str, data: &[u8]) -> Result<(), FsError> {
        let norm = normalize_path(path)?;
        if norm.is_empty() {
            return Err(FsError::IsDirectory { path: norm });
        }
        self.ensure_ancestors_not_files(&norm)?;
        if self.has_dir(&norm) {
            return Err(FsError::IsDirectory { path: norm });
        }
        let _prev = self.files.insert(norm, data.to_vec());
        Ok(())
    }

    fn list(&self, dir: &str) -> Result<Vec<String>, FsError> {
        let norm = normalize_path(dir)?;
        if !norm.is_empty() && self.files.contains_key(&norm) {
            return Err(FsError::NotDirectory { path: norm });
        }
        if !self.has_dir(&norm) {
            return Err(FsError::NotFound { path: norm });
        }
        let mut names = BTreeSet::new();
        for key in self.files.keys() {
            if let Some(name) = child_name(&norm, key) {
                let _inserted = names.insert(name.to_owned());
            }
        }
        Ok(names.into_iter().collect())
    }

    fn is_dir(&self, path: &str) -> Result<bool, FsError> {
        let norm = normalize_path(path)?;
        Ok(self.has_dir(&norm))
    }

    fn remove(&mut self, path: &str) -> Result<(), FsError> {
        let norm = normalize_path(path)?;
        if norm.is_empty() {
            return Err(FsError::IsDirectory { path: norm });
        }
        if self.files.remove(&norm).is_some() {
            return Ok(());
        }
        if self.has_dir(&norm) {
            return Err(FsError::IsDirectory { path: norm });
        }
        Err(FsError::NotFound { path: norm })
    }
}
