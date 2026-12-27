use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::str::FromStr as _;
use std::sync::Arc;
use std::time::SystemTime;

use arc_design::{Library, Parsed, bundled, bundled_parsed, share};
use arc_syntax::Lines as _;
use lsp_types::Uri;

type Stamp = (SystemTime, u64);

pub fn is_std(key: &str) -> bool {
    key.starts_with("std/")
}

pub trait SourceStore {
    fn read_file(&self, path: &Path) -> Option<String>;
    fn is_file(&self, path: &Path) -> bool;
    fn is_dir(&self, path: &Path) -> bool;
    fn list_files(&self, root: &Path) -> Vec<PathBuf>;

    fn read_source(&self, key: &str) -> Option<String> {
        bundled(key)
            .map(str::to_owned)
            .or_else(|| self.read_file(Path::new(key)))
    }
}

#[derive(Debug)]
pub struct OverlayStore {
    root: PathBuf,
    shelf: PathBuf,
    pub(crate) open: BTreeMap<String, Arc<Parsed>>,
    disk: RefCell<HashMap<String, (Stamp, Arc<Parsed>)>>,
    stock: OnceCell<Vec<Arc<Parsed>>>,
}

pub(crate) type Store = OverlayStore;

const HELD: [&str; 2] = ["target", "node_modules"];

fn plain(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn normalized_key(path: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::RootDir if parts.is_empty() => parts.push(String::new()),
            std::path::Component::RootDir => {}
            other => parts.push(other.as_os_str().to_string_lossy().into_owned()),
        }
    }
    match parts.as_slice() {
        [only] if only.is_empty() => "/".to_owned(),
        _ => parts.join("/"),
    }
}

pub(crate) fn path_of(uri: &Uri) -> Option<PathBuf> {
    let text = uri.as_str().strip_prefix("file://")?;
    let text = text.get(text.find('/')?..)?;
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        if byte == b'%' {
            let pair = [rest.next()?, rest.next()?];
            let digits = std::str::from_utf8(&pair).ok()?;
            bytes.push(u8::from_str_radix(digits, 16).ok()?);
        } else {
            bytes.push(byte);
        }
    }
    let text = String::from_utf8(bytes).ok()?;
    let drive = text
        .strip_prefix('/')
        .filter(|rest| rest.get(1..2) == Some(":"));
    Some(PathBuf::from(drive.unwrap_or(&text)))
}

pub(crate) fn uri_of(path: &Path) -> Option<Uri> {
    let text = plain(path);
    let mut out = String::from("file://");
    if !text.starts_with('/') {
        out.push('/');
    }
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.add(format_args!("%{byte:02X}"));
        }
    }
    Uri::from_str(&out).ok()
}

impl OverlayStore {
    #[must_use]
    pub fn new(root: PathBuf, shelf: PathBuf) -> Self {
        Self {
            root,
            shelf,
            open: BTreeMap::new(),
            disk: RefCell::default(),
            stock: OnceCell::new(),
        }
    }

    pub fn insert_open(&mut self, name: impl Into<String>, text: impl Into<String>) {
        let name = name.into();
        let parsed = Parsed::new(&name, text);
        self.open.insert(name, parsed);
    }

