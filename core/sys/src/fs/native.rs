use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(windows)]
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::fs::error::FsError;
use crate::fs::path::normalize_path;
use crate::fs::traits::Fs;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);
const MAX_TEMP_ATTEMPTS: usize = 16;
const MAX_RENAME_ATTEMPTS: u64 = 32;

#[derive(Clone, Debug)]
pub struct NativeFs {
    root: PathBuf,
    #[cfg(windows)]
    writes: Arc<Mutex<()>>,
}

impl NativeFs {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, FsError> {
        let raw = root.into();
        let canonical = fs::canonicalize(&raw)
            .map_err(|err| FsError::io("canonicalize", raw.display().to_string(), err))?;
        if !canonical.is_dir() {
            return Err(FsError::NotDirectory {
                path: canonical.display().to_string(),
            });
        }
        Ok(Self {
            root: canonical,
            #[cfg(windows)]
            writes: Arc::default(),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn resolve(&self, raw: &str) -> Result<(String, PathBuf), FsError> {
        let norm = normalize_path(raw)?;
        let candidate = if norm.is_empty() {
            self.root.clone()
        } else {
            self.root.join(&norm)
        };
        if !candidate.starts_with(&self.root) {
            return Err(FsError::Escape {
                path: raw.to_owned(),
            });
        }
        self.verify_ancestors_in_root(&norm, &candidate)?;
        Ok((norm, candidate))
    }

    fn verify_ancestors_in_root(&self, norm: &str, candidate: &Path) -> Result<(), FsError> {
        let mut probe = candidate;
        loop {
            match fs::canonicalize(probe) {
                Ok(resolved) => {
                    if !resolved.starts_with(&self.root) {
                        return Err(FsError::Escape {
                            path: norm.to_owned(),
                        });
                    }
                    return Ok(());
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => {
                    if let Ok(meta) = fs::symlink_metadata(probe)
                        && meta.file_type().is_symlink()
                    {
                        return Err(FsError::Escape {
                            path: norm.to_owned(),
                        });
                    }
                    match probe.parent() {
                        Some(parent) if parent.starts_with(&self.root) => probe = parent,
                        _ => {
                            return Err(FsError::Escape {
                                path: norm.to_owned(),
                            });
                        }
                    }
                }
                Err(err) => return Err(FsError::io("canonicalize", norm, err)),
            }
        }
    }

    #[cfg(windows)]
    fn writing(&self) -> std::sync::MutexGuard<'_, ()> {
        self.writes.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn temp_path_for(target: &Path, norm: &str) -> Result<PathBuf, FsError> {
        let parent = target.parent().ok_or_else(|| FsError::InvalidPath {
            path: norm.to_owned(),
            reason: "missing parent directory".to_owned(),
        })?;
        let pid = std::process::id();
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let name = format!(".arc-tmp-{pid}-{seq}");
        Ok(parent.join(name))
    }
    fn create_temp_file(target: &Path, norm: &str) -> Result<(PathBuf, fs::File), FsError> {
        let mut last_err = None;
        for _ in 0..MAX_TEMP_ATTEMPTS {
            let tmp = Self::temp_path_for(target, norm)?;
            match OpenOptions::new().write(true).create_new(true).open(&tmp) {
                Ok(file) => return Ok((tmp, file)),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                    last_err = Some(err);
                }
                Err(err) => return Err(FsError::io("write_atomic", norm, err)),
            }
        }
        let detail = match last_err {
            Some(err) => err.to_string(),
            None => "exhausted temporary file attempts".to_owned(),
        };
        Err(FsError::io("write_atomic", norm, detail))
    }
}

impl Fs for NativeFs {
    fn root(&self) -> Option<&Path> {
        Some(&self.root)
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, FsError> {
        let (norm, target) = self.resolve(path)?;
        if target.is_dir() {
            return Err(FsError::IsDirectory { path: norm });
        }
        match fs::read(&target) {
            Ok(bytes) => Ok(bytes),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                Err(FsError::NotFound { path: norm })
            }
            Err(err) => Err(FsError::io("read", norm, err)),
        }
    }

    fn exists(&self, path: &str) -> Result<bool, FsError> {
        let (_norm, target) = self.resolve(path)?;
        Ok(target.exists())
    }

    fn write_atomic(&mut self, path: &str, data: &[u8]) -> Result<(), FsError> {
        #[cfg(windows)]
        let guard = self.writing();
        let (norm, target) = self.resolve(path)?;
        if norm.is_empty() || target.is_dir() {
            return Err(FsError::IsDirectory { path: norm });
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|err| FsError::io("mkdir", &norm, err))?;
            let resolved_parent = fs::canonicalize(parent)
                .map_err(|err| FsError::io("canonicalize", &norm, err))?;
            if !resolved_parent.starts_with(&self.root) {
                return Err(FsError::Escape { path: norm });
            }
        }
        let (tmp, mut file) = Self::create_temp_file(&target, &norm)?;
        #[cfg(windows)]
        drop(guard);
        let write_result = (|| -> Result<(), io::Error> {
            file.write_all(data)?;
            file.sync_all()?;
            drop(file);
            #[cfg(windows)]
            let _guard = self.writing();
            for attempt in 0..MAX_RENAME_ATTEMPTS {
                match fs::rename(&tmp, &target) {
                    Ok(()) => return Ok(()),
                    Err(err)
                        if (err.kind() == io::ErrorKind::PermissionDenied
                            || matches!(err.raw_os_error(), Some(5 | 32 | 33)))
                            && attempt + 1 < MAX_RENAME_ATTEMPTS =>
                    {
                        std::thread::sleep(Duration::from_millis(attempt + 1));
                    }
                    Err(err) => return Err(err),
                }
            }
            Ok(())
        })();
        if let Err(err) = write_result {
            let _cleanup = fs::remove_file(&tmp);
            return Err(FsError::io("write_atomic", norm, err));
        }
        Ok(())
    }

    fn list(&self, dir: &str) -> Result<Vec<String>, FsError> {
        let (norm, target) = self.resolve(dir)?;
        if !target.exists() {
            return Err(FsError::NotFound { path: norm });
        }
        if !target.is_dir() {
            return Err(FsError::NotDirectory { path: norm });
        }
        let mut names = Vec::new();
        let read_dir = fs::read_dir(&target).map_err(|err| FsError::io("list", &norm, err))?;
        for entry in read_dir {
            let entry = entry.map_err(|err| FsError::io("list_entry", &norm, err))?;
            let os_name = entry.file_name();
            let name = os_name.to_str().ok_or_else(|| FsError::InvalidPath {
                path: norm.clone(),
                reason: "non-utf8 directory entry".to_owned(),
            })?;
            names.push(name.to_owned());
        }
        names.sort();
        Ok(names)
    }

    fn is_dir(&self, path: &str) -> Result<bool, FsError> {
        let (_norm, target) = self.resolve(path)?;
        Ok(target.is_dir())
    }

    fn remove(&mut self, path: &str) -> Result<(), FsError> {
        let (norm, target) = self.resolve(path)?;
        if norm.is_empty() || target.is_dir() {
            return Err(FsError::IsDirectory { path: norm });
        }
        match fs::remove_file(&target) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                Err(FsError::NotFound { path: norm })
            }
            Err(err) => Err(FsError::io("remove", norm, err)),
        }
    }
}
