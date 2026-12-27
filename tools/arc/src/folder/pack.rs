mod catalog;
mod digest;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use arc_syntax::Report;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use thiserror::Error;

use crate::folder::lock::LockError;
use crate::folder::manifest::toml::{Entry, Section, SectionKind, parse_document};
use crate::folder::manifest::{Manifest, is_safe_relative};
use crate::folder::project::{SourceStore, is_std};

pub(crate) use catalog::{add_pack, list_packs_json, list_packs_text};
pub(crate) use digest::{hash_len, hash_standard, hash_str, hex_lower, sha256_hex};

pub(crate) const PACK_FILE: &str = "Pack.toml";
pub(crate) const BUNDLED_PREFIX: &str = "bundled:";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PackManifest {
    pub(crate) pack: PackMeta,
    pub(crate) exports: PackExports,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PackMeta {
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) kind: String,
    pub(crate) summary: String,
    #[serde(default)]
    pub(crate) tags: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PackExports {
    #[serde(default)]
    pub(crate) parts: Vec<String>,
    #[serde(default)]
    pub(crate) rules: Vec<String>,
    #[serde(default)]
    pub(crate) tables: Vec<String>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct BundledPack {
    pub(crate) name: &'static str,
    pub(crate) manifest: &'static str,
    pub(crate) files: &'static [(&'static str, &'static str)],
}

macro_rules! bundled_files {
    ($pack:literal: $($path:literal),+ $(,)?) => {
        &[$((
            $path,
            include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../std/packs/",
                $pack,
                "/",
                $path
            )),
        )),+]
    };
}

