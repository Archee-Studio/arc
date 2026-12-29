use std::collections::BTreeSet;

use crate::error::FsError;
use crate::path::{normalize_path, parent_path};
use crate::traits::Fs;

#[derive(Clone, Debug)]
pub struct OverlayFs<L, U> {
    lower: L,
    upper: U,
    whiteouts: BTreeSet<String>,
    opaque_dirs: BTreeSet<String>,
}

impl<L, U> OverlayFs<L, U> {
    pub fn new(lower: L, upper: U) -> Self {
        Self {
            lower,
            upper,
            whiteouts: BTreeSet::new(),
            opaque_dirs: BTreeSet::new(),
        }
    }

    pub const fn lower(&self) -> &L {
        &self.lower
    }

    pub const fn upper(&self) -> &U {
        &self.upper
    }

    pub const fn upper_mut(&mut self) -> &mut U {
        &mut self.upper
    }

    pub fn whiteouts(&self) -> &BTreeSet<String> {
        &self.whiteouts
    }

    fn is_whited_out(&self, norm: &str) -> bool {
        let mut cur = norm;
        while !cur.is_empty() {
            if self.whiteouts.contains(cur) {
                return true;
            }
            cur = parent_path(cur);
        }
        false
    }

    fn is_lower_hidden_by_opaque(&self, norm: &str) -> bool {
        let mut cur = norm;
        while !cur.is_empty() {
            if self.opaque_dirs.contains(cur) {
                return true;
            }
            cur = parent_path(cur);
        }
        false
    }

    fn clear_whiteouts_for_write(&mut self, norm: &str)
    where
        L: Fs,
    {
        let _removed_self = self.whiteouts.remove(norm);
        let mut cur = parent_path(norm);
        while !cur.is_empty() {
            if self.whiteouts.remove(cur) && matches!(self.lower.is_dir(cur), Ok(true)) {
                let _inserted = self.opaque_dirs.insert(cur.to_owned());
            }
            cur = parent_path(cur);
        }
    }

    fn child_path(dir: &str, name: &str) -> String {
        if dir.is_empty() {
            name.to_owned()
        } else {
            format!("{dir}/{name}")
        }
    }

    fn has_upper_file_ancestor(&self, norm: &str) -> Result<bool, FsError>
    where
        U: Fs,
    {
        let parent = parent_path(norm);
        if parent.is_empty() {
            return Ok(false);
        }
        let mut prefix_len = 0_usize;
        for segment in parent.split('/') {
            if prefix_len > 0 {
                prefix_len = prefix_len.saturating_add(1);
            }
            prefix_len = prefix_len.saturating_add(segment.len());
            let Some(cur) = parent.get(..prefix_len) else {
                break;
            };
            if self.upper.exists(cur)? && !self.upper.is_dir(cur)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

impl<L: Fs, U: Fs> Fs for OverlayFs<L, U> {
    fn read(&self, path: &str) -> Result<Vec<u8>, FsError> {
        let norm = normalize_path(path)?;
        if norm.is_empty() {
            return Err(FsError::IsDirectory { path: norm });
        }
        if self.has_upper_file_ancestor(&norm)? {
            return Err(FsError::NotFound { path: norm });
        }
        match self.upper.read(&norm) {
            Ok(data) => return Ok(data),
            Err(FsError::NotFound { .. }) => {}
            Err(err) => return Err(err),
        }
        if self.is_whited_out(&norm) || self.is_lower_hidden_by_opaque(&norm) {
            return Err(FsError::NotFound { path: norm });
        }
        self.lower.read(&norm)
    }

    fn exists(&self, path: &str) -> Result<bool, FsError> {
        let norm = normalize_path(path)?;
        if norm.is_empty() {
            return Ok(true);
        }
        if self.has_upper_file_ancestor(&norm)? {
            return Ok(false);
        }
        if self.upper.exists(&norm)? {
            return Ok(true);
        }
        if self.is_whited_out(&norm) || self.is_lower_hidden_by_opaque(&norm) {
            return Ok(false);
        }
        self.lower.exists(&norm)
    }

    fn write_atomic(&mut self, path: &str, data: &[u8]) -> Result<(), FsError> {
        let norm = normalize_path(path)?;
        self.upper.write_atomic(&norm, data)?;
        self.clear_whiteouts_for_write(&norm);
        Ok(())
    }

    fn list(&self, dir: &str) -> Result<Vec<String>, FsError> {
        let norm = normalize_path(dir)?;
        if self.has_upper_file_ancestor(&norm)? {
            return Err(FsError::NotFound { path: norm });
        }
        let mut names = BTreeSet::new();
        let mut found_dir = norm.is_empty();

        match self.upper.list(&norm) {
            Ok(entries) => {
                found_dir = true;
                for name in entries {
                    let _inserted = names.insert(name);
                }
            }
            Err(FsError::NotFound { .. }) => {}
            Err(err) => return Err(err),
        }

        if !self.is_whited_out(&norm) && !self.is_lower_hidden_by_opaque(&norm) {
            match self.lower.list(&norm) {
                Ok(entries) => {
                    found_dir = true;
                    for name in entries {
                        let full = Self::child_path(&norm, &name);
                        if !self.is_whited_out(&full) {
                            let _inserted = names.insert(name);
                        }
                    }
                }
                Err(FsError::NotFound { .. }) => {}
                Err(FsError::NotDirectory { .. }) if found_dir => {}
                Err(err) => return Err(err),
            }
        }

        if !found_dir {
            return Err(FsError::NotFound { path: norm });
        }
        Ok(names.into_iter().collect())
    }

    fn is_dir(&self, path: &str) -> Result<bool, FsError> {
        let norm = normalize_path(path)?;
        if norm.is_empty() {
            return Ok(true);
        }
        if self.has_upper_file_ancestor(&norm)? {
            return Ok(false);
        }
        if self.upper.is_dir(&norm)? {
            return Ok(true);
        }
        if self.upper.exists(&norm)? {
            return Ok(false);
        }
        if self.is_whited_out(&norm) || self.is_lower_hidden_by_opaque(&norm) {
            return Ok(false);
        }
        self.lower.is_dir(&norm)
    }

    fn remove(&mut self, path: &str) -> Result<(), FsError> {
        let norm = normalize_path(path)?;
        if norm.is_empty() {
            return Err(FsError::IsDirectory { path: norm });
        }
        if self.has_upper_file_ancestor(&norm)? {
            return Err(FsError::NotFound { path: norm });
        }
        if self.upper.exists(&norm)? {
            self.upper.remove(&norm)?;
            if !self.is_whited_out(&norm)
                && !self.is_lower_hidden_by_opaque(&norm)
                && self.lower.exists(&norm)?
            {
                let _inserted = self.whiteouts.insert(norm);
            }
            return Ok(());
        }
        if self.is_whited_out(&norm)
            || self.is_lower_hidden_by_opaque(&norm)
            || !self.lower.exists(&norm)?
        {
            return Err(FsError::NotFound { path: norm });
        }
        if self.lower.is_dir(&norm)? {
            return Err(FsError::IsDirectory { path: norm });
        }
        let _inserted = self.whiteouts.insert(norm);
        Ok(())
    }
}
