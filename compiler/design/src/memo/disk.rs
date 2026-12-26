use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use arc_syntax::store::{read, write};
use arc_syntax::{Source, TokenKind, Unit, keep, lex};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::{CachedPart, MemoStats};

pub(crate) const SCHEMA_VERSION: u32 = 1;
pub(crate) const DEFAULT_CAP_BYTES: u64 = 256 * 1024 * 1024;
pub(crate) const CACHE_SUBDIR: &str = ".arc/cache";
pub(crate) const FALLBACK_SUBDIR: &str = "arc-cache";
pub(crate) const ENV_DIR: &str = "ARC_DISK_CACHE";

#[derive(Serialize)]
struct StoredEntry<'a> {
    schema: u32,
    hash: &'a str,
    part: &'a CachedPart,
}

#[derive(Deserialize)]
struct LoadedEntry {
    schema: u32,
    hash: String,
    part: CachedPart,
}

fn hash_usize(hasher: &mut Sha256, value: usize) {
    hasher.update(u64::try_from(value).unwrap_or(u64::MAX).to_le_bytes());
}

fn hash_bytes(hasher: &mut Sha256, tag: u8, bytes: &[u8]) {
    hasher.update([tag]);
    hash_usize(hasher, bytes.len());
    hasher.update(bytes);
}

fn hash_f64(hasher: &mut Sha256, value: f64) {
    let norm = if value == 0.0 { 0.0_f64 } else { value };
    hasher.update(norm.to_bits().to_le_bytes());
}

fn hash_unit(hasher: &mut Sha256, unit: Option<&Unit>) {
    match unit {
        Some(unit) => {
            hash_bytes(hasher, b'U', unit.name.as_bytes());
            hash_f64(hasher, unit.factor);
            for dim in unit.dims {
                hasher.update(dim.to_le_bytes());
            }
        }
        None => hasher.update(*b"u"),
    }
}

fn hash_opt_str(hasher: &mut Sha256, tag: u8, empty: u8, value: Option<&str>) {
    match value {
        Some(text) => hash_bytes(hasher, tag, text.as_bytes()),
        None => hasher.update([empty]),
    }
}

pub(crate) fn semantic_sha256_bytes(text: &str) -> [u8; 32] {
    let source = Source::new("cache.arcl", text);
    let (tokens, reports) = lex(&source);
    let mut hasher = Sha256::new();
    hash_bytes(&mut hasher, b'V', arc_syntax::VERSION.as_bytes());
    hasher.update(SCHEMA_VERSION.to_le_bytes());
    hasher.update([u8::from(reports.is_empty())]);
    for token in &tokens {
        match &token.kind {
            TokenKind::Comment | TokenKind::Newline | TokenKind::End => continue,
            TokenKind::Word(word) => hash_bytes(&mut hasher, b'W', word.as_bytes()),
            TokenKind::Number { value, unit, fit } => {
                hasher.update(*b"N");
                hash_f64(&mut hasher, *value);
                hash_unit(&mut hasher, unit.as_ref());
                hash_opt_str(&mut hasher, b'F', b'f', fit.as_deref());
            }
            TokenKind::Percent(value) => {
                hasher.update(*b"P");
                hash_f64(&mut hasher, *value);
            }
            TokenKind::Scale { num, denom, .. } => {
                hasher.update(*b"S");
                hash_f64(&mut hasher, *num);
                hash_f64(&mut hasher, *denom);
            }
            TokenKind::AsymTol { upper, lower } => {
                hasher.update(*b"A");
                hash_f64(&mut hasher, upper.0);
                hash_unit(&mut hasher, upper.1.as_ref());
                hash_f64(&mut hasher, lower.0);
                hash_unit(&mut hasher, lower.1.as_ref());
            }
            TokenKind::FitPair(pair) => hash_bytes(&mut hasher, b'I', pair.as_bytes()),
            TokenKind::Text(text) => hash_bytes(&mut hasher, b'T', text.as_bytes()),
            TokenKind::Mark(mark) => hash_bytes(&mut hasher, b'M', mark.as_bytes()),
        }
    }
    if !reports.is_empty() {
        hash_bytes(&mut hasher, b'E', text.trim().as_bytes());
    }
    let digest = hasher.finalize();
    let mut out = [0_u8; 32];
    out.copy_from_slice(&digest);
    out
}

pub(crate) fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        let hi = usize::from(byte >> 4);
        let lo = usize::from(byte & 0x0f);
        if let (Some(&a), Some(&b)) = (HEX.get(hi), HEX.get(lo)) {
            out.push(char::from(a));
            out.push(char::from(b));
        }
    }
    out
}

