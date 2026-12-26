use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use arc_design::bundled;
pub use arc_lsp::{OverlayStore, SourceStore, is_std};

const HELD: [&str; 2] = ["target", "node_modules"];

#[derive(Clone, Copy, Debug, Default)]
pub struct FsStore;

impl SourceStore for FsStore {
    fn read_file(&self, path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }

    fn is_file(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn is_dir(&self, path: &Path) -> bool {
        path.is_dir()
    }

    fn list_files(&self, root: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        walk_fs(root, &mut out);
        out.sort_unstable();
        out.dedup();
        out
    }
}

fn walk_fs(folder: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if name.starts_with('.') || HELD.contains(&name.as_ref()) {
            continue;
        }
        let path = entry.path();
        if kind.is_dir() {
            walk_fs(&path, out);
        } else if is_arc_file(&name) {
            out.push(path);
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct MemoryStore {
    files: BTreeMap<PathBuf, String>,
    dirs: BTreeSet<PathBuf>,
}

impl MemoryStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, path: impl Into<PathBuf>, text: impl Into<String>) {
        let normalized = normalize_path(&path.into());
        let mut parent = normalized.parent();
        while let Some(dir) = parent {
            if dir.as_os_str().is_empty() {
                break;
            }
            self.dirs.insert(dir.to_path_buf());
            parent = dir.parent();
        }
        self.files.insert(normalized, text.into());
    }
}

impl SourceStore for MemoryStore {
    fn read_file(&self, path: &Path) -> Option<String> {
        self.files.get(&normalize_path(path)).cloned()
    }

    fn is_file(&self, path: &Path) -> bool {
        self.files.contains_key(&normalize_path(path))
    }

    fn is_dir(&self, path: &Path) -> bool {
        let normalized = normalize_path(path);
        if self.files.contains_key(&normalized) {
            return false;
        }
        if self.dirs.contains(&normalized) {
            return true;
        }
        if normalized.as_os_str().is_empty() || normalized == Path::new(".") {
            return !self.files.is_empty();
        }
        self.files.keys().any(|key| key.starts_with(&normalized))
    }

    fn list_files(&self, root: &Path) -> Vec<PathBuf> {
        let normalized = normalize_path(root);
        let root_is_dot = normalized.as_os_str().is_empty() || normalized == Path::new(".");
        self.files
            .keys()
            .filter(|path| {
                let inside = root_is_dot || path.starts_with(&normalized);
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                inside && is_arc_file(name)
            })
            .cloned()
            .collect()
    }
}

pub(crate) fn is_arc_file(name: &str) -> bool {
    let path = Path::new(name);
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext == "arcl" || ext == "arql")
}

pub(crate) fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

pub(crate) fn rel_key(norm_root: &Path, path: &Path) -> String {
    let norm_path = normalize_path(path);
    let stripped = if norm_root == Path::new(".") {
        norm_path.as_path()
    } else {
        norm_path.strip_prefix(norm_root).unwrap_or(&norm_path)
    };
    stripped.to_string_lossy().replace('\\', "/")
}

pub(crate) fn bundled_rule(source: &str) -> Option<String> {
    if !is_std(source) {
        return None;
    }
    if source.ends_with(".arql") && bundled(source).is_some() {
        return Some(source.to_owned());
    }
    if !source.ends_with(".arcl") {
        let candidate = format!("{source}.arql");
        if bundled(&candidate).is_some() {
            return Some(candidate);
        }
    }
    None
}

pub(crate) fn read_bundled(key: &str) -> Option<&'static str> {
    bundled(key)
}