    pub fn remove_open(&mut self, name: &str) {
        self.open.remove(name);
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn key_for(&self, path: &Path) -> Option<String> {
        let inside = path.strip_prefix(&self.root).ok()?;
        let key = normalized_key(inside);
        (!is_std(&key)).then_some(key)
    }

    fn open_text(&self, path: &Path) -> Option<String> {
        if let Some(key) = self.key_for(path)
            && let Some(parsed) = self.open.get(&key)
        {
            return Some(parsed.source.text.clone());
        }
        let raw = plain(path);
        self.open.get(&raw).map(|parsed| parsed.source.text.clone())
    }

    fn has_open(&self, path: &Path) -> bool {
        if let Some(key) = self.key_for(path)
            && self.open.contains_key(&key)
        {
            return true;
        }
        self.open.contains_key(&plain(path))
    }

    pub(crate) fn name(&self, uri: &Uri) -> Option<String> {
        let path = path_of(uri)?;
        if let Ok(inside) = path.strip_prefix(&self.shelf) {
            return Some(format!("std/{}", plain(inside)));
        }
        let inside = path.strip_prefix(&self.root).map(plain);
        Some(match inside {
            Ok(inside) if !is_std(&inside) => inside,
            _ => plain(&path),
        })
    }

    pub(crate) fn uri(&self, name: &str) -> Option<Uri> {
        if let Some(text) = bundled(name) {
            let path = self.shelf.join(name.strip_prefix("std/")?);
            if std::fs::read_to_string(&path).ok().as_deref() != Some(text) {
                std::fs::create_dir_all(path.parent()?).ok()?;
                arc_syntax::keep(&path, text.as_bytes()).ok()?;
            }
            return uri_of(&path);
        }
        uri_of(&self.root.join(name))
    }

    pub(crate) fn parsed(&self, name: &str) -> Option<Arc<Parsed>> {
        if let Some(parsed) = bundled_parsed(name) {
            return Some(parsed);
        }
        if let Some(open) = self.open.get(name) {
            return Some(Arc::clone(open));
        }
        let path = self.root.join(name);
        let data = std::fs::metadata(&path).ok()?;
        let stamp = (data.modified().ok()?, data.len());
        if let Some((held, parsed)) = self.disk.borrow().get(name)
            && *held == stamp
        {
            return Some(Arc::clone(parsed));
        }
        let parsed = Parsed::new(name, std::fs::read_to_string(&path).ok()?);
        let held = (stamp, Arc::clone(&parsed));
        self.disk.borrow_mut().insert(name.to_owned(), held);
        Some(parsed)
    }

    pub(crate) fn library(
        &self,
        name: &str,
    ) -> (Library, Vec<arc_syntax::Report>, BTreeSet<String>) {
        let asked = RefCell::new(BTreeSet::new());
        let (library, reports) = Library::open(name, &|name| {
            asked.borrow_mut().insert(name.to_owned());
            self.parsed(name)
        });
        (library, reports, asked.into_inner())
    }

    pub(crate) fn stock(&self) -> &[Arc<Parsed>] {
        self.stock.get_or_init(|| {
            let names = share().parts.iter().map(|(name, _)| format!("std/{name}"));
            names.filter_map(|name| self.parsed(&name)).collect()
        })
    }

    fn gather(&self, folder: &Path, out: &mut BTreeSet<String>) {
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
            if kind.is_dir() {
                self.gather(&entry.path(), out);
            } else if name.ends_with(".arcl") || name.ends_with(".arql") {
                let uri = uri_of(&entry.path());
                out.extend(uri.and_then(|uri| self.name(&uri)));
            }
        }
    }

    pub(crate) fn everything(&self) -> BTreeSet<String> {
        let mut out: BTreeSet<String> = self.open.keys().cloned().collect();
        self.gather(&self.root, &mut out);
        out
    }

    pub(crate) fn beside(&self, name: &str) -> Vec<String> {
        let path = self.root.join(name);
        let mut out = Vec::new();
        for entry in path
            .parent()
            .and_then(|folder| std::fs::read_dir(folder).ok())
            .into_iter()
            .flatten()
            .flatten()
        {
            let file = entry.file_name();
            let stem = file
                .to_string_lossy()
                .strip_suffix(".arcl")
                .map(str::to_owned);
            out.extend(stem.filter(|stem| {
                path.file_stem()
                    .is_none_or(|own| own.to_string_lossy() != *stem)
            }));
        }
        out.sort();
        out
    }
}

fn collect_paths(folder: &Path, out: &mut BTreeSet<PathBuf>) {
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
            collect_paths(&path, out);
        } else if name.ends_with(".arcl") || name.ends_with(".arql") {
            out.insert(path);
        }
    }
}

impl SourceStore for OverlayStore {
    fn read_file(&self, path: &Path) -> Option<String> {
        if let Some(text) = self.open_text(path) {
            return Some(text);
        }
        std::fs::read_to_string(path).ok()
    }

    fn is_file(&self, path: &Path) -> bool {
        self.has_open(path) || path.is_file()
    }

    fn is_dir(&self, path: &Path) -> bool {
        if self.has_open(path) {
            return false;
        }
        if path.is_dir() {
            return true;
        }
        let Some(key) = self.key_for(path) else {
            return false;
        };
        if key.is_empty() {
            return !self.open.is_empty();
        }
        let prefix = format!("{key}/");
        self.open.keys().any(|name| name.starts_with(&prefix))
    }

    fn list_files(&self, root: &Path) -> Vec<PathBuf> {
        let mut out = BTreeSet::new();
        let root_key = self.key_for(root);
        let prefix = root_key
            .as_deref()
            .filter(|k| !k.is_empty())
            .map(|k| format!("{k}/"));
        for name in self.open.keys() {
            if !(name.ends_with(".arcl") || name.ends_with(".arql")) {
                continue;
            }
            if is_std(name) {
                continue;
            }
            let full = if Path::new(name).is_absolute() {
                PathBuf::from(name)
            } else {
                self.root.join(name)
            };
            let under_root = match (&root_key, &prefix) {
                (Some(k), None) if k.is_empty() => full.starts_with(&self.root),
                (Some(_), Some(p)) => name.starts_with(p),
                _ => full.starts_with(root),
            };
            if under_root {
                out.insert(full);
            }
        }
        collect_paths(root, &mut out);
        out.into_iter().collect()
    }
}
