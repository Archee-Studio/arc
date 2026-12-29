use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{ArcDevError, collect_files, rel_display};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExampleFailure {
    pub path: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExamplesReport {
    pub passed: usize,
    pub failed: usize,
    pub failures: Vec<ExampleFailure>,
}

fn is_arcl(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()) == Some("arcl")
}

pub fn check_examples(
    root: &Path,
    arc_bin: &Path,
    dir: &Path,
) -> Result<ExamplesReport, ArcDevError> {
    if !dir.is_dir() {
        return Err(ArcDevError::MissingDir {
            path: dir.display().to_string(),
        });
    }
    let mut files: Vec<PathBuf> = Vec::new();
    collect_files(dir, &is_arcl, &mut files)?;

    let mut passed: usize = 0;
    let mut failures: Vec<ExampleFailure> = Vec::new();

    for file in files {
        let rel = rel_display(root, &file);
        let output = Command::new(arc_bin)
            .arg("check")
            .arg(&file)
            .output()
            .map_err(|source| ArcDevError::Io {
                path: arc_bin.display().to_string(),
                source,
            })?;
        if output.status.success() {
            passed = passed.saturating_add(1);
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
            let detail = if stderr.is_empty() {
                format!("exit code {:?}", output.status.code())
            } else {
                stderr
            };
            failures.push(ExampleFailure { path: rel, detail });
        }
    }

    Ok(ExamplesReport {
        passed,
        failed: failures.len(),
        failures,
    })
}
