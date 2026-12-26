use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use arc_syntax::Lines as _;
use sha2::{Digest as _, Sha256};

use super::toml::{parse_lock_entries, quote};
use super::{LOCK_FILE, Manifest, ManifestError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedDependency {
    pub name: String,
    pub path: Option<String>,
    pub version: Option<String>,
    pub sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lockfile {
    pub dependencies: BTreeMap<String, LockedDependency>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LockDrift {
    MissingLock {
        name: String,
    },
    UnexpectedLock {
        name: String,
    },
    PathMismatch {
        name: String,
        expected: Option<String>,
        actual: Option<String>,
    },
    VersionMismatch {
        name: String,
        expected: Option<String>,
        actual: Option<String>,
    },
    HashMismatch {
        name: String,
        expected: String,
        actual: String,
    },
}

impl fmt::Display for LockDrift {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingLock { name } => {
                write!(f, "dependency `{name}` is missing from {LOCK_FILE}")
            }
            Self::UnexpectedLock { name } => {
                write!(f, "dependency `{name}` is in {LOCK_FILE} but not Arc.toml")
            }
            Self::PathMismatch {
                name,
                expected,
                actual,
            } => write!(
                f,
                "dependency `{name}` path changed: locked {expected:?}, manifest {actual:?}"
            ),
            Self::VersionMismatch {
                name,
                expected,
                actual,
            } => write!(
                f,
                "dependency `{name}` version changed: locked {expected:?}, manifest {actual:?}"
            ),
            Self::HashMismatch {
                name,
                expected,
                actual,
            } => write!(
                f,
                "dependency `{name}` sha256 mismatch: locked {expected}, actual {actual}"
            ),
        }
    }
}

impl Lockfile {
    pub fn load_from_dir(root: &Path) -> Result<Self, ManifestError> {
        let path = root.join(LOCK_FILE);
        let display = path.display().to_string();
        let text = std::fs::read_to_string(&path).map_err(|err| ManifestError::Io {
            file: display.clone(),
            message: err.to_string(),
        })?;
        Self::parse_named(&display, &text)
    }

    pub fn compute(manifest: &Manifest, root: &Path) -> Result<Self, ManifestError> {
        let mut dependencies = BTreeMap::new();
        for (name, dep) in &manifest.dependencies {
            let Some(dep_dir) = manifest.resolve_dep_dir(root, name) else {
                return Err(ManifestError::MissingLocalPath { name: name.clone() });
            };
            let sha256 = hash_dir_sha256(&dep_dir)?;
            dependencies.insert(
                name.clone(),
                LockedDependency {
                    name: name.clone(),
                    path: dep.path.clone(),
                    version: dep.version.clone(),
                    sha256,
                },
            );
        }
        Ok(Self { dependencies })
    }

    pub fn parse(input: &str) -> Result<Self, ManifestError> {
        Self::parse_named(LOCK_FILE, input)
    }

    pub fn parse_named(file: &str, input: &str) -> Result<Self, ManifestError> {
        let entries = parse_lock_entries(file, input)?;
        let mut dependencies = BTreeMap::new();
        for entry in entries {
            let Some(name) = entry.name.filter(|v| !v.trim().is_empty()) else {
                return Err(ManifestError::Invalid {
                    file: file.to_owned(),
                    line: entry.line,
                    message: "missing `name` in `[[dependencies]]`".to_owned(),
                });
            };
            let Some(sha256) = entry.sha256.filter(|v| is_sha256_hex(v)) else {
                return Err(ManifestError::Invalid {
                    file: file.to_owned(),
                    line: entry.line,
                    message: format!("dependency `{name}` has invalid or missing `sha256`"),
                });
            };
            if dependencies.contains_key(&name) {
                return Err(ManifestError::Invalid {
                    file: file.to_owned(),
                    line: entry.line,
                    message: format!("duplicate locked dependency `{name}`"),
                });
            }
            dependencies.insert(
                name.clone(),
                LockedDependency {
                    name,
                    path: entry.path,
                    version: entry.version,
                    sha256,
                },
            );
        }
        Ok(Self { dependencies })
    }

    #[must_use]
    pub fn render_toml(&self) -> String {
        let mut out = String::new();
        for (idx, dep) in self.dependencies.values().enumerate() {
            if idx > 0 {
                out.push('\n');
            }
            out.push_str("[[dependencies]]\n");
            out.line(format_args!("name = {}", quote(&dep.name)));
            if let Some(path) = &dep.path {
                out.line(format_args!("path = {}", quote(path)));
            }
            if let Some(version) = &dep.version {
                out.line(format_args!("version = {}", quote(version)));
            }
            out.line(format_args!("sha256 = {}", quote(&dep.sha256)));
        }
        out
    }

    pub fn verify(
        &self,
        manifest: &Manifest,
        root: &Path,
    ) -> Result<Vec<LockDrift>, ManifestError> {
        let mut drifts = Vec::new();
        for (name, dep) in &manifest.dependencies {
            let Some(locked) = self.dependencies.get(name) else {
                drifts.push(LockDrift::MissingLock { name: name.clone() });
                continue;
            };
            if locked.path != dep.path {
                drifts.push(LockDrift::PathMismatch {
                    name: name.clone(),
                    expected: locked.path.clone(),
                    actual: dep.path.clone(),
                });
            }
            if locked.version != dep.version {
                drifts.push(LockDrift::VersionMismatch {
                    name: name.clone(),
                    expected: locked.version.clone(),
                    actual: dep.version.clone(),
                });
            }
            if let Some(dep_dir) = manifest.resolve_dep_dir(root, name) {
                let actual = hash_dir_sha256(&dep_dir)?;
                if actual != locked.sha256 {
                    drifts.push(LockDrift::HashMismatch {
                        name: name.clone(),
                        expected: locked.sha256.clone(),
                        actual,
                    });
                }
            }
        }
        for name in self.dependencies.keys() {
            if !manifest.dependencies.contains_key(name) {
                drifts.push(LockDrift::UnexpectedLock { name: name.clone() });
            }
        }
        Ok(drifts)
    }

    pub fn verify_strict(&self, manifest: &Manifest, root: &Path) -> Result<(), ManifestError> {
        let drifts = self.verify(manifest, root)?;
        if drifts.is_empty() {
            Ok(())
        } else {
            Err(ManifestError::LockDrift { drifts })
        }
    }
}

pub fn hash_dir_sha256(path: &Path) -> Result<String, ManifestError> {
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    if path.is_file() {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file")
            .to_owned();
        files.push((name, path.to_path_buf()));
    } else if path.is_dir() {
        collect_files(path, path, &mut files)?;
    } else {
        return Err(ManifestError::Io {
            file: path.display().to_string(),
            message: "dependency path does not exist".to_owned(),
        });
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut hasher = Sha256::new();
    for (rel, full) in files {
        let bytes = std::fs::read(&full).map_err(|err| ManifestError::Io {
            file: full.display().to_string(),
            message: err.to_string(),
        })?;
        hash_len(&mut hasher, rel.len());
        hasher.update(rel.as_bytes());
        hash_len(&mut hasher, bytes.len());
        hasher.update(&bytes);
    }
    Ok(hex_lower(&hasher.finalize()))
}

fn collect_files(
    root: &Path,
    dir: &Path,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), ManifestError> {
    let entries = std::fs::read_dir(dir).map_err(|err| ManifestError::Io {
        file: dir.display().to_string(),
        message: err.to_string(),
    })?;
    for entry in entries {
        let entry = entry.map_err(|err| ManifestError::Io {
            file: dir.display().to_string(),
            message: err.to_string(),
        })?;
        let path = entry.path();
        if path.is_dir() {
            let skip = matches!(
                path.file_name().and_then(|n| n.to_str()),
                Some(".git" | "target" | "node_modules")
            );
            if !skip {
                collect_files(root, &path, out)?;
            }
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str());
        if !matches!(ext, Some("arcl" | "arql")) {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        out.push((rel, path));
    }
    Ok(())
}

fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hash_len(hasher: &mut Sha256, len: usize) {
    hasher.update(u64::try_from(len).unwrap_or(u64::MAX).to_le_bytes());
}

fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for &byte in bytes {
        let hi = usize::from(byte >> 4);
        let lo = usize::from(byte & 0x0f);
        if let Some(&ch) = DIGITS.get(hi) {
            out.push(char::from(ch));
        }
        if let Some(&ch) = DIGITS.get(lo) {
            out.push(char::from(ch));
        }
    }
    out
}
