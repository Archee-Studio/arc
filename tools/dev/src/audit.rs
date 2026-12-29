use std::path::{Path, PathBuf};

use crate::{ArcDevError, collect_files, rel_display};

pub const DEFAULT_MAX_TOKENS: usize = 5_000;
const BYTES_PER_TOKEN: usize = 4;

const AUDIT_DIRS: &[&str] = &[
    "sys",
    "kernel",
    "compiler",
    "pkg",
    "std",
    "kits",
    "sdk",
    "cli",
    "tools",
    "mirror",
    "docs",
    "skills",
];

const AUDIT_EXTS: &[&str] = &["rs", "blood", "arcl", "md"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSize {
    pub path: String,
    pub bytes: usize,
    pub tokens: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditReport {
    pub max_tokens: usize,
    pub scanned_files: usize,
    pub top_files: Vec<FileSize>,
    pub violations: Vec<FileSize>,
}

fn is_audited_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| AUDIT_EXTS.contains(&ext))
}

pub fn audit_size(root: &Path, max_tokens: usize) -> Result<AuditReport, ArcDevError> {
    let mut files: Vec<PathBuf> = Vec::new();
    for rel_dir in AUDIT_DIRS {
        let dir = root.join(rel_dir);
        if dir.is_dir() {
            collect_files(&dir, &is_audited_file, &mut files)?;
        }
    }
    files.sort();
    files.dedup();

    let mut sized: Vec<FileSize> = Vec::with_capacity(files.len());
    for file in files {
        let meta = std::fs::metadata(&file).map_err(|source| ArcDevError::Io {
            path: file.display().to_string(),
            source,
        })?;
        let bytes = usize::try_from(meta.len()).unwrap_or(usize::MAX);
        sized.push(FileSize {
            path: rel_display(root, &file),
            bytes,
            tokens: bytes.div_ceil(BYTES_PER_TOKEN),
        });
    }

    sized.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    let top_files = sized.iter().take(10).cloned().collect();
    let violations = sized
        .iter()
        .filter(|entry| entry.tokens > max_tokens)
        .cloned()
        .collect();

    Ok(AuditReport {
        max_tokens,
        scanned_files: sized.len(),
        top_files,
        violations,
    })
}
