mod verify;

use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};

use arc_syntax::Lines as _;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::folder::deps::{
    LockedDep, ensure_unique_locked_dep, parse_locked_dep_section, render_locked_deps,
    validate_and_sort_deps, verify_locked_deps,
};
use crate::folder::manifest::Manifest;
use crate::folder::manifest::toml::{Entry, Section, SectionKind, parse_document, quote_string};
use crate::folder::pack::{hash_standard, is_directory_pack, load_pack, sha256_hex};
use crate::folder::project::{FsStore, SourceStore, read_pack_bytes, resolve_standard};

pub const LOCK_FILE: &str = "Arc.lock";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedStandard {
    pub profile: String,
    pub hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedPack {
    pub name: String,
    pub source: String,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lockfile {
    pub arc_version: String,
    pub standard: LockedStandard,
    pub packs: Vec<LockedPack>,
    #[serde(default)]
    pub deps: Vec<LockedDep>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LockDrift {
    VersionMismatch {
        expected: String,
        actual: String,
    },
    StandardMismatch {
        expected_profile: String,
        actual_profile: String,
        expected_hash: String,
        actual_hash: String,
    },
    MissingPack {
        name: String,
        source: String,
    },
    UnexpectedPack {
        name: String,
        source: String,
    },
    PackHashMismatch {
        name: String,
        source: String,
        expected_sha256: String,
        actual_sha256: String,
    },
    MissingDep {
        package: String,
    },
    UnexpectedDep {
        package: String,
    },
    DepVersionMismatch {
        package: String,
        expected_version: String,
        actual_version: String,
    },
    DepHashMismatch {
        package: String,
        expected_sha256: String,
        actual_sha256: String,
    },
}

impl fmt::Display for LockDrift {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::VersionMismatch { expected, actual } => {
                write!(f, "arc version drift: locked {expected}, running {actual}")
            }
            Self::StandardMismatch {
                expected_profile,
                actual_profile,
                expected_hash,
                actual_hash,
            } => {
                if expected_profile != actual_profile {
                    write!(
                        f,
                        "standard profile drift: locked {expected_profile}, resolved {actual_profile}"
                    )
                } else {
                    write!(
                        f,
                        "standard `{expected_profile}` facet hash drift: locked {expected_hash}, current {actual_hash}"
                    )
                }
            }
            Self::MissingPack { name, source } => {
                write!(f, "pack `{name}` ({source}) is locked but no longer listed")
            }
            Self::UnexpectedPack { name, source } => {
                write!(
                    f,
                    "pack `{name}` ({source}) is listed but missing from Arc.lock"
                )
            }
            Self::PackHashMismatch {
                name,
                source,
                expected_sha256,
                actual_sha256,
            } => {
                write!(
                    f,
                    "pack `{name}` ({source}) hash drift: locked {expected_sha256}, current {actual_sha256}"
                )
            }
            Self::MissingDep { package } => {
                write!(f, "dep `{package}` is locked but missing from resolved set")
            }
            Self::UnexpectedDep { package } => {
                write!(f, "dep `{package}` is resolved but missing from Arc.lock")
            }
            Self::DepVersionMismatch {
                package,
                expected_version,
                actual_version,
            } => {
                write!(
                    f,
                    "dep `{package}` version drift: locked {expected_version}, resolved {actual_version}"
                )
            }
            Self::DepHashMismatch {
                package,
                expected_sha256,
                actual_sha256,
            } => {
                write!(
                    f,
                    "dep `{package}` hash drift: locked {expected_sha256}, current {actual_sha256}"
                )
            }
        }
    }
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum LockError {
    #[error("{file}: cannot read lockfile: {message}")]
    Io { file: String, message: String },
    #[error("{file}:{line}: {message}")]
    Syntax {
        file: String,
        line: usize,
        message: String,
    },
    #[error("{file}:{line}: {message}")]
    Invalid {
        file: String,
        line: usize,
        message: String,
    },
    #[error("cannot resolve standard profile `{profile}`: {reason}")]
    Standard {
        profile: String,
        reason: &'static str,
    },
    #[error("pack source `{pack}` is invalid: must stay relative to the project root")]
    InvalidPackPath { pack: String },
    #[error("bundled pack `{pack}` not found")]
    MissingPack { pack: String },
    #[error("cannot read pack `{pack}` at {}: {message}", path.display())]
    ReadPack {
        pack: String,
        path: PathBuf,
        message: String,
    },
    #[error("{file}:{line}: {message}")]
    InvalidPack {
        file: String,
        line: usize,
        message: String,
    },
}

impl Lockfile {
    pub fn compute(manifest: &Manifest, root: &Path) -> Result<Self, LockError> {
        Self::compute_with(manifest, root, &FsStore)
    }

    pub fn compute_with(
        manifest: &Manifest,
        root: &Path,
        store: &dyn SourceStore,
    ) -> Result<Self, LockError> {
        Self::compute_with_deps(manifest, root, store, &[])
    }

    pub fn compute_with_deps(
        manifest: &Manifest,
        root: &Path,
        store: &dyn SourceStore,
        resolved_deps: &[LockedDep],
    ) -> Result<Self, LockError> {
        let profile = resolve_standard(manifest);
        let language = manifest.standard.language.clone();
        let overlay = manifest.standard.overlay.clone();
        let hash = hash_standard(
            &profile,
            language.as_deref(),
            overlay.as_deref(),
            root,
            store,
        )?;

        let mut packs = Vec::with_capacity(manifest.packs.len());
        for pack in &manifest.packs {
            if is_directory_pack(&pack.source, root, store) {
                let loaded = load_pack(&pack.name, &pack.source, root, store)?;
                packs.push(LockedPack {
                    name: pack.name.clone(),
                    source: pack.source.clone(),
                    sha256: loaded.digest_sha256(),
                    version: Some(loaded.manifest.pack.version),
                    kind: Some(loaded.manifest.pack.kind),
                });
            } else {
                let bytes = read_pack_bytes(&pack.source, root, store)?;
                packs.push(LockedPack {
                    name: pack.name.clone(),
                    source: pack.source.clone(),
                    sha256: sha256_hex(&bytes),
                    version: None,
                    kind: None,
                });
            }
        }
        packs.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.source.cmp(&b.source)));
        let deps = validate_and_sort_deps(manifest, resolved_deps)?;

        Ok(Self {
            arc_version: env!("CARGO_PKG_VERSION").to_owned(),
            standard: LockedStandard {
                profile,
                hash,
                language,
                overlay,
            },
            packs,
            deps,
        })
    }

    #[must_use]
    pub fn render_toml(&self) -> String {
        let cap = self.packs.len().saturating_mul(160).saturating_add(128);
        let mut out = String::with_capacity(cap);
        out.line(format_args!(
            "arc_version = {}",
            quote_string(&self.arc_version)
        ));
        out.push('\n');
        out.push_str("[standard]\n");
        out.line(format_args!(
            "profile = {}",
            quote_string(&self.standard.profile)
        ));
        out.line(format_args!("hash = {}", quote_string(&self.standard.hash)));
        if let Some(language) = &self.standard.language {
            out.line(format_args!("language = {}", quote_string(language)));
        }
        if let Some(overlay) = &self.standard.overlay {
            out.line(format_args!("overlay = {}", quote_string(overlay)));
        }
        for pack in &self.packs {
            out.push('\n');
            out.push_str("[[packs]]\n");
            out.line(format_args!("name = {}", quote_string(&pack.name)));
            out.line(format_args!("source = {}", quote_string(&pack.source)));
            out.line(format_args!("sha256 = {}", quote_string(&pack.sha256)));
            if let Some(version) = &pack.version {
                out.line(format_args!("version = {}", quote_string(version)));
            }
            if let Some(kind) = &pack.kind {
                out.line(format_args!("kind = {}", quote_string(kind)));
            }
        }
        if !self.deps.is_empty() {
            render_locked_deps(&mut out, &self.deps);
        }
        out
    }

    pub fn parse_file(path: &Path) -> Result<Self, LockError> {
        let display = path.display().to_string();
        let text = std::fs::read_to_string(path).map_err(|err| LockError::Io {
            file: display.clone(),
            message: err.to_string(),
        })?;
        Self::parse_named(&display, &text)
    }

    pub fn parse(input: &str) -> Result<Self, LockError> {
        Self::parse_named(LOCK_FILE, input)
    }

    pub fn parse_named(file: &str, input: &str) -> Result<Self, LockError> {
        let doc = parse_document(input).map_err(|err| LockError::Syntax {
            file: file.to_owned(),
            line: err.line,
            message: err.message,
        })?;

        let mut arc_version = None;
        for entry in &doc.root {
            if entry.key == "arc_version" {
                if arc_version.is_some() {
                    return Err(invalid(file, entry.line, "duplicate key `arc_version`"));
                }
                arc_version = Some(entry.value.clone());
            } else {
                return Err(invalid(
                    file,
                    entry.line,
                    format!("unexpected top-level key `{}`", entry.key),
                ));
            }
        }
        let arc_version = arc_version
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| invalid(file, 1, "missing required key `arc_version`"))?;

        let mut standard = None;
        let mut packs = Vec::with_capacity(doc.sections.len());
        let mut deps = Vec::new();

        for section in &doc.sections {
            match section.name.as_str() {
                "standard" => {
                    if section.kind != SectionKind::Table {
                        return Err(invalid(
                            file,
                            section.line,
                            "section `standard` must use `[standard]`",
                        ));
                    }
                    if standard.is_some() {
                        return Err(invalid(
                            file,
                            section.line,
                            "duplicate section `[standard]`",
                        ));
                    }
                    standard = Some(parse_standard(file, section)?);
                }
                "packs" => {
                    if section.kind != SectionKind::Array {
                        return Err(invalid(
                            file,
                            section.line,
                            "section `packs` must use `[[packs]]`",
                        ));
                    }
                    packs.push(parse_pack(file, section)?);
                }
                "deps" => {
                    if section.kind != SectionKind::Array {
                        return Err(invalid(
                            file,
                            section.line,
                            "section `deps` must use `[[deps]]`",
                        ));
                    }
                    let dep = parse_locked_dep_section(file, section)?;
                    ensure_unique_locked_dep(file, section.line, &deps, &dep)?;
                    deps.push(dep);
                }
                other => {
                    return Err(invalid(
                        file,
                        section.line,
                        format!("unknown section `{other}`"),
                    ));
                }
            }
        }

        let standard =
            standard.ok_or_else(|| invalid(file, 1, "missing required section `[standard]`"))?;
        Ok(Self {
            arc_version,
            standard,
            packs,
            deps,
        })
    }

    #[must_use]
    pub fn verify(&self, actual: &Self) -> Vec<LockDrift> {
        let mut drift = Vec::new();
        if self.arc_version != actual.arc_version {
            drift.push(LockDrift::VersionMismatch {
                expected: self.arc_version.clone(),
                actual: actual.arc_version.clone(),
            });
        }
        if self.standard.profile != actual.standard.profile
            || self.standard.hash != actual.standard.hash
            || self.standard.language != actual.standard.language
            || self.standard.overlay != actual.standard.overlay
        {
            drift.push(LockDrift::StandardMismatch {
                expected_profile: self.standard.profile.clone(),
                actual_profile: actual.standard.profile.clone(),
                expected_hash: self.standard.hash.clone(),
                actual_hash: actual.standard.hash.clone(),
            });
        }
        verify::packs(&self.packs, &actual.packs, &mut drift);
        verify_locked_deps(&self.deps, &actual.deps, &mut drift);
        drift
    }
}

