use std::collections::BTreeMap;

use crate::mid::air::{Digest, SemVer};
use arc_sys::fs::Fs;

use crate::front::resolve::digest::{
    LOCK_DOMAIN, collect_relative_files, compute_package_digest, compute_seal_id, join_path,
    parse_digest_hex, update_framed,
};
use crate::front::resolve::error::PkgError;
use crate::front::resolve::manifest::{DepSource, escape_field, parse_semver, unescape_field};
use crate::front::resolve::resolver::ResolvedGraph;

pub const LOCK_FORMAT_VERSION: &str = "0.1.0";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedPackage {
    pub name: String,
    pub version: SemVer,
    pub source: DepSource,
    pub content_digest: Digest,
    pub seal_id: Digest,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArcLock {
    pub format_version: String,
    pub packages: Vec<LockedPackage>,
    pub lock_digest: Digest,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VendorReport {
    pub package_count: usize,
    pub file_count: usize,
    pub total_bytes: u64,
    pub lock_path: String,
}

#[must_use]
pub fn compute_lock_digest(packages: &[LockedPackage]) -> Digest {
    let mut hasher = blake3::Hasher::new();
    update_framed(&mut hasher, LOCK_DOMAIN.as_bytes());
    update_framed(&mut hasher, LOCK_FORMAT_VERSION.as_bytes());
    let count = u64::try_from(packages.len()).unwrap_or(u64::MAX);
    let _c = hasher.update(&count.to_le_bytes());
    for pkg in packages {
        update_framed(&mut hasher, pkg.name.as_bytes());
        let _maj = hasher.update(&pkg.version.major.to_le_bytes());
        let _min = hasher.update(&pkg.version.minor.to_le_bytes());
        let _pat = hasher.update(&pkg.version.patch.to_le_bytes());
        let src = pkg.source.encode_canonical();
        update_framed(&mut hasher, src.as_bytes());
        let _cd = hasher.update(pkg.content_digest.as_bytes());
        let _sd = hasher.update(pkg.seal_id.as_bytes());
    }
    Digest::from_hash(hasher.finalize())
}

pub fn build_lock(
    resolved: &ResolvedGraph,
    fs: &dyn Fs,
    pkg_roots: &BTreeMap<String, String>,
) -> Result<ArcLock, PkgError> {
    let mut content_digests: BTreeMap<String, Digest> = BTreeMap::new();
    for pkg in &resolved.packages {
        let root = pkg_roots
            .get(&pkg.manifest.name)
            .ok_or_else(|| PkgError::MissingPackageRoot {
                package: pkg.manifest.name.clone(),
            })?;
        let digest = compute_package_digest(fs, root)?;
        let _prev = content_digests.insert(pkg.manifest.name.clone(), digest);
    }

    let mut seals: BTreeMap<String, Digest> = BTreeMap::new();
    for name in &resolved.topo_order {
        let pkg = resolved
            .get(name)
            .ok_or_else(|| PkgError::MissingPackage {
                package: name.clone(),
                required_by: None,
            })?;
        let content_digest = content_digests
            .get(name)
            .copied()
            .ok_or_else(|| PkgError::MissingPackageRoot {
                package: name.clone(),
            })?;
        let mut dep_seals = Vec::with_capacity(pkg.manifest.deps.len());
        for dep in &pkg.manifest.deps {
            if let Some(seal) = seals.get(&dep.name).copied() {
                dep_seals.push((dep.name.clone(), seal));
            }
        }
        let seal_id = compute_seal_id(&pkg.manifest, content_digest, &dep_seals);
        let _prev = seals.insert(name.clone(), seal_id);
    }

    let mut packages = Vec::with_capacity(resolved.packages.len());
    for pkg in &resolved.packages {
        let name = &pkg.manifest.name;
        let content_digest = content_digests
            .get(name)
            .copied()
            .ok_or_else(|| PkgError::MissingPackageRoot {
                package: name.clone(),
            })?;
        let seal_id = seals.get(name).copied().ok_or_else(|| PkgError::MissingPackage {
            package: name.clone(),
            required_by: None,
        })?;
        packages.push(LockedPackage {
            name: name.clone(),
            version: pkg.manifest.version,
            source: pkg.source.clone(),
            content_digest,
            seal_id,
        });
    }
    packages.sort_by(|a, b| a.name.cmp(&b.name));
    let lock_digest = compute_lock_digest(&packages);

    Ok(ArcLock {
        format_version: LOCK_FORMAT_VERSION.to_owned(),
        packages,
        lock_digest,
    })
}

#[must_use]
pub fn encode_lock(lock: &ArcLock) -> String {
    let mut order: Vec<&LockedPackage> = lock.packages.iter().collect();
    if !order.windows(2).all(|w| match (w.first(), w.get(1)) {
        (Some(a), Some(b)) => a.name <= b.name,
        _ => true,
    }) {
        order.sort_by(|a, b| a.name.cmp(&b.name));
    }
    let mut out = String::new();
    out.push_str("arc-lock ");
    out.push_str(&lock.format_version);
    out.push('\n');
    out.push_str("digest ");
    out.push_str(&lock.lock_digest.to_string());
    out.push('\n');
    for pkg in order {
        out.push_str("package ");
        out.push_str(&escape_field(&pkg.name));
        out.push(' ');
        out.push_str(&pkg.version.to_string());
        out.push(' ');
        out.push_str(&pkg.source.encode_canonical());
        out.push(' ');
        out.push_str(&pkg.content_digest.to_string());
        out.push(' ');
        out.push_str(&pkg.seal_id.to_string());
        out.push('\n');
    }
    out
}

pub fn decode_lock(text: &str) -> Result<ArcLock, PkgError> {
    let mut lines = text.lines().enumerate();
    let Some((_, header)) = lines.next() else {
        return Err(PkgError::InvalidLockFormat {
            line: 1,
            reason: String::from("missing arc-lock header"),
        });
    };
    let Some(version) = header.strip_prefix("arc-lock ") else {
        return Err(PkgError::InvalidLockFormat {
            line: 1,
            reason: String::from("expected 'arc-lock <version>'"),
        });
    };
    if version != LOCK_FORMAT_VERSION {
        return Err(PkgError::UnsupportedLockVersion {
            version: version.to_owned(),
        });
    }

    let Some((_, digest_line)) = lines.next() else {
        return Err(PkgError::InvalidLockFormat {
            line: 2,
            reason: String::from("missing lock digest line"),
        });
    };
    let Some(digest_hex) = digest_line.strip_prefix("digest ") else {
        return Err(PkgError::InvalidLockFormat {
            line: 2,
            reason: String::from("expected 'digest <64-hex>'"),
        });
    };
    let expected_digest = parse_digest_hex(digest_hex).ok_or_else(|| PkgError::InvalidLockFormat {
        line: 2,
        reason: String::from("invalid 256-bit hex digest"),
    })?;

    let mut packages: Vec<LockedPackage> = Vec::new();
    for (idx, raw_line) in lines {
        let line_no = idx + 1;
        if raw_line.is_empty() {
            continue;
        }
        let mut fields = raw_line.split(' ');
        let tag = fields.next().unwrap_or("");
        if tag != "package" {
            return Err(PkgError::InvalidLockFormat {
                line: line_no,
                reason: String::from("expected 'package' entry"),
            });
        }
        let raw_name = fields.next().ok_or_else(|| PkgError::InvalidLockFormat {
            line: line_no,
            reason: String::from("missing package name"),
        })?;
        let raw_version = fields.next().ok_or_else(|| PkgError::InvalidLockFormat {
            line: line_no,
            reason: String::from("missing package version"),
        })?;
        let raw_source = fields.next().ok_or_else(|| PkgError::InvalidLockFormat {
            line: line_no,
            reason: String::from("missing package source"),
        })?;
        let raw_content = fields.next().ok_or_else(|| PkgError::InvalidLockFormat {
            line: line_no,
            reason: String::from("missing content digest"),
        })?;
        let raw_seal = fields.next().ok_or_else(|| PkgError::InvalidLockFormat {
            line: line_no,
            reason: String::from("missing seal id"),
        })?;
        if fields.next().is_some() {
            return Err(PkgError::InvalidLockFormat {
                line: line_no,
                reason: String::from("unexpected trailing field"),
            });
        }

        let name = unescape_field(raw_name).ok_or_else(|| PkgError::InvalidLockFormat {
            line: line_no,
            reason: String::from("invalid escaped package name"),
        })?;
        let version = parse_semver(raw_version).ok_or_else(|| PkgError::InvalidLockFormat {
            line: line_no,
            reason: String::from("invalid semver"),
        })?;
        let source = DepSource::decode_canonical(raw_source).ok_or_else(|| {
            PkgError::InvalidLockFormat {
                line: line_no,
                reason: String::from("invalid package source"),
            }
        })?;
        let content_digest =
            parse_digest_hex(raw_content).ok_or_else(|| PkgError::InvalidLockFormat {
                line: line_no,
                reason: String::from("invalid content digest"),
            })?;
        let seal_id = parse_digest_hex(raw_seal).ok_or_else(|| PkgError::InvalidLockFormat {
            line: line_no,
            reason: String::from("invalid seal id"),
        })?;

        if let Some(prev) = packages.last()
            && prev.name >= name
        {
            return Err(PkgError::InvalidLockFormat {
                line: line_no,
                reason: String::from("packages must be strictly sorted by name"),
            });
        }

        packages.push(LockedPackage {
            name,
            version,
            source,
            content_digest,
            seal_id,
        });
    }

    let actual_digest = compute_lock_digest(&packages);
    if actual_digest != expected_digest {
        return Err(PkgError::LockDigestMismatch {
            expected: expected_digest,
            actual: actual_digest,
        });
    }

    Ok(ArcLock {
        format_version: LOCK_FORMAT_VERSION.to_owned(),
        packages,
        lock_digest: expected_digest,
    })
}

pub fn verify_lock(
    lock: &ArcLock,
    fs: &dyn Fs,
    pkg_roots: &BTreeMap<String, String>,
) -> Result<(), PkgError> {
    if lock.format_version != LOCK_FORMAT_VERSION {
        return Err(PkgError::UnsupportedLockVersion {
            version: lock.format_version.clone(),
        });
    }
    let recomputed_lock = compute_lock_digest(&lock.packages);
    if recomputed_lock != lock.lock_digest {
        return Err(PkgError::LockDigestMismatch {
            expected: lock.lock_digest,
            actual: recomputed_lock,
        });
    }
    for pkg in &lock.packages {
        let root = pkg_roots
            .get(&pkg.name)
            .ok_or_else(|| PkgError::MissingPackageRoot {
                package: pkg.name.clone(),
            })?;
        let actual = compute_package_digest(fs, root)?;
        if actual != pkg.content_digest {
            return Err(PkgError::PackageDigestMismatch {
                package: pkg.name.clone(),
                expected: pkg.content_digest,
                actual,
            });
        }
    }
    Ok(())
}

pub fn vendor_packages(
    lock: &ArcLock,
    fs: &mut dyn Fs,
    pkg_roots: &BTreeMap<String, String>,
    vendor_dir: &str,
) -> Result<VendorReport, PkgError> {
    verify_lock(lock, fs, pkg_roots)?;

    let mut file_count = 0_usize;
    let mut total_bytes = 0_u64;

    for pkg in &lock.packages {
        let root = pkg_roots
            .get(&pkg.name)
            .ok_or_else(|| PkgError::MissingPackageRoot {
                package: pkg.name.clone(),
            })?;
        let files = collect_relative_files(fs, root)?;
        let dest_root = join_path(vendor_dir, &pkg.name);
        for (rel, full_src) in files {
            let data = fs.read(&full_src)?;
            let dest_path = join_path(&dest_root, &rel);
            fs.write_atomic(&dest_path, &data)?;
            file_count += 1;
            total_bytes += u64::try_from(data.len()).unwrap_or(0);
        }
    }

    let lock_path = join_path(vendor_dir, "Arc.lock");
    let encoded = encode_lock(lock);
    fs.write_atomic(&lock_path, encoded.as_bytes())?;

    Ok(VendorReport {
        package_count: lock.packages.len(),
        file_count,
        total_bytes,
        lock_path,
    })
}