pub(crate) const BUNDLED_PACKS: &[BundledPack] = &[BundledPack {
    name: "drivetrain",
    manifest: include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../std/packs/drivetrain/Pack.toml"
    )),
    files: bundled_files!["drivetrain":
        "parts/reducer_kit.arcl",
        "parts/reducer_one.arcl",
        "parts/reducer_two.arcl",
        "parts/reducer_coaxial.arcl",
        "rules/drivetrain.arql",
    ],
}];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LoadedPack {
    pub(crate) name: String,
    pub(crate) source: String,
    pub(crate) manifest: PackManifest,
    pub(crate) manifest_text: String,
    pub(crate) parts: BTreeMap<String, String>,
    pub(crate) rules: Vec<(String, String)>,
    pub(crate) tables: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub(crate) enum PackError {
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
    #[error("bundled pack `{pack}` not found")]
    MissingBundled { pack: String },
    #[error("pack source `{pack}` is invalid: must stay relative to the project root")]
    InvalidPath { pack: String },
    #[error("cannot read pack `{pack}` at {}: {message}", path.display())]
    Read {
        pack: String,
        path: PathBuf,
        message: String,
    },
}

impl From<PackError> for LockError {
    fn from(err: PackError) -> Self {
        match err {
            PackError::MissingBundled { pack } => Self::MissingPack { pack },
            PackError::InvalidPath { pack } => Self::InvalidPackPath { pack },
            PackError::Read {
                pack,
                path,
                message,
            } => Self::ReadPack {
                pack,
                path,
                message,
            },
            PackError::Syntax {
                file,
                line,
                message,
            }
            | PackError::Invalid {
                file,
                line,
                message,
            } => Self::InvalidPack {
                file,
                line,
                message,
            },
        }
    }
}

impl PackManifest {
    pub(crate) fn parse(input: &str) -> Result<Self, PackError> {
        Self::parse_named(PACK_FILE, input)
    }

    pub(crate) fn parse_named(file: &str, input: &str) -> Result<Self, PackError> {
        let doc = parse_document(input).map_err(|err| PackError::Syntax {
            file: file.to_owned(),
            line: err.line,
            message: err.message,
        })?;
        if let Some(first) = doc.root.first() {
            return Err(PackError::Syntax {
                file: file.to_owned(),
                line: first.line,
                message: format!("key `{}` must appear under a [section] header", first.key),
            });
        }
        let mut pack = None;
        let mut exports = None;
        for section in &doc.sections {
            match section.name.as_str() {
                "pack" => {
                    require_table(file, section)?;
                    if pack.is_some() {
                        return Err(invalid(file, section.line, "duplicate section `[pack]`"));
                    }
                    pack = Some(parse_meta(file, section)?);
                }
                "exports" => {
                    require_table(file, section)?;
                    if exports.is_some() {
                        return Err(invalid(file, section.line, "duplicate section `[exports]`"));
                    }
                    exports = Some(parse_exports(file, section)?);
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
        let pack = pack.ok_or_else(|| invalid(file, 1, "missing required section `[pack]`"))?;
        Ok(Self {
            pack,
            exports: exports.unwrap_or_default(),
        })
    }
}

impl LoadedPack {
    #[must_use]
    pub(crate) fn digest_sha256(&self) -> String {
        let mut entries: Vec<(&str, &str)> = Vec::new();
        for (path, text) in &self.parts {
            entries.push((path.as_str(), text.as_str()));
        }
        for (path, text) in &self.rules {
            entries.push((path.as_str(), text.as_str()));
        }
        for (path, text) in &self.tables {
            entries.push((path.as_str(), text.as_str()));
        }
        entries.sort_by(|a, b| a.0.cmp(b.0));

        let mut hasher = Sha256::new();
        hash_str(&mut hasher, PACK_FILE);
        hash_str(&mut hasher, &sha256_hex(self.manifest_text.as_bytes()));
        hash_len(&mut hasher, entries.len());
        for (path, text) in entries {
            hash_str(&mut hasher, path);
            hash_str(&mut hasher, &sha256_hex(text.as_bytes()));
        }
        hex_lower(&hasher.finalize())
    }

    pub(crate) fn register_parts(&self, out: &mut BTreeMap<String, String>) {
        for (rel, text) in &self.parts {
            let trimmed = rel.strip_prefix("parts/").unwrap_or(rel.as_str());
            out.insert(format!("{}/{trimmed}", self.name), text.clone());
            out.insert(format!("pack/{}/{trimmed}", self.name), text.clone());
        }
    }
}

#[must_use]
pub(crate) fn find_bundled_pack(name: &str) -> Option<&'static BundledPack> {
    BUNDLED_PACKS.iter().find(|pack| pack.name == name)
}

#[must_use]
pub(crate) fn is_directory_pack(source: &str, root: &Path, store: &dyn SourceStore) -> bool {
    if source.starts_with(BUNDLED_PREFIX) {
        return true;
    }
    if is_std(source) || !is_safe_relative(source) {
        return false;
    }
    let dir = root.join(source);
    store.is_file(&dir.join(PACK_FILE))
        || (!source.ends_with(".arql") && !source.ends_with(".arcl") && store.is_dir(&dir))
}

pub(crate) fn load_pack(
    alias: &str,
    source: &str,
    root: &Path,
    store: &dyn SourceStore,
) -> Result<LoadedPack, PackError> {
    if let Some(bundled_name) = source.strip_prefix(BUNDLED_PREFIX) {
        return load_bundled_pack(alias, source, bundled_name);
    }
    if !is_safe_relative(source) {
        return Err(PackError::InvalidPath {
            pack: source.to_owned(),
        });
    }
    let dir = root.join(source);
    let manifest_path = dir.join(PACK_FILE);
    let manifest_text = store
        .read_file(&manifest_path)
        .ok_or_else(|| PackError::Read {
            pack: source.to_owned(),
            path: manifest_path.clone(),
            message: "Pack.toml not found or unreadable".to_owned(),
        })?;
    let manifest = PackManifest::parse_named(&manifest_path.display().to_string(), &manifest_text)?;
    let read_export = |rel: &str| -> Result<String, PackError> {
        let full = dir.join(rel);
        store.read_file(&full).ok_or_else(|| PackError::Read {
            pack: source.to_owned(),
            path: full,
            message: format!("exported file `{rel}` not found or unreadable"),
        })
    };
    collect_loaded(alias, source, manifest, manifest_text, read_export)
}

fn load_bundled_pack(
    alias: &str,
    source: &str,
    bundled_name: &str,
) -> Result<LoadedPack, PackError> {
    let pack = find_bundled_pack(bundled_name).ok_or_else(|| PackError::MissingBundled {
        pack: bundled_name.to_owned(),
    })?;
    let manifest = PackManifest::parse_named(&format!("{source}/{PACK_FILE}"), pack.manifest)?;
    let lookup = |rel: &str| -> Result<String, PackError> {
        let norm = normalize_rel(rel);
        pack.files
            .iter()
            .find(|(path, _)| normalize_rel(path) == norm)
            .map(|(_, text)| (*text).to_owned())
            .ok_or_else(|| PackError::Read {
                pack: source.to_owned(),
                path: PathBuf::from(format!("{source}/{rel}")),
                message: format!("exported file `{rel}` missing from bundled pack"),
            })
    };
    collect_loaded(alias, source, manifest, pack.manifest.to_owned(), lookup)
}

fn collect_loaded(
    alias: &str,
    source: &str,
    manifest: PackManifest,
    manifest_text: String,
    read: impl Fn(&str) -> Result<String, PackError>,
) -> Result<LoadedPack, PackError> {
    let mut parts = BTreeMap::new();
    for rel in &manifest.exports.parts {
        parts.insert(normalize_rel(rel), read(rel)?);
    }
    let mut rules = Vec::new();
    for rel in &manifest.exports.rules {
        rules.push((normalize_rel(rel), read(rel)?));
    }
    rules.sort_by(|a, b| a.0.cmp(&b.0));
    let mut tables = BTreeMap::new();
    for rel in &manifest.exports.tables {
        tables.insert(normalize_rel(rel), read(rel)?);
    }
    Ok(LoadedPack {
        name: alias.to_owned(),
        source: source.to_owned(),
        manifest,
        manifest_text,
        parts,
        rules,
        tables,
    })
}

pub(crate) struct ActivePacks {
    pub(crate) parts: BTreeMap<String, String>,
    pub(crate) names: BTreeSet<String>,
    pub(crate) rules: Vec<(String, String)>,
}

pub(crate) fn load_project_packs(
    root: &Path,
    manifest: Option<&Manifest>,
    store: &dyn SourceStore,
) -> Result<ActivePacks, LockError> {
    let mut active = ActivePacks {
        parts: BTreeMap::new(),
        names: BTreeSet::new(),
        rules: Vec::new(),
    };
    let Some(manifest) = manifest else {
        return Ok(active);
    };
    for pack in &manifest.packs {
        if is_directory_pack(&pack.source, root, store) {
            let loaded = load_pack(&pack.name, &pack.source, root, store)?;
            active.names.insert(loaded.name.clone());
            active.names.insert(loaded.manifest.pack.name.clone());
            loaded.register_parts(&mut active.parts);
            for (rel, text) in &loaded.rules {
                active
                    .rules
                    .push((format!("pack:{}/{rel}", loaded.name), text.clone()));
            }
        }
    }
    Ok(active)
}

#[must_use]
pub(crate) fn resolve_pack_part(
    pack_parts: &BTreeMap<String, String>,
    root: &Path,
    name: &str,
) -> Option<String> {
    if pack_parts.is_empty() {
        return None;
    }
    let rel = Path::new(name)
        .strip_prefix(root)
        .unwrap_or_else(|_| Path::new(name))
        .to_string_lossy()
        .replace('\\', "/");
    let norm = rel.strip_prefix("./").unwrap_or(&rel);
    if let Some(text) = pack_parts.get(norm) {
        return Some(text.clone());
    }
    for (idx, ch) in norm.char_indices() {
        if ch == '/'
            && let Some(tail) = norm.get(idx + 1..)
            && let Some(text) = pack_parts.get(tail)
        {
            return Some(text.clone());
        }
    }
    None
}

#[must_use]
pub(crate) fn missing_pack_hint(
    target: &str,
    active_names: &BTreeSet<String>,
) -> Option<&'static str> {
    let norm = target.replace('\\', "/");
    let mut candidates = vec![norm.as_str()];
    for (idx, ch) in norm.char_indices() {
        if ch == '/'
            && let Some(tail) = norm.get(idx + 1..)
        {
            candidates.push(tail);
        }
    }
    for candidate in candidates {
        let stripped = candidate.strip_prefix("pack/").unwrap_or(candidate);
        let Some((pack_name, rest)) = stripped.split_once('/') else {
            continue;
        };
        if active_names.contains(pack_name) {
            continue;
        }
        let Some(bundled) = find_bundled_pack(pack_name) else {
            continue;
        };
        let target_part = format!("parts/{rest}");
        if bundled
            .files
            .iter()
            .any(|(path, _)| normalize_rel(path) == target_part)
        {
            return Some(bundled.name);
        }
    }
    None
}

#[must_use]
pub(crate) fn enrich_missing_pack_reports(
    mut reports: Vec<Report>,
    active_names: &BTreeSet<String>,
) -> Vec<Report> {
    for report in &mut reports {
        if let Some(rest) = report.message.strip_prefix("there is no file `")
            && let Some(target) = rest.strip_suffix('`')
            && let Some(pack_name) = missing_pack_hint(target, active_names)
        {
            report.fix = format!("run arc pack add {pack_name}");
        }
    }
    reports
}

fn require_table(file: &str, section: &Section) -> Result<(), PackError> {
    if section.kind == SectionKind::Table {
        return Ok(());
    }
    Err(invalid(
        file,
        section.line,
        format!("section `{}` must use `[{}]`", section.name, section.name),
    ))
}

fn invalid(file: &str, line: usize, message: impl Into<String>) -> PackError {
    PackError::Invalid {
        file: file.to_owned(),
        line,
        message: message.into(),
    }
}

fn unique_keys(file: &str, section: &Section) -> Result<(), PackError> {
    let mut seen = BTreeSet::new();
    for entry in &section.entries {
        if !seen.insert(entry.key.as_str()) {
            return Err(invalid(
                file,
                entry.line,
                format!("duplicate key `{}` in `{}`", entry.key, section.name),
            ));
        }
    }
    Ok(())
}

fn req_str(file: &str, entry: &Entry) -> Result<String, PackError> {
    if entry.list.is_some() {
        return Err(invalid(
            file,
            entry.line,
            format!("key `{}` expects a quoted string", entry.key),
        ));
    }
    let trimmed = entry.value.trim();
    if trimmed.is_empty() {
        return Err(invalid(
            file,
            entry.line,
            format!("key `{}` must not be empty", entry.key),
        ));
    }
    Ok(trimmed.to_owned())
}

fn req_list(file: &str, entry: &Entry) -> Result<Vec<String>, PackError> {
    let Some(items) = &entry.list else {
        return Err(invalid(
            file,
            entry.line,
            format!("key `{}` expects a string array", entry.key),
        ));
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            return Err(invalid(
                file,
                entry.line,
                format!("key `{}` contains an empty string", entry.key),
            ));
        }
        out.push(trimmed.to_owned());
    }
    Ok(out)
}

fn parse_meta(file: &str, section: &Section) -> Result<PackMeta, PackError> {
    unique_keys(file, section)?;
    let (mut name, mut version, mut kind, mut summary) = (None, None, None, None);
    let mut tags = Vec::new();
    for entry in &section.entries {
        match entry.key.as_str() {
            "name" => name = Some(req_str(file, entry)?),
            "version" => version = Some(req_str(file, entry)?),
            "kind" => kind = Some(req_str(file, entry)?),
            "summary" => summary = Some(req_str(file, entry)?),
            "tags" => tags = req_list(file, entry)?,
            other => {
                return Err(invalid(
                    file,
                    entry.line,
                    format!("unknown key `{other}` in `[pack]`"),
                ));
            }
        }
    }
    Ok(PackMeta {
        name: name.ok_or_else(|| invalid(file, section.line, "missing `name` in `[pack]`"))?,
        version: version
            .ok_or_else(|| invalid(file, section.line, "missing `version` in `[pack]`"))?,
        kind: kind.ok_or_else(|| invalid(file, section.line, "missing `kind` in `[pack]`"))?,
        summary: summary
            .ok_or_else(|| invalid(file, section.line, "missing `summary` in `[pack]`"))?,
        tags,
    })
}

fn parse_exports(file: &str, section: &Section) -> Result<PackExports, PackError> {
    unique_keys(file, section)?;
    let (mut parts, mut rules, mut tables) = (Vec::new(), Vec::new(), Vec::new());
    for entry in &section.entries {
        match entry.key.as_str() {
            "parts" => parts = validate_paths(file, entry, ".arcl")?,
            "rules" => rules = validate_paths(file, entry, ".arql")?,
            "tables" => tables = validate_paths(file, entry, ".tsv")?,
            other => {
                return Err(invalid(
                    file,
                    entry.line,
                    format!("unknown key `{other}` in `[exports]`"),
                ));
            }
        }
    }
    Ok(PackExports {
        parts,
        rules,
        tables,
    })
}

fn validate_paths(file: &str, entry: &Entry, ext: &str) -> Result<Vec<String>, PackError> {
    let items = req_list(file, entry)?;
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if !is_safe_relative(&item) || !item.ends_with(ext) {
            return Err(invalid(
                file,
                entry.line,
                format!("export `{item}` must be a relative {ext} path"),
            ));
        }
        let norm = normalize_rel(&item);
        if !seen.insert(norm.clone()) {
            return Err(invalid(
                file,
                entry.line,
                format!("duplicate export `{norm}`"),
            ));
        }
        out.push(norm);
    }
    Ok(out)
}

fn normalize_rel(raw: &str) -> String {
    let norm = raw.replace('\\', "/");
    norm.strip_prefix("./").unwrap_or(&norm).to_owned()
}

#[cfg(test)]
#[path = "pack.test.rs"]
mod tests;