fn invalid(file: &str, line: usize, message: impl Into<String>) -> LockError {
    LockError::Invalid {
        file: file.to_owned(),
        line,
        message: message.into(),
    }
}

fn unique_entries(file: &str, section: &Section) -> Result<(), LockError> {
    let entries = &section.entries;
    let dup = if entries.len() <= 16 {
        entries
            .iter()
            .enumerate()
            .find(|(i, e)| {
                entries
                    .get(..*i)
                    .is_some_and(|p| p.iter().any(|x| x.key == e.key))
            })
            .map(|(_, e)| e)
    } else {
        let mut seen = HashSet::with_capacity(entries.len());
        entries.iter().find(|e| !seen.insert(e.key.as_str()))
    };
    dup.map_or(Ok(()), |e| {
        Err(invalid(
            file,
            e.line,
            format!("duplicate key `{}` in `{}`", e.key, section.name),
        ))
    })
}

fn text_entry(file: &str, entry: &Entry) -> Result<String, LockError> {
    if entry.list.is_some() {
        return Err(invalid(
            file,
            entry.line,
            format!("key `{}` expects a quoted string", entry.key),
        ));
    }
    Ok(entry.value.clone())
}

fn parse_standard(file: &str, section: &Section) -> Result<LockedStandard, LockError> {
    unique_entries(file, section)?;
    let mut profile = None;
    let mut hash = None;
    let mut language = None;
    let mut overlay = None;
    for entry in &section.entries {
        match entry.key.as_str() {
            "profile" => profile = Some(text_entry(file, entry)?),
            "hash" => hash = Some(text_entry(file, entry)?),
            "language" => language = Some(text_entry(file, entry)?),
            "overlay" => overlay = Some(text_entry(file, entry)?),
            other => {
                return Err(invalid(
                    file,
                    entry.line,
                    format!("unknown key `{other}` in `[standard]`"),
                ));
            }
        }
    }
    let profile = profile
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| invalid(file, section.line, "missing `profile` in `[standard]`"))?;
    let hash = hash
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| invalid(file, section.line, "missing `hash` in `[standard]`"))?;
    Ok(LockedStandard {
        profile,
        hash,
        language: language.filter(|v| !v.trim().is_empty()),
        overlay: overlay.filter(|v| !v.trim().is_empty()),
    })
}

