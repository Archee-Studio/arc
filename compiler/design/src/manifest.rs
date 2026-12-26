mod lock;
mod toml;

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Component, Path, PathBuf};

pub use lock::{LockDrift, LockedDependency, Lockfile, hash_dir_sha256};

pub const MANIFEST_FILE: &str = "Arc.toml";
pub const LOCK_FILE: &str = "Arc.lock";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    pub name: String,
    pub path: Option<String>,
    pub version: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    pub dependencies: BTreeMap<String, Dependency>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestError {
    Io {
        file: String,
        message: String,
    },
    Syntax {
        file: String,
        line: usize,
        message: String,
    },
    Invalid {
        file: String,
        line: usize,
        message: String,
    },
    MissingLocalPath {
        name: String,
    },
    LockDrift {
        drifts: Vec<LockDrift>,
    },
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { file, message } => write!(f, "{file}: {message}"),
            Self::Syntax {
                file,
                line,
                message,
            } => write!(f, "{file}:{line}: {message}"),
            Self::Invalid {
                file,
                line,
                message,
            } => write!(f, "{file}:{line}: {message}"),
            Self::MissingLocalPath { name } => {
                write!(f, "dependency `{name}` has no local path to hash")
            }
            Self::LockDrift { drifts } => {
                let parts: Vec<String> = drifts.iter().map(ToString::to_string).collect();
                write!(f, "Arc.lock verification failed: {}", parts.join("; "))
            }
        }
    }
}

impl std::error::Error for ManifestError {}

impl Manifest {
    pub fn load_from_dir(root: &Path) -> Result<Self, ManifestError> {
        let path = root.join(MANIFEST_FILE);
        let display = path.display().to_string();
        let text = std::fs::read_to_string(&path).map_err(|err| ManifestError::Io {
            file: display.clone(),
            message: err.to_string(),
        })?;
        Self::parse_named(&display, &text)
    }

    pub fn parse(input: &str) -> Result<Self, ManifestError> {
        Self::parse_named(MANIFEST_FILE, input)
    }

    pub fn parse_named(file: &str, input: &str) -> Result<Self, ManifestError> {
        let entries = toml::parse_dependencies(file, input)?;
        let mut dependencies = BTreeMap::new();
        for (line, dep) in entries {
            if !valid_dep_name(&dep.name) {
                return Err(ManifestError::Invalid {
                    file: file.to_owned(),
                    line,
                    message: format!("invalid dependency name `{}`", dep.name),
                });
            }
            if dep.path.is_none() && dep.version.is_none() {
                return Err(ManifestError::Invalid {
                    file: file.to_owned(),
                    line,
                    message: format!(
                        "dependency `{}` must specify `path`, `version`, or both",
                        dep.name
                    ),
                });
            }
            if dependencies.contains_key(&dep.name) {
                return Err(ManifestError::Invalid {
                    file: file.to_owned(),
                    line,
                    message: format!("duplicate dependency `{}`", dep.name),
                });
            }
            dependencies.insert(dep.name.clone(), dep);
        }
        Ok(Self { dependencies })
    }

    #[must_use]
    pub fn resolve_dep_dir(&self, root: &Path, name: &str) -> Option<PathBuf> {
        let dep = self.dependencies.get(name)?;
        let rel = dep.path.as_deref()?;
        let dep_path = Path::new(rel);
        let joined = if dep_path.is_absolute() {
            dep_path.to_path_buf()
        } else {
            root.join(dep_path)
        };
        Some(normalize_path(&joined))
    }

    #[must_use]
    pub fn resolve_use(&self, root: &Path, import: &str) -> Option<PathBuf> {
        let (dep_name, rest) = match import.split_once('/') {
            Some((head, tail)) => (head, Some(tail)),
            None => (import, None),
        };
        let dep_dir = self.resolve_dep_dir(root, dep_name)?;
        let rel = match rest {
            Some(tail) if !tail.is_empty() => {
                if Path::new(tail).components().any(|comp| {
                    matches!(
                        comp,
                        Component::ParentDir | Component::RootDir | Component::Prefix(_)
                    )
                }) {
                    return None;
                }
                if tail.ends_with(".arcl") {
                    tail.to_owned()
                } else {
                    format!("{tail}.arcl")
                }
            }
            _ => {
                let lib = dep_dir.join("lib.arcl");
                if lib.is_file() {
                    "lib.arcl".to_owned()
                } else {
                    format!("{dep_name}.arcl")
                }
            }
        };
        Some(normalize_path(&dep_dir.join(rel)))
    }

    #[must_use]
    pub fn resolve_use_key(&self, root: &Path, import: &str) -> Option<String> {
        let path = self.resolve_use(root, import)?;
        Some(path.to_string_lossy().replace('\\', "/"))
    }
}

fn valid_dep_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

#[must_use]
pub fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                let can_pop = matches!(out.components().next_back(), Some(Component::Normal(_)));
                if can_pop {
                    out.pop();
                } else {
                    out.push(component);
                }
            }
            other => out.push(other),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

#[cfg(test)]
#[path = "manifest/manifest.test.rs"]
mod tests;
