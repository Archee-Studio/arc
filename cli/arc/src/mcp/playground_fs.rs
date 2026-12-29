use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::mcp::error::RpcError;

const MAX_SCAN_DEPTH: usize = 6;
const SKIP_DIRS: &[&str] = &[".git", ".scratch", "target", "node_modules", "mirror"];

static ATOMIC_SEQ: AtomicU64 = AtomicU64::new(0);

pub(crate) struct WorkspaceFs {
    root: PathBuf,
    canon_root: PathBuf,
}

impl WorkspaceFs {
    pub(crate) fn open(root: &Path) -> Result<Self, RpcError> {
        let canon_root = fs::canonicalize(root).map_err(|err| {
            RpcError::internal_error(format!("cannot canonicalize workspace root: {err}"))
        })?;
        Ok(Self {
            root: root.to_path_buf(),
            canon_root,
        })
    }

    pub(crate) fn resolve_file(&self, raw: &str, field: &str) -> Result<(PathBuf, String), RpcError> {
        let norm = normalize_rel_path(raw, field, false)?;
        let full = self.root.join(&norm);
        self.verify_contained(&full, field)?;
        Ok((full, norm))
    }

    pub(crate) fn resolve_dir(&self, raw: &str, field: &str) -> Result<(PathBuf, String), RpcError> {
        let norm = normalize_rel_path(raw, field, true)?;
        let full = if norm == "." {
            self.root.clone()
        } else {
            self.root.join(&norm)
        };
        self.verify_contained(&full, field)?;
        Ok((full, norm))
    }

    fn verify_contained(&self, full: &Path, field: &str) -> Result<(), RpcError> {
        let mut cursor = full.to_path_buf();
        loop {
            if cursor.symlink_metadata().is_ok() {
                let canon = fs::canonicalize(&cursor).map_err(|err| {
                    RpcError::invalid_params(format!("invalid path for '{field}': {err}"))
                })?;
                if !canon.starts_with(&self.canon_root) {
                    return Err(RpcError::invalid_params(format!(
                        "'{field}' escapes workspace root"
                    )));
                }
                return Ok(());
            }
            let Some(parent) = cursor.parent() else {
                return Err(RpcError::invalid_params(format!(
                    "'{field}' escapes workspace root"
                )));
            };
            cursor = parent.to_path_buf();
        }
    }

    pub(crate) fn read_optional(&self, path: &Path) -> Result<Option<String>, RpcError> {
        if path.symlink_metadata().is_err() {
            return Ok(None);
        }
        self.verify_contained(path, "knobs_path")?;
        let text = fs::read_to_string(path)
            .map_err(|err| RpcError::internal_error(format!("failed to read knobs file: {err}")))?;
        Ok(Some(text))
    }