fn parse_pack(file: &str, section: &Section) -> Result<LockedPack, LockError> {
    unique_entries(file, section)?;
    let mut name = None;
    let mut source = None;
    let mut sha256 = None;
    let mut version = None;
    let mut kind = None;
    for entry in &section.entries {
        match entry.key.as_str() {
            "name" => name = Some(text_entry(file, entry)?),
            "source" => source = Some(text_entry(file, entry)?),
            "sha256" => sha256 = Some(text_entry(file, entry)?),
            "version" => version = Some(text_entry(file, entry)?),
            "kind" => kind = Some(text_entry(file, entry)?),
            other => {
                return Err(invalid(
                    file,
                    entry.line,
                    format!("unknown key `{other}` in `[[packs]]`"),
                ));
            }
        }
    }
    let name = name
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| invalid(file, section.line, "missing `name` in `[[packs]]`"))?;
    let source = source
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| invalid(file, section.line, "missing `source` in `[[packs]]`"))?;
    let sha256 = sha256
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| invalid(file, section.line, "missing `sha256` in `[[packs]]`"))?;
    Ok(LockedPack {
        name,
        source,
        sha256,
        version: version.filter(|v| !v.trim().is_empty()),
        kind: kind.filter(|v| !v.trim().is_empty()),
    })
}
