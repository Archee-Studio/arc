use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use arc_sys::fs::{Fs, FsError, NativeFs, normalize_path};

use crate::lsp::doc::OpenDoc;

fn hex(byte: Option<&u8>) -> Option<u8> {
    let digit = char::from(*byte?).to_digit(16)?;
    u8::try_from(digit).ok()
}

#[must_use]
pub fn path_of(uri: &str) -> Option<PathBuf> {
    let raw = uri.strip_prefix("file://")?.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut at = 0_usize;
    while let Some(&byte) = raw.get(at) {
        let pair = (hex(raw.get(at.saturating_add(1))), hex(raw.get(at.saturating_add(2))));
        if let (b'%', (Some(high), Some(low))) = (byte, pair) {
            out.push(high.saturating_mul(16).saturating_add(low));
            at = at.saturating_add(3);
        } else {
            out.push(byte);
            at = at.saturating_add(1);
        }
    }
    let text = String::from_utf8(out).ok()?;
    let drive = text.strip_prefix('/').filter(|rest| rest.as_bytes().get(1) == Some(&b':'));
    Some(PathBuf::from(drive.unwrap_or(&text)))
}

#[must_use]
pub fn uri_of(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from(if text.starts_with('/') { "file://" } else { "file:///" });
    for byte in text.bytes() {
        let plain = byte.is_ascii_alphanumeric() || b"/-_.~:".contains(&byte);
        if plain {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub folder: PathBuf,
    pub path: String,
}

impl Place {
    #[must_use]
    pub fn of(uri: &str, root: &Path) -> Self {
        let whole = path_of(uri).unwrap_or_else(|| PathBuf::from(uri.rsplit([':', '/']).next().unwrap_or(uri)));
        let folder = if whole.starts_with(root) {
            root
        } else {
            whole.parent().unwrap_or(root)
        };
        let path = whole.strip_prefix(folder).unwrap_or(&whole);
        Self {
            path: path.to_string_lossy().replace('\\', "/"),
            folder: folder.to_path_buf(),
        }
    }

    #[must_use]
    pub fn whole(&self) -> PathBuf {
        self.folder.join(&self.path)
    }
}

pub(crate) struct Desk<'a> {
    open: &'a BTreeMap<String, OpenDoc>,
    folder: &'a Path,
    disk: Option<NativeFs>,
}

impl<'a> Desk<'a> {
    pub(crate) fn new(open: &'a BTreeMap<String, OpenDoc>, folder: &'a Path) -> Self {
        Self {
            open,
            folder,
            disk: NativeFs::new(folder).ok(),
        }
    }

    pub(crate) fn paths(&self) -> Vec<String> {
        let here = self.open.values().filter(|doc| doc.place.folder == self.folder);
        here.map(|doc| doc.place.path.clone()).collect()
    }

    fn opened(&self, path: &str) -> Option<&OpenDoc> {
        let whole = self.folder.join(normalize_path(path).ok()?);
        self.open.values().find(|doc| doc.place.whole() == whole)
    }

    fn disk(&self, path: &str) -> Result<&NativeFs, FsError> {
        self.disk.as_ref().ok_or_else(|| FsError::NotFound { path: path.to_owned() })
    }
}

impl Fs for Desk<'_> {
    fn read(&self, path: &str) -> Result<Vec<u8>, FsError> {
        match self.opened(path) {
            Some(doc) => Ok(doc.text.as_bytes().to_vec()),
            None => self.disk(path)?.read(path),
        }
    }

    fn exists(&self, path: &str) -> Result<bool, FsError> {
        if self.opened(path).is_some() {
            return Ok(true);
        }
        self.disk.as_ref().map_or(Ok(false), |disk| disk.exists(path))
    }

    fn write_atomic(&mut self, path: &str, _data: &[u8]) -> Result<(), FsError> {
        Err(FsError::Escape { path: path.to_owned() })
    }

    fn list(&self, dir: &str) -> Result<Vec<String>, FsError> {
        self.disk(dir)?.list(dir)
    }

    fn is_dir(&self, path: &str) -> Result<bool, FsError> {
        self.disk.as_ref().map_or(Ok(false), |disk| disk.is_dir(path))
    }

    fn remove(&mut self, path: &str) -> Result<(), FsError> {
        Err(FsError::Escape { path: path.to_owned() })
    }
}
