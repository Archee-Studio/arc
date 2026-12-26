use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use arc_syntax::Lines as _;
use serde::Serialize;

use super::{
    BUNDLED_PACKS, BUNDLED_PREFIX, PACK_FILE, PackManifest, find_bundled_pack, is_directory_pack,
    load_pack,
};
use crate::folder::lock::{LOCK_FILE, Lockfile};
use crate::folder::manifest::toml::quote_string;
use crate::folder::manifest::{MANIFEST_FILE, Manifest};
use crate::folder::project::{FsStore, is_std, read_pack_bytes};

#[derive(Clone, Debug, Serialize)]
pub(crate) struct PackRow {
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) kind: String,
    pub(crate) source: String,
    pub(crate) parts: usize,
    pub(crate) rules: usize,
    pub(crate) tables: usize,
    pub(crate) summary: String,
    pub(crate) tags: Vec<String>,
    pub(crate) active: bool,
}

pub(crate) fn discover_packs(dir: &Path) -> Vec<PackRow> {
    let active: BTreeSet<String> = Manifest::load(dir)
        .map(|m| m.packs.into_iter().map(|p| p.name).collect())
        .unwrap_or_default();
    let mut rows = Vec::new();
    let mut seen = BTreeSet::new();
    for bundled in BUNDLED_PACKS {
        let Ok(manifest) = PackManifest::parse(bundled.manifest) else {
            continue;
        };
        seen.insert(manifest.pack.name.clone());
        rows.push(PackRow {
            active: active.contains(&manifest.pack.name),
            name: manifest.pack.name,
            version: manifest.pack.version,
            kind: manifest.pack.kind,
            source: format!("{BUNDLED_PREFIX}{}", bundled.name),
            parts: manifest.exports.parts.len(),
            rules: manifest.exports.rules.len(),
            tables: manifest.exports.tables.len(),
            summary: manifest.pack.summary,
            tags: manifest.pack.tags,
        });
    }
    let local_dir = dir.join("packs");
    if let Ok(entries) = fs::read_dir(&local_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let manifest_path = path.join(PACK_FILE);
            let Ok(text) = fs::read_to_string(&manifest_path) else {
                continue;
            };
            let Ok(manifest) =
                PackManifest::parse_named(&manifest_path.display().to_string(), &text)
            else {
                continue;
            };
            if !seen.insert(manifest.pack.name.clone()) {
                continue;
            }
            let folder = entry.file_name().to_string_lossy().into_owned();
            rows.push(PackRow {
                active: active.contains(&manifest.pack.name),
                name: manifest.pack.name,
                version: manifest.pack.version,
                kind: manifest.pack.kind,
                source: format!("packs/{folder}"),
                parts: manifest.exports.parts.len(),
                rules: manifest.exports.rules.len(),
                tables: manifest.exports.tables.len(),
                summary: manifest.pack.summary,
                tags: manifest.pack.tags,
            });
        }
    }
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    rows
}

#[must_use]
pub(crate) fn list_packs_text(dir: &Path) -> String {
    let mut out = String::new();
    for row in discover_packs(dir) {
        let tags = row.tags.join(",");
        out.line(format_args!(
            "{} | {} | {}p/{}r/{}t | {} | {}",
            row.name, row.kind, row.parts, row.rules, row.tables, row.summary, tags
        ));
    }
    out
}

pub(crate) fn list_packs_json(dir: &Path) -> Result<String, String> {
    serde_json::to_string_pretty(&discover_packs(dir))
        .map(|text| format!("{text}\n"))
        .map_err(|err| format!("{err}\n"))
}

pub(crate) fn add_pack(
    dir: &Path,
    name: &str,
    explicit_source: Option<&str>,
) -> Result<String, String> {
    let manifest_path = dir.join(MANIFEST_FILE);
    let existing_text = fs::read_to_string(&manifest_path).map_err(|err| {
        format!(
            "cannot read {MANIFEST_FILE} in {}: {err}\n    fix: run `arc init` first or pass `--dir <DIR>`\n",
            dir.display()
        )
    })?;
    let manifest = Manifest::load(dir).map_err(|err| format!("{err}\n"))?;
    let source = resolve_add_source(dir, name, explicit_source)?;

    if source.starts_with(BUNDLED_PREFIX) || is_directory_pack(&source, dir, &FsStore) {
        load_pack(name, &source, dir, &FsStore).map_err(|err| format!("{err}\n"))?;
    } else if is_std(&source) || source.ends_with(".arql") {
        read_pack_bytes(&source, dir, &FsStore).map_err(|err| format!("{err}\n"))?;
    } else {
        return Err(format!(
            "pack `{name}` source `{source}` is neither a directory pack with {PACK_FILE} nor a .arql rule file\n    fix: run `arc pack list` to see available packs\n"
        ));
    }

    let mut already_present = false;
    for entry in &manifest.packs {
        if entry.name == name {
            if entry.source == source {
                already_present = true;
            } else {
                return Err(format!(
                    "pack `{name}` is already listed in {MANIFEST_FILE} with source `{}`\n    fix: remove the existing entry or pick a different name\n",
                    entry.source
                ));
            }
        }
    }

    if !already_present {
        let mut updated = existing_text;
        if !updated.is_empty() && !updated.ends_with('\n') {
            updated.push('\n');
        }
        updated.push_str("\n[[packs]]\n");
        updated.line(format_args!("name = {}", quote_string(name)));
        updated.line(format_args!("source = {}", quote_string(&source)));
        fs::write(&manifest_path, updated).map_err(|err| format!("{err}\n"))?;
    }

    let refreshed = Manifest::load(dir).map_err(|err| format!("{err}\n"))?;
    let lock_path = dir.join(LOCK_FILE);
    let existing_deps = if lock_path.is_file() {
        Lockfile::parse_file(&lock_path)
            .map_err(|err| format!("{err}\n"))?
            .deps
    } else {
        Vec::new()
    };
    let lock = Lockfile::compute_with_deps(&refreshed, dir, &FsStore, &existing_deps)
        .map_err(|err| format!("{err}\n"))?;
    fs::write(lock_path, lock.render_toml()).map_err(|err| format!("{err}\n"))?;

    if already_present {
        Ok(format!(
            "pack {name} ({source}) already in {MANIFEST_FILE}; updated {LOCK_FILE}\n"
        ))
    } else {
        Ok(format!(
            "added pack {name} ({source}) to {MANIFEST_FILE} and updated {LOCK_FILE}\n"
        ))
    }
}

fn resolve_add_source(dir: &Path, name: &str, explicit: Option<&str>) -> Result<String, String> {
    if let Some(source) = explicit {
        return Ok(source.to_owned());
    }
    if find_bundled_pack(name).is_some() {
        return Ok(format!("{BUNDLED_PREFIX}{name}"));
    }
    if dir.join("packs").join(name).join(PACK_FILE).is_file() {
        return Ok(format!("packs/{name}"));
    }
    let known: Vec<&str> = BUNDLED_PACKS.iter().map(|p| p.name).collect();
    Err(format!(
        "unknown pack `{name}`\n    fix: run `arc pack list` (bundled packs: {})\n",
        known.join(", ")
    ))
}
