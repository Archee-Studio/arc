pub mod audit;
pub mod docs;
pub mod examples;
mod scanner;
pub mod sig;

use std::io;
use std::path::{Path, PathBuf};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ArcDevError {
    #[error("i/o error at {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: io::Error,
    },
    #[error("malformed pub declaration at {path}:{line}: {detail}")]
    MalformedPubDecl {
        path: String,
        line: usize,
        detail: String,
    },
    #[error("missing directory: {path}")]
    MissingDir { path: String },
    #[error("invalid utf-8 in {path}: {source}")]
    Utf8 {
        path: String,
        #[source]
        source: std::string::FromUtf8Error,
    },
}

pub fn read_text(path: &Path) -> Result<String, ArcDevError> {
    let bytes = std::fs::read(path).map_err(|source| ArcDevError::Io {
        path: path.display().to_string(),
        source,
    })?;
    String::from_utf8(bytes).map_err(|source| ArcDevError::Utf8 {
        path: path.display().to_string(),
        source,
    })
}

pub fn write_text(path: &Path, content: &str) -> Result<(), ArcDevError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|source| ArcDevError::Io {
            path: parent.display().to_string(),
            source,
        })?;
    }
    std::fs::write(path, content).map_err(|source| ArcDevError::Io {
        path: path.display().to_string(),
        source,
    })
}

pub fn collect_files(
    dir: &Path,
    predicate: &dyn Fn(&Path) -> bool,
    out: &mut Vec<PathBuf>,
) -> Result<(), ArcDevError> {
    if !dir.exists() {
        return Ok(());
    }
    let entries = std::fs::read_dir(dir).map_err(|source| ArcDevError::Io {
        path: dir.display().to_string(),
        source,
    })?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| ArcDevError::Io {
            path: dir.display().to_string(),
            source,
        })?;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if meta.is_dir() {
            if file_name == ".git" || file_name == "target" {
                continue;
            }
            collect_files(&path, predicate, out)?;
        } else if meta.is_file() && predicate(&path) {
            out.push(path);
        }
    }
    Ok(())
}

pub fn rel_display(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(strip_err) => {
            let _ = strip_err;
            path.to_string_lossy().replace('\\', "/")
        }
    }
}
