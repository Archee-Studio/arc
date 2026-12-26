pub(crate) mod toml;

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use arc_cad::{StandardId, UnitSystem, registered_profiles};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use self::toml::{Entry, Section, SectionKind, parse_document};
use crate::folder::deps::{DepRef, ensure_unique_dep, parse_dep_section};
use crate::folder::project::{FsStore, SourceStore};

pub const MANIFEST_FILE: &str = "Arc.toml";
pub const DEFAULT_EDITION: &str = "0.1.0";
pub const DEFAULT_ENTRY: &str = "design/main.arcl";
pub const DEFAULT_SPEC: &str = "spec.arql";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub project: ProjectSpec,
    pub standard: StandardSpec,
    pub shop: Option<ShopSpec>,
    pub deliverables: Vec<Deliverable>,
    pub packs: Vec<PackRef>,
    #[serde(default)]
    pub deps: Vec<DepRef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSpec {
    pub name: String,
    pub edition: String,
    pub entry: String,
    pub spec: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandardSpec {
    pub profile: StandardChoice,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overlay: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StandardChoice {
    #[default]
    Auto,
    Named(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShopSpec {
    pub target: Option<String>,
    pub units: Option<UnitSystem>,
    pub tooling: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deliverable {
    pub name: String,
    pub kind: DeliverableKind,
    pub sheet: Option<String>,
    pub part: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeliverableKind {
    Sheet,
    Step,
    Stl,
    Report,
}

impl DeliverableKind {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "sheet" => Some(Self::Sheet),
            "step" => Some(Self::Step),
            "stl" => Some(Self::Stl),
            "report" => Some(Self::Report),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackRef {
    pub name: String,
    pub source: String,
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ManifestError {
    #[error("{file}:{line}: {message}")]
    Syntax {
        file: String,
        line: usize,
        message: String,
    },
    #[error("{file}: cannot read manifest: {message}")]
    Io { file: String, message: String },
    #[error("{file}:{line}: unknown section `{section}`")]
    UnknownSection {
        file: String,
        line: usize,
        section: String,
    },
    #[error("{file}:{line}: section `{section}` must use `{expected}`")]
    WrongSectionKind {
        file: String,
        line: usize,
        section: String,
        expected: &'static str,
    },
    #[error("{file}:{line}: duplicate section `[{section}]`")]
    DuplicateSection {
        file: String,
        line: usize,
        section: String,
    },
    #[error("{file}:{line}: unknown key `{key}` in `{section}`")]
    UnknownKey {
        file: String,
        line: usize,
        section: String,
        key: String,
    },
    #[error("{file}:{line}: duplicate key `{key}` in `{section}`")]
    DuplicateKey {
        file: String,
        line: usize,
        section: String,
        key: String,
    },
    #[error("{file}:{line}: missing required field `{key}` in `{section}`")]
    MissingField {
        file: String,
        line: usize,
        section: String,
        key: &'static str,
    },
    #[error("{file}:{line}: missing required section `[{section}]`")]
    MissingSection {
        file: String,
        line: usize,
        section: &'static str,
    },
    #[error("{file}:{line}: unknown standard profile `{value}`")]
    UnknownStandard {
        file: String,
        line: usize,
        value: String,
    },
    #[error("{file}:{line}: invalid value `{value}` for `{key}` (expected {expected})")]
    InvalidValue {
        file: String,
        line: usize,
        key: &'static str,
        value: String,
        expected: &'static str,
    },
}

impl Manifest {
    pub fn load(dir: &Path) -> Result<Self, ManifestError> {
        Self::load_with(dir, &FsStore)
    }

    pub fn load_with(dir: &Path, store: &dyn SourceStore) -> Result<Self, ManifestError> {
        let path = dir.join(MANIFEST_FILE);
        let display = path.display().to_string();
        let text = store.read_file(&path).ok_or_else(|| ManifestError::Io {
            file: display.clone(),
            message: "file not found or unreadable".to_owned(),
        })?;
        let mut manifest = Self::parse_named(&display, &text)?;
        if manifest.project.spec.is_none() && store.is_file(&dir.join(DEFAULT_SPEC)) {
            manifest.project.spec = Some(DEFAULT_SPEC.to_owned());
        }
        Ok(manifest)
    }

    pub fn parse(input: &str) -> Result<Self, ManifestError> {
        Self::parse_named(MANIFEST_FILE, input)
    }

    pub fn parse_named(file: &str, input: &str) -> Result<Self, ManifestError> {
        let doc = parse_document(input).map_err(|err| ManifestError::Syntax {
            file: file.to_owned(),
            line: err.line,
            message: err.message,
        })?;
        if let Some(first) = doc.root.first() {
            return Err(ManifestError::Syntax {
                file: file.to_owned(),
                line: first.line,
                message: format!("key `{}` must appear under a [section] header", first.key),
            });
        }

        let mut project: Option<ProjectSpec> = None;
        let mut standard: Option<StandardSpec> = None;
        let mut shop: Option<ShopSpec> = None;
        let mut deliverables = Vec::new();
        let mut packs = Vec::new();
        let mut deps = Vec::new();

        for section in &doc.sections {
            match section.name.as_str() {
                "project" => {
                    require_kind(file, section, SectionKind::Table, "[project]")?;
                    if project.is_some() {
                        return Err(ManifestError::DuplicateSection {
                            file: file.to_owned(),
                            line: section.line,
                            section: section.name.clone(),
                        });
                    }
                    project = Some(parse_project(file, section)?);
                }
                "standard" => {
                    require_kind(file, section, SectionKind::Table, "[standard]")?;
                    if standard.is_some() {
                        return Err(ManifestError::DuplicateSection {
                            file: file.to_owned(),
                            line: section.line,
                            section: section.name.clone(),
                        });
                    }
                    standard = Some(parse_standard(file, section)?);
                }
                "shop" => {
                    require_kind(file, section, SectionKind::Table, "[shop]")?;
                    if shop.is_some() {
                        return Err(ManifestError::DuplicateSection {
                            file: file.to_owned(),
                            line: section.line,
                            section: section.name.clone(),
                        });
                    }
                    shop = Some(parse_shop(file, section)?);
                }
                "deliverables" => {
                    require_kind(file, section, SectionKind::Array, "[[deliverables]]")?;
                    deliverables.push(parse_deliverable(file, section)?);
                }
                "packs" => {
                    require_kind(file, section, SectionKind::Array, "[[packs]]")?;
                    packs.push(parse_pack(file, section)?);
                }
                "deps" => {
                    require_kind(file, section, SectionKind::Array, "[[deps]]")?;
                    let dep = parse_dep_section(file, section)?;
                    ensure_unique_dep(file, section.line, &deps, &dep)?;
                    deps.push(dep);
                }
                _ => {
                    return Err(ManifestError::UnknownSection {
                        file: file.to_owned(),
                        line: section.line,
                        section: section.name.clone(),
                    });
                }
            }
        }

        let project = project.ok_or_else(|| ManifestError::MissingSection {
            file: file.to_owned(),
            line: 1,
            section: "project",
        })?;
        Ok(Self {
            project,
            standard: standard.unwrap_or_default(),
            shop,
            deliverables,
            packs,
            deps,
        })
    }

    #[must_use]
    pub fn spec_path(&self, dir: &Path) -> Option<PathBuf> {
        let rel = self.project.spec.as_deref()?;
        Some(dir.join(rel))
    }

    #[must_use]
    pub fn entry_path(&self, dir: &Path) -> PathBuf {
        dir.join(&self.project.entry)
    }

    #[must_use]
    pub fn overlay_path(&self, dir: &Path) -> Option<PathBuf> {
        let rel = self.standard.overlay.as_deref()?;
        Some(dir.join(rel))
    }
}

pub(crate) fn is_safe_relative(source: &str) -> bool {
    let path = Path::new(source);
    !source.trim().is_empty()
        && !path.is_absolute()
        && path
            .components()
            .all(|part| !matches!(part, Component::ParentDir | Component::Prefix(_)))
}

fn require_kind(
    file: &str,
    section: &Section,
    kind: SectionKind,
    expected: &'static str,
) -> Result<(), ManifestError> {
    if section.kind == kind {
        return Ok(());
    }
    Err(ManifestError::WrongSectionKind {
        file: file.to_owned(),
        line: section.line,
        section: section.name.clone(),
        expected,
    })
}

fn ensure_unique_keys(file: &str, section: &Section) -> Result<(), ManifestError> {
    let mut seen = BTreeSet::new();
    for entry in &section.entries {
        if !seen.insert(entry.key.as_str()) {
            return Err(ManifestError::DuplicateKey {
                file: file.to_owned(),
                line: entry.line,
                section: section.name.clone(),
                key: entry.key.clone(),
            });
        }
    }
    Ok(())
}

fn unknown_key(file: &str, section: &Section, entry: &Entry) -> ManifestError {
    ManifestError::UnknownKey {
        file: file.to_owned(),
        line: entry.line,
        section: section.name.clone(),
        key: entry.key.clone(),
    }
}

fn require_non_empty(
    file: &str,
    entry: &Entry,
    key: &'static str,
) -> Result<String, ManifestError> {
    if entry.list.is_some() {
        return Err(ManifestError::InvalidValue {
            file: file.to_owned(),
            line: entry.line,
            key,
            value: "[...]".to_owned(),
            expected: "quoted string",
        });
    }
    let trimmed = entry.value.trim();
    if trimmed.is_empty() {
        return Err(ManifestError::InvalidValue {
            file: file.to_owned(),
            line: entry.line,
            key,
            value: entry.value.clone(),
            expected: "non-empty string",
        });
    }
    Ok(trimmed.to_owned())
}

fn missing_field(file: &str, section: &Section, key: &'static str) -> ManifestError {
    ManifestError::MissingField {
        file: file.to_owned(),
        line: section.line,
        section: section.name.clone(),
        key,
    }
}

fn parse_project(file: &str, section: &Section) -> Result<ProjectSpec, ManifestError> {
    ensure_unique_keys(file, section)?;
    let mut name = None;
    let mut edition = None;
    let mut entry_path = None;
    let mut spec = None;
    for item in &section.entries {
        match item.key.as_str() {
            "name" => name = Some(require_non_empty(file, item, "name")?),
            "edition" => edition = Some(require_non_empty(file, item, "edition")?),
            "entry" => entry_path = Some(require_non_empty(file, item, "entry")?),
            "spec" => spec = Some(require_non_empty(file, item, "spec")?),
            _ => return Err(unknown_key(file, section, item)),
        }
    }
    Ok(ProjectSpec {
        name: name.ok_or_else(|| missing_field(file, section, "name"))?,
        edition: edition.unwrap_or_else(|| DEFAULT_EDITION.to_owned()),
        entry: entry_path.unwrap_or_else(|| DEFAULT_ENTRY.to_owned()),
        spec,
    })
}

fn resolve_profile_choice(raw: &str) -> Option<StandardChoice> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("auto") {
        return Some(StandardChoice::Auto);
    }
    if let Some(known) = registered_profiles()
        .into_iter()
        .find(|name| name.eq_ignore_ascii_case(trimmed))
    {
        return Some(StandardChoice::Named(known.to_owned()));
    }
    StandardId::parse(trimmed).map(|id| StandardChoice::Named(id.code().to_owned()))
}

fn parse_standard(file: &str, section: &Section) -> Result<StandardSpec, ManifestError> {
    ensure_unique_keys(file, section)?;
    let mut profile = None;
    let mut language = None;
    let mut overlay = None;
    for item in &section.entries {
        match item.key.as_str() {
            "profile" => {
                let raw = require_non_empty(file, item, "profile")?;
                let chosen =
                    resolve_profile_choice(&raw).ok_or_else(|| ManifestError::UnknownStandard {
                        file: file.to_owned(),
                        line: item.line,
                        value: raw,
                    })?;
                profile = Some(chosen);
            }
            "language" => {
                language = Some(require_non_empty(file, item, "language")?);
            }
            "overlay" => {
                let rel = require_non_empty(file, item, "overlay")?;
                if !is_safe_relative(&rel) || !rel.ends_with(".arcl") {
                    return Err(ManifestError::InvalidValue {
                        file: file.to_owned(),
                        line: item.line,
                        key: "overlay",
                        value: rel,
                        expected: "relative .arcl path within project root",
                    });
                }
                overlay = Some(rel);
            }
            _ => return Err(unknown_key(file, section, item)),
        }
    }
    Ok(StandardSpec {
        profile: profile.unwrap_or_default(),
        language,
        overlay,
    })
}

fn parse_units(raw: &str) -> Option<UnitSystem> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "metric" | "mm" => Some(UnitSystem::Metric),
        "imperial" | "in" => Some(UnitSystem::Imperial),
        _ => None,
    }
}

fn parse_shop(file: &str, section: &Section) -> Result<ShopSpec, ManifestError> {
    ensure_unique_keys(file, section)?;
    let mut target = None;
    let mut units = None;
    let mut tooling = None;
    for item in &section.entries {
        match item.key.as_str() {
            "target" => target = Some(require_non_empty(file, item, "target")?),
            "units" => {
                let parsed =
                    parse_units(&item.value).ok_or_else(|| ManifestError::InvalidValue {
                        file: file.to_owned(),
                        line: item.line,
                        key: "units",
                        value: item.value.clone(),
                        expected: "metric or imperial",
                    })?;
                units = Some(parsed);
            }
            "tooling" => tooling = Some(require_non_empty(file, item, "tooling")?),
            _ => return Err(unknown_key(file, section, item)),
        }
    }
    Ok(ShopSpec {
        target,
        units,
        tooling,
    })
}

fn parse_deliverable(file: &str, section: &Section) -> Result<Deliverable, ManifestError> {
    ensure_unique_keys(file, section)?;
    let mut name = None;
    let mut kind = None;
    let mut sheet = None;
    let mut part = None;
    for item in &section.entries {
        match item.key.as_str() {
            "name" => name = Some(require_non_empty(file, item, "name")?),
            "kind" => {
                let parsed = DeliverableKind::parse(&item.value).ok_or_else(|| {
                    ManifestError::InvalidValue {
                        file: file.to_owned(),
                        line: item.line,
                        key: "kind",
                        value: item.value.clone(),
                        expected: "sheet, step, stl, or report",
                    }
                })?;
                kind = Some(parsed);
            }
            "sheet" => sheet = Some(require_non_empty(file, item, "sheet")?),
            "part" => part = Some(require_non_empty(file, item, "part")?),
            _ => return Err(unknown_key(file, section, item)),
        }
    }
    Ok(Deliverable {
        name: name.ok_or_else(|| missing_field(file, section, "name"))?,
        kind: kind.ok_or_else(|| missing_field(file, section, "kind"))?,
        sheet,
        part,
    })
}

fn parse_pack(file: &str, section: &Section) -> Result<PackRef, ManifestError> {
    ensure_unique_keys(file, section)?;
    let mut name = None;
    let mut source = None;
    for item in &section.entries {
        match item.key.as_str() {
            "name" => name = Some(require_non_empty(file, item, "name")?),
            "source" => source = Some(require_non_empty(file, item, "source")?),
            _ => return Err(unknown_key(file, section, item)),
        }
    }
    Ok(PackRef {
        name: name.ok_or_else(|| missing_field(file, section, "name"))?,
        source: source.ok_or_else(|| missing_field(file, section, "source"))?,
    })
}
