use std::sync::Mutex;

use blake3::Hasher;

use crate::fs::error::FsError;
use crate::fs::path::normalize_path;
use crate::fs::traits::Fs;

pub const TRACE_DOMAIN: &str = "arc.sys.fs.trace.0.1.0";

const TAG_READ: u8 = 1;
const TAG_EXISTS: u8 = 2;
const TAG_LIST: u8 = 3;
const TAG_IS_DIR: u8 = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TraceEntry {
    Read {
        path: String,
        content_digest: Option<[u8; 32]>,
    },
    Exists {
        path: String,
        present: bool,
    },
    List {
        dir: String,
        entries: Option<Vec<String>>,
    },
    IsDir {
        path: String,
        is_dir: bool,
    },
}

pub trait FsTrace {
    fn trace_count(&self) -> Result<usize, FsError>;

    fn trace_digest(&self) -> Result<[u8; 32], FsError>;

    fn reset_trace(&self) -> Result<(), FsError>;
}

#[derive(Debug)]
pub struct TrackedFs<F> {
    inner: F,
    trace: Mutex<Vec<TraceEntry>>,
}

impl<F> TrackedFs<F> {
    pub fn new(inner: F) -> Self {
        Self {
            inner,
            trace: Mutex::new(Vec::new()),
        }
    }

    pub const fn inner(&self) -> &F {
        &self.inner
    }

    pub fn into_inner(self) -> F {
        self.inner
    }

    pub fn trace(&self) -> Result<Vec<TraceEntry>, FsError> {
        let guard = self
            .trace
            .lock()
            .map_err(|err| FsError::io("trace_lock", "", err))?;
        Ok(guard.clone())
    }

    pub fn trace_count(&self) -> Result<usize, FsError> {
        let guard = self
            .trace
            .lock()
            .map_err(|err| FsError::io("trace_lock", "", err))?;
        Ok(guard.len())
    }

    pub fn reset_trace(&self) -> Result<(), FsError> {
        let mut guard = self
            .trace
            .lock()
            .map_err(|err| FsError::io("trace_lock", "", err))?;
        guard.clear();
        Ok(())
    }

    pub fn digest(&self) -> Result<[u8; 32], FsError> {
        let guard = self
            .trace
            .lock()
            .map_err(|err| FsError::io("trace_lock", "", err))?;
        Ok(digest_trace(&guard))
    }

    fn record(&self, entry: TraceEntry) -> Result<(), FsError> {
        let mut guard = self
            .trace
            .lock()
            .map_err(|err| FsError::io("trace_lock", "", err))?;
        guard.push(entry);
        Ok(())
    }
}

impl<F> FsTrace for TrackedFs<F> {
    fn trace_count(&self) -> Result<usize, FsError> {
        Self::trace_count(self)
    }

    fn trace_digest(&self) -> Result<[u8; 32], FsError> {
        Self::digest(self)
    }

    fn reset_trace(&self) -> Result<(), FsError> {
        Self::reset_trace(self)
    }
}

fn hash_u64(hasher: &mut Hasher, value: u64) {
    let _h = hasher.update(&value.to_le_bytes());
}

fn hash_len(hasher: &mut Hasher, len: usize) {
    let value = u64::try_from(len).unwrap_or(u64::MAX);
    hash_u64(hasher, value);
}

fn hash_str(hasher: &mut Hasher, text: &str) {
    let bytes = text.as_bytes();
    hash_len(hasher, bytes.len());
    let _h = hasher.update(bytes);
}

pub fn digest_trace(entries: &[TraceEntry]) -> [u8; 32] {
    let mut hasher = Hasher::new();
    hash_str(&mut hasher, TRACE_DOMAIN);
    hash_len(&mut hasher, entries.len());

    for entry in entries {
        match entry {
            TraceEntry::Read {
                path,
                content_digest,
            } => {
                let _h = hasher.update(&[TAG_READ]);
                hash_str(&mut hasher, path);
                match content_digest {
                    None => {
                        let _h = hasher.update(&[0]);
                    }
                    Some(digest) => {
                        let _h = hasher.update(&[1]);
                        hash_len(&mut hasher, digest.len());
                        let _h = hasher.update(digest);
                    }
                }
            }
            TraceEntry::Exists { path, present } => {
                let _h = hasher.update(&[TAG_EXISTS]);
                hash_str(&mut hasher, path);
                let _h = hasher.update(&[u8::from(*present)]);
            }
            TraceEntry::List { dir, entries } => {
                let _h = hasher.update(&[TAG_LIST]);
                hash_str(&mut hasher, dir);
                match entries {
                    None => {
                        let _h = hasher.update(&[0]);
                    }
                    Some(names) => {
                        let _h = hasher.update(&[1]);
                        hash_len(&mut hasher, names.len());
                        for name in names {
                            hash_str(&mut hasher, name);
                        }
                    }
                }
            }
            TraceEntry::IsDir { path, is_dir } => {
                let _h = hasher.update(&[TAG_IS_DIR]);
                hash_str(&mut hasher, path);
                let _h = hasher.update(&[u8::from(*is_dir)]);
            }
        }
    }

    *hasher.finalize().as_bytes()
}

impl<F: Fs> Fs for TrackedFs<F> {
    fn read(&self, path: &str) -> Result<Vec<u8>, FsError> {
        let norm = normalize_path(path)?;
        match self.inner.read(&norm) {
            Ok(bytes) => {
                let content_digest = *blake3::hash(&bytes).as_bytes();
                self.record(TraceEntry::Read {
                    path: norm,
                    content_digest: Some(content_digest),
                })?;
                Ok(bytes)
            }
            Err(FsError::NotFound { path: missing }) => {
                self.record(TraceEntry::Read {
                    path: missing.clone(),
                    content_digest: None,
                })?;
                Err(FsError::NotFound { path: missing })
            }
            Err(err) => Err(err),
        }
    }

    fn exists(&self, path: &str) -> Result<bool, FsError> {
        let norm = normalize_path(path)?;
        let present = self.inner.exists(&norm)?;
        self.record(TraceEntry::Exists {
            path: norm,
            present,
        })?;
        Ok(present)
    }

    fn write_atomic(&mut self, path: &str, data: &[u8]) -> Result<(), FsError> {
        self.inner.write_atomic(path, data)
    }

    fn list(&self, dir: &str) -> Result<Vec<String>, FsError> {
        let norm = normalize_path(dir)?;
        match self.inner.list(&norm) {
            Ok(entries) => {
                self.record(TraceEntry::List {
                    dir: norm,
                    entries: Some(entries.clone()),
                })?;
                Ok(entries)
            }
            Err(FsError::NotFound { path: missing }) => {
                self.record(TraceEntry::List {
                    dir: missing.clone(),
                    entries: None,
                })?;
                Err(FsError::NotFound { path: missing })
            }
            Err(err) => Err(err),
        }
    }

    fn is_dir(&self, path: &str) -> Result<bool, FsError> {
        let norm = normalize_path(path)?;
        let is_dir = self.inner.is_dir(&norm)?;
        self.record(TraceEntry::IsDir { path: norm, is_dir })?;
        Ok(is_dir)
    }

    fn remove(&mut self, path: &str) -> Result<(), FsError> {
        self.inner.remove(path)
    }
}