    pub(crate) fn write_atomic(&self, path: &Path, content: &str) -> Result<(), RpcError> {
        let Some(parent) = path.parent() else {
            return Err(RpcError::invalid_params("knobs_path has no parent directory"));
        };
        self.verify_contained(parent, "knobs_path")?;
        if !parent.exists() {
            fs::create_dir_all(parent).map_err(|err| {
                RpcError::internal_error(format!("failed to create directory: {err}"))
            })?;
        }
        self.verify_contained(parent, "knobs_path")?;
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| RpcError::invalid_params("invalid knobs_path file name"))?;
        let seq = ATOMIC_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = process::id();
        let tmp_name = format!(".{file_name}.{pid}.{seq}.tmp");
        let tmp_path = parent.join(tmp_name);
        let write_res = (|| -> Result<(), std::io::Error> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp_path)?;
            file.write_all(content.as_bytes())?;
            file.sync_all()?;
            Ok(())
        })();
        if let Err(err) = write_res {
            remove_tmp_quietly(&tmp_path);
            return Err(RpcError::internal_error(format!(
                "failed to write temp knobs file: {err}"
            )));
        }
        if let Err(err) = fs::rename(&tmp_path, path) {
            remove_tmp_quietly(&tmp_path);
            return Err(RpcError::internal_error(format!(
                "failed to finalize knobs file: {err}"
            )));
        }
        Ok(())
    }

    pub(crate) fn discover_knobs(&self, base: &Path) -> Result<Vec<(String, PathBuf)>, RpcError> {
        if !base.exists() {
            return Ok(Vec::new());
        }
        if !base.is_dir() {
            return Err(RpcError::invalid_params("dir must be a directory"));
        }
        let mut found = BTreeMap::new();
        let mut visited = BTreeSet::new();
        self.scan_dir(base, 0, &mut visited, &mut found)?;
        Ok(found.into_iter().collect())
    }

    fn scan_dir(
        &self,
        dir: &Path,
        depth: usize,
        visited: &mut BTreeSet<PathBuf>,
        found: &mut BTreeMap<String, PathBuf>,
    ) -> Result<(), RpcError> {
        if depth > MAX_SCAN_DEPTH {
            return Ok(());
        }
        let canon = match fs::canonicalize(dir) {
            Ok(p) => p,
            Err(_err) => return Ok(()),
        };
        if !canon.starts_with(&self.canon_root) || !visited.insert(canon.clone()) {
            return Ok(());
        }
        let in_knobs_dir = dir
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|name| name == "knobs");
        let entries = fs::read_dir(dir)
            .map_err(|err| RpcError::internal_error(format!("failed to read directory: {err}")))?;
        for entry_res in entries {
            let Ok(entry) = entry_res else {
                continue;
            };
            let entry_path = entry.path();
            let Some(name) = entry_path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if entry_path.is_dir() {
                if SKIP_DIRS.contains(&name) || name.starts_with('.') {
                    continue;
                }
                self.scan_dir(&entry_path, depth.saturating_add(1), visited, found)?;
            } else if entry_path.is_file()
                && is_knob_file(name, in_knobs_dir)
                && let Ok(canon_entry) = fs::canonicalize(&entry_path)
                && canon_entry.starts_with(&self.canon_root)
                && let Ok(rel) = canon_entry.strip_prefix(&self.canon_root)
            {
                found.insert(path_to_slash(rel), canon_entry);
            }
        }
        Ok(())
    }
}

fn remove_tmp_quietly(path: &Path) {
    if let Err(_err) = fs::remove_file(path) {}
}

fn is_knob_file(name: &str, in_knobs_dir: bool) -> bool {
    if name.starts_with('.') {
        return false;
    }
    if name.ends_with(".knobs.json") {
        return true;
    }
    in_knobs_dir && name.ends_with(".json")
}

fn path_to_slash(path: &Path) -> String {
    let parts: Vec<String> = path
        .components()
        .filter_map(|c| match c {
            Component::Normal(seg) => Some(seg.to_string_lossy().into_owned()),
            Component::CurDir | Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                None
            }
        })
        .collect();
    parts.join("/")
}

pub(crate) fn normalize_rel_path(raw: &str, field: &str, allow_dot: bool) -> Result<String, RpcError> {
    if raw.contains('\0') || raw.contains('\\') {
        return Err(RpcError::invalid_params(format!(
            "'{field}' contains illegal path separator or NUL byte"
        )));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return if allow_dot {
            Ok(".".to_owned())
        } else {
            Err(RpcError::invalid_params(format!(
                "'{field}' must not be empty"
            )))
        };
    }
    if trimmed.starts_with('/') || trimmed.starts_with('~') {
        return Err(RpcError::invalid_params(format!(
            "'{field}' must be a relative workspace path"
        )));
    }
    let mut parts: Vec<String> = Vec::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.contains(':') {
                    return Err(RpcError::invalid_params(format!(
                        "'{field}' must not contain drive prefix"
                    )));
                }
                parts.push(s.into_owned());
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(RpcError::invalid_params(format!(
                    "'{field}' escapes workspace root"
                )));
            }
        }
    }
    if parts.is_empty() {
        return if allow_dot {
            Ok(".".to_owned())
        } else {
            Err(RpcError::invalid_params(format!(
                "'{field}' must refer to a file inside workspace root"
            )))
        };
    }
    Ok(parts.join("/"))
}
