mod semver;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;
use std::str::FromStr;

use arc_syntax::Lines as _;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::folder::lock::{LOCK_FILE, LockDrift, LockError, Lockfile};
use crate::folder::manifest::toml::{Entry, Section, quote_string};
use crate::folder::manifest::{Manifest, ManifestError};
use crate::folder::project::SourceStore;

pub use semver::{Semver, SemverReq};

const MAX_IDENT_LEN: usize = 64;

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum DepError {
    #[error("invalid package id `{value}`: {reason}")]
    InvalidPackage { value: String, reason: &'static str },
    #[error("invalid semver `{value}`: {reason}")]
    InvalidSemver { value: String, reason: &'static str },
    #[error("invalid semver requirement `{value}`: {reason}")]
    InvalidReq { value: String, reason: &'static str },
    #[error("invalid sha256 digest for `{package}`: expected 64 hex characters")]
    InvalidDigest { package: String },
    #[error("dependency `{package}` version `{version}` does not satisfy `{req}`")]
    UnsatisfiedReq {
        package: String,
        version: String,
        req: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PackageId {
    pub owner: String,
    pub slug: String,
}

impl PackageId {
    pub fn parse(raw: &str) -> Result<Self, DepError> {
        let trimmed = raw.trim();
        let body = trimmed.strip_prefix('@').unwrap_or(trimmed);
        let Some((owner, slug)) = body.split_once('/') else {
            return Err(DepError::InvalidPackage {
                value: raw.to_owned(),
                reason: "expected @owner/slug",
            });
        };
        if slug.contains('/') {
            return Err(DepError::InvalidPackage {
                value: raw.to_owned(),
                reason: "expected exactly one `/`",
            });
        }
        validate_slug(raw, owner, "owner")?;
        validate_slug(raw, slug, "slug")?;
        Ok(Self {
            owner: owner.to_owned(),
            slug: slug.to_owned(),
        })
    }
}

impl fmt::Display for PackageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "@{}/{}", self.owner, self.slug)
    }
}

impl FromStr for PackageId {
    type Err = DepError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

fn validate_slug(raw: &str, segment: &str, role: &'static str) -> Result<(), DepError> {
    if segment.is_empty() || segment.len() > MAX_IDENT_LEN {
        let reason = if role == "owner" {
            "owner must be 1..=64 chars"
        } else {
            "slug must be 1..=64 chars"
        };
        return Err(DepError::InvalidPackage {
            value: raw.to_owned(),
            reason,
        });
    }
    let valid = segment
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    if !valid {
        return Err(DepError::InvalidPackage {
            value: raw.to_owned(),
            reason: "only [a-z0-9_-] allowed",
        });
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepRef {
    pub package: PackageId,
    pub req: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registry: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedDep {
    pub package: String,
    pub version: String,
    pub resolved: String,
    pub sha256: String,
}

fn is_sha256_hex(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
}

fn req_str_manifest(file: &str, entry: &Entry, key: &'static str) -> Result<String, ManifestError> {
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

pub(crate) fn parse_dep_section(file: &str, section: &Section) -> Result<DepRef, ManifestError> {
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
    let mut package = None;
    let mut req = None;
    let mut registry = None;
    for entry in &section.entries {
        match entry.key.as_str() {
            "package" => {
                let raw = req_str_manifest(file, entry, "package")?;
                let parsed = match PackageId::parse(&raw) {
                    Ok(parsed) => parsed,
                    Err(DepError::InvalidPackage { reason, .. }) => {
                        return Err(ManifestError::InvalidValue {
                            file: file.to_owned(),
                            line: entry.line,
                            key: "package",
                            value: raw,
                            expected: reason,
                        });
                    }
                    Err(_) => {
                        return Err(ManifestError::InvalidValue {
                            file: file.to_owned(),
                            line: entry.line,
                            key: "package",
                            value: raw,
                            expected: "@owner/slug",
                        });
                    }
                };
                package = Some(parsed);
            }
            "req" => {
                let raw = req_str_manifest(file, entry, "req")?;
                match SemverReq::parse(&raw) {
                    Ok(_) => req = Some(raw),
                    Err(DepError::InvalidReq { reason, .. }) => {
                        return Err(ManifestError::InvalidValue {
                            file: file.to_owned(),
                            line: entry.line,
                            key: "req",
                            value: raw,
                            expected: reason,
                        });
                    }
                    Err(_) => {
                        return Err(ManifestError::InvalidValue {
                            file: file.to_owned(),
                            line: entry.line,
                            key: "req",
                            value: raw,
                            expected: "semver requirement",
                        });
                    }
                }
            }
            "registry" => {
                registry = Some(req_str_manifest(file, entry, "registry")?);
            }
            _ => {
                return Err(ManifestError::UnknownKey {
                    file: file.to_owned(),
                    line: entry.line,
                    section: section.name.clone(),
                    key: entry.key.clone(),
                });
            }
        }
    }
    Ok(DepRef {
        package: package.ok_or_else(|| ManifestError::MissingField {
            file: file.to_owned(),
            line: section.line,
            section: section.name.clone(),
            key: "package",
        })?,
        req: req.ok_or_else(|| ManifestError::MissingField {
            file: file.to_owned(),
            line: section.line,
            section: section.name.clone(),
            key: "req",
        })?,
        registry,
    })
}

pub(crate) fn ensure_unique_dep(
    file: &str,
    line: usize,
    existing: &[DepRef],
    candidate: &DepRef,
) -> Result<(), ManifestError> {
    if existing.iter().any(|dep| dep.package == candidate.package) {
        return Err(ManifestError::InvalidValue {
            file: file.to_owned(),
            line,
            key: "package",
            value: candidate.package.to_string(),
            expected: "unique package across [[deps]]",
        });
    }
    Ok(())
}

fn req_str_lock(file: &str, entry: &Entry) -> Result<String, LockError> {
    if entry.list.is_some() {
        return Err(LockError::Invalid {
            file: file.to_owned(),
            line: entry.line,
            message: format!("key `{}` expects a quoted string", entry.key),
        });
    }
    Ok(entry.value.clone())
}

pub(crate) fn parse_locked_dep_section(
    file: &str,
    section: &Section,
) -> Result<LockedDep, LockError> {
    let mut seen = BTreeSet::new();
    for entry in &section.entries {
        if !seen.insert(entry.key.as_str()) {
            return Err(LockError::Invalid {
                file: file.to_owned(),
                line: entry.line,
                message: format!("duplicate key `{}` in `{}`", entry.key, section.name),
            });
        }
    }
    let mut package = None;
    let mut version = None;
    let mut resolved = None;
    let mut sha256 = None;
    for entry in &section.entries {
        match entry.key.as_str() {
            "package" => package = Some((entry.line, req_str_lock(file, entry)?)),
            "version" => version = Some((entry.line, req_str_lock(file, entry)?)),
            "resolved" => resolved = Some(req_str_lock(file, entry)?),
            "sha256" => sha256 = Some((entry.line, req_str_lock(file, entry)?)),
            other => {
                return Err(LockError::Invalid {
                    file: file.to_owned(),
                    line: entry.line,
                    message: format!("unknown key `{other}` in `[[deps]]`"),
                });
            }
        }
    }
    let missing = |key: &str| LockError::Invalid {
        file: file.to_owned(),
        line: section.line,
        message: format!("missing `{key}` in `[[deps]]`"),
    };
    let (pkg_line, pkg_raw) = package
        .filter(|(_, v)| !v.trim().is_empty())
        .ok_or_else(|| missing("package"))?;
    let pkg = PackageId::parse(&pkg_raw).map_err(|err| LockError::Invalid {
        file: file.to_owned(),
        line: pkg_line,
        message: err.to_string(),
    })?;
    let (ver_line, ver_raw) = version
        .filter(|(_, v)| !v.trim().is_empty())
        .ok_or_else(|| missing("version"))?;
    let ver = Semver::parse(&ver_raw).map_err(|err| LockError::Invalid {
        file: file.to_owned(),
        line: ver_line,
        message: err.to_string(),
    })?;
    let resolved = resolved
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| missing("resolved"))?;
    let (sha_line, sha_raw) = sha256
        .filter(|(_, v)| !v.trim().is_empty())
        .ok_or_else(|| missing("sha256"))?;
    let package = pkg.to_string();
    if !is_sha256_hex(&sha_raw) {
        return Err(LockError::Invalid {
            file: file.to_owned(),
            line: sha_line,
            message: DepError::InvalidDigest { package }.to_string(),
        });
    }
    Ok(LockedDep {
        package,
        version: ver.to_string(),
        resolved,
        sha256: sha_raw.to_ascii_lowercase(),
    })
}

pub(crate) fn ensure_unique_locked_dep(
    file: &str,
    line: usize,
    existing: &[LockedDep],
    candidate: &LockedDep,
) -> Result<(), LockError> {
    if existing.iter().any(|dep| dep.package == candidate.package) {
        return Err(LockError::Invalid {
            file: file.to_owned(),
            line,
            message: format!("duplicate `[[deps]]` entry for `{}`", candidate.package),
        });
    }
    Ok(())
}

pub(crate) fn render_locked_deps(out: &mut String, deps: &[LockedDep]) {
    for dep in deps {
        out.push('\n');
        out.push_str("[[deps]]\n");
        out.line(format_args!("package = {}", quote_string(&dep.package)));
        out.line(format_args!("version = {}", quote_string(&dep.version)));
        out.line(format_args!("resolved = {}", quote_string(&dep.resolved)));
        out.line(format_args!("sha256 = {}", quote_string(&dep.sha256)));
    }
}

pub(crate) fn validate_and_sort_deps(
    manifest: &Manifest,
    resolved_deps: &[LockedDep],
) -> Result<Vec<LockedDep>, LockError> {
    let declared: BTreeMap<String, &str> = manifest
        .deps
        .iter()
        .map(|dep| (dep.package.to_string(), dep.req.as_str()))
        .collect();
    let mut seen = BTreeSet::new();
    let mut out = Vec::with_capacity(resolved_deps.len());
    for dep in resolved_deps {
        let pkg = PackageId::parse(&dep.package).map_err(|err| LockError::Invalid {
            file: LOCK_FILE.to_owned(),
            line: 1,
            message: err.to_string(),
        })?;
        let ver = Semver::parse(&dep.version).map_err(|err| LockError::Invalid {
            file: LOCK_FILE.to_owned(),
            line: 1,
            message: err.to_string(),
        })?;
        let canonical = pkg.to_string();
        if !seen.insert(canonical.clone()) {
            return Err(LockError::Invalid {
                file: LOCK_FILE.to_owned(),
                line: 1,
                message: format!("duplicate `[[deps]]` entry for `{canonical}`"),
            });
        }
        if !is_sha256_hex(&dep.sha256) {
            return Err(LockError::Invalid {
                file: LOCK_FILE.to_owned(),
                line: 1,
                message: DepError::InvalidDigest { package: canonical }.to_string(),
            });
        }
        let Some(req_raw) = declared.get(&canonical) else {
            return Err(LockError::Invalid {
                file: LOCK_FILE.to_owned(),
                line: 1,
                message: format!("dependency `{canonical}` is not declared in Arc.toml"),
            });
        };
        let req = SemverReq::parse(req_raw).map_err(|err| LockError::Invalid {
            file: "Arc.toml".to_owned(),
            line: 1,
            message: err.to_string(),
        })?;
        if !req.matches(&ver) {
            return Err(LockError::Invalid {
                file: LOCK_FILE.to_owned(),
                line: 1,
                message: DepError::UnsatisfiedReq {
                    package: canonical,
                    version: ver.to_string(),
                    req: (*req_raw).to_owned(),
                }
                .to_string(),
            });
        }
        out.push(LockedDep {
            package: canonical,
            version: ver.to_string(),
            resolved: dep.resolved.clone(),
            sha256: dep.sha256.to_ascii_lowercase(),
        });
    }
    out.sort_by(|a, b| {
        a.package
            .cmp(&b.package)
            .then_with(|| a.version.cmp(&b.version))
    });
    Ok(out)
}

pub(crate) fn verify_offline_lock(
    manifest: &Manifest,
    root: &Path,
    store: &dyn SourceStore,
    locked: &Lockfile,
) -> Result<Vec<LockDrift>, LockError> {
    let mut actual = Lockfile::compute_with(manifest, root, store)?;
    let declared: BTreeMap<String, &str> = manifest
        .deps
        .iter()
        .map(|dep| (dep.package.to_string(), dep.req.as_str()))
        .collect();
    let mut locked_map: BTreeMap<String, &LockedDep> = BTreeMap::new();
    for dep in &locked.deps {
        let pkg = PackageId::parse(&dep.package).map_err(|err| LockError::Invalid {
            file: LOCK_FILE.to_owned(),
            line: 1,
            message: err.to_string(),
        })?;
        let canonical = pkg.to_string();
        if locked_map.insert(canonical.clone(), dep).is_some() {
            return Err(LockError::Invalid {
                file: LOCK_FILE.to_owned(),
                line: 1,
                message: format!("duplicate `[[deps]]` entry for `{canonical}`"),
            });
        }
    }
    for (pkg, req_raw) in &declared {
        let Some(dep) = locked_map.get(pkg) else {
            continue;
        };
        let ver = Semver::parse(&dep.version).map_err(|err| LockError::Invalid {
            file: LOCK_FILE.to_owned(),
            line: 1,
            message: err.to_string(),
        })?;
        if !is_sha256_hex(&dep.sha256) {
            return Err(LockError::Invalid {
                file: LOCK_FILE.to_owned(),
                line: 1,
                message: DepError::InvalidDigest {
                    package: pkg.clone(),
                }
                .to_string(),
            });
        }
        let req = SemverReq::parse(req_raw).map_err(|err| LockError::Invalid {
            file: "Arc.toml".to_owned(),
            line: 1,
            message: err.to_string(),
        })?;
        if !req.matches(&ver) {
            return Err(LockError::Invalid {
                file: LOCK_FILE.to_owned(),
                line: 1,
                message: DepError::UnsatisfiedReq {
                    package: pkg.clone(),
                    version: ver.to_string(),
                    req: (*req_raw).to_owned(),
                }
                .to_string(),
            });
        }
        actual.deps.push((*dep).clone());
    }
    let mut drift = locked.verify(&actual);
    for pkg in declared.keys() {
        if !locked_map.contains_key(pkg) {
            drift.push(LockDrift::UnexpectedDep {
                package: pkg.clone(),
            });
        }
    }
    Ok(drift)
}

pub(crate) fn verify_locked_deps(
    expected: &[LockedDep],
    actual: &[LockedDep],
    drift: &mut Vec<LockDrift>,
) {
    let exp_map: BTreeMap<&str, &LockedDep> =
        expected.iter().map(|d| (d.package.as_str(), d)).collect();
    let act_map: BTreeMap<&str, &LockedDep> =
        actual.iter().map(|d| (d.package.as_str(), d)).collect();
    for (&package, &exp) in &exp_map {
        match act_map.get(package) {
            None => drift.push(LockDrift::MissingDep {
                package: package.to_owned(),
            }),
            Some(&act) => {
                if exp.version != act.version {
                    drift.push(LockDrift::DepVersionMismatch {
                        package: package.to_owned(),
                        expected_version: exp.version.clone(),
                        actual_version: act.version.clone(),
                    });
                }
                if !exp.sha256.eq_ignore_ascii_case(&act.sha256) {
                    drift.push(LockDrift::DepHashMismatch {
                        package: package.to_owned(),
                        expected_sha256: exp.sha256.clone(),
                        actual_sha256: act.sha256.clone(),
                    });
                }
            }
        }
    }
    for &package in act_map.keys() {
        if !exp_map.contains_key(package) {
            drift.push(LockDrift::UnexpectedDep {
                package: package.to_owned(),
            });
        }
    }
}

#[cfg(test)]
#[path = "deps.test.rs"]
mod tests;