#[must_use]
pub(crate) fn semantic_sha256(text: &str) -> String {
    hex_encode(&semantic_sha256_bytes(text))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheMode {
    Full,
    Light,
}

#[must_use]
pub(crate) fn part_semantic_sha256(part_source: &str, inputs_tag: &str, mode: CacheMode) -> String {
    let mut hasher = Sha256::new();
    hasher.update(semantic_sha256_bytes(part_source));
    hash_bytes(&mut hasher, b'I', inputs_tag.as_bytes());
    hasher.update([u8::from(mode == CacheMode::Light)]);
    let digest = hasher.finalize();
    hex_encode(&digest)
}

#[must_use]
pub(crate) fn default_cache_dir() -> PathBuf {
    let local = PathBuf::from(CACHE_SUBDIR);
    if local.exists() || fs::create_dir_all(&local).is_ok() {
        return local;
    }
    std::env::temp_dir().join(FALLBACK_SUBDIR)
}

fn resolve_dir(env_value: Option<PathBuf>) -> Option<PathBuf> {
    match env_value {
        Some(path) if path.as_os_str() == "off" => None,
        Some(path) if !path.as_os_str().is_empty() => Some(path),
        _ => Some(default_cache_dir()),
    }
}

fn touch(path: &Path) {
    if let Ok(file) = fs::File::options().write(true).open(path) {
        let _ignored = file.set_modified(SystemTime::now());
    }
}

fn valid_hash(hash: &str) -> bool {
    !hash.is_empty() && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(crate) struct DiskCache {
    dir: PathBuf,
    cap_bytes: u64,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl DiskCache {
    #[must_use]
    pub(crate) fn new(dir: PathBuf, cap_bytes: u64) -> Self {
        Self {
            dir,
            cap_bytes,
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
        }
    }

    #[must_use]
    pub(crate) fn open_default() -> Option<Self> {
        let dir = resolve_dir(std::env::var_os(ENV_DIR).map(PathBuf::from))?;
        Some(Self::new(dir, DEFAULT_CAP_BYTES))
    }

    #[must_use]
    pub(crate) fn dir(&self) -> &Path {
        &self.dir
    }

    #[must_use]
    pub(crate) fn cap_bytes(&self) -> u64 {
        self.cap_bytes
    }

    #[must_use]
    pub(crate) fn stats(&self) -> MemoStats {
        MemoStats {
            hits: self.hits.load(Ordering::Relaxed),
            misses: self.misses.load(Ordering::Relaxed),
        }
    }

    fn entry_path(&self, hash: &str) -> PathBuf {
        self.dir.join(format!("{hash}.cbor"))
    }

    pub(crate) fn get(&self, hash: &str) -> Option<CachedPart> {
        if !valid_hash(hash) {
            self.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let path = self.entry_path(hash);
        let Ok(bytes) = fs::read(&path) else {
            self.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        };
        let entry: LoadedEntry = match read(&bytes) {
            Ok(entry) => entry,
            Err(_) => {
                let _ignored = fs::remove_file(&path);
                self.misses.fetch_add(1, Ordering::Relaxed);
                return None;
            }
        };
        if entry.schema != SCHEMA_VERSION || entry.hash != hash {
            let _ignored = fs::remove_file(&path);
            self.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        touch(&path);
        self.hits.fetch_add(1, Ordering::Relaxed);
        Some(entry.part)
    }

    pub(crate) fn put(&self, hash: &str, part: &CachedPart) -> std::io::Result<()> {
        if !valid_hash(hash) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid cache key hash",
            ));
        }
        fs::create_dir_all(&self.dir)?;
        let payload = StoredEntry {
            schema: SCHEMA_VERSION,
            hash,
            part,
        };
        let bytes = write(&payload)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
        keep(self.entry_path(hash), &bytes)?;
        self.evict_if_over_cap();
        Ok(())
    }

    pub(crate) fn evict_if_over_cap(&self) -> usize {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return 0;
        };
        let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "cbor"))
            .filter_map(|path| {
                let meta = fs::metadata(&path).ok()?;
                Some((meta.modified().unwrap_or(UNIX_EPOCH), meta.len(), path))
            })
            .collect();
        let mut total: u64 = files.iter().map(|(_, size, _)| *size).sum();
        if total <= self.cap_bytes {
            return 0;
        }
        files.sort_by_key(|(mtime, _, path)| (*mtime, path.clone()));
        let mut removed = 0_usize;
        for (_, size, path) in files {
            if total <= self.cap_bytes {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(size);
                removed += 1;
            }
        }
        removed
    }

    #[must_use]
    pub(crate) fn len(&self) -> usize {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return 0;
        };
        entries
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "cbor"))
            .count()
    }

    #[must_use]
    pub(crate) fn total_bytes(&self) -> u64 {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return 0;
        };
        entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "cbor"))
            .filter_map(|path| fs::metadata(&path).ok().map(|meta| meta.len()))
            .sum()
    }
}

#[cfg(test)]
#[path = "disk.test.rs"]
mod tests;
