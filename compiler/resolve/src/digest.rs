use arc_air::Digest;
use arc_sys_fs::{Fs, normalize_path};

use crate::error::PkgError;
use crate::manifest::PackageManifest;

pub const CONTENT_DOMAIN: &str = "arc.pkg.content.0.1.0";
pub const SEAL_DOMAIN: &str = "arc.pkg.seal.0.1.0";
pub const LOCK_DOMAIN: &str = "arc.pkg.lock.0.1.0";

pub(crate) fn update_framed(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let _h1 = hasher.update(&len.to_le_bytes());
    let _h2 = hasher.update(bytes);
}

pub(crate) fn join_path(base: &str, name: &str) -> String {
    if base.is_empty() {
        name.to_owned()
    } else {
        format!("{base}/{name}")
    }
}

pub(crate) fn collect_relative_files(
    fs: &dyn Fs,
    root: &str,
) -> Result<Vec<(String, String)>, PkgError> {
    let norm_root = normalize_path(root)?;
    let mut files = Vec::new();
    walk_dir(fs, &norm_root, "", &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

fn walk_dir(
    fs: &dyn Fs,
    root: &str,
    rel_dir: &str,
    out: &mut Vec<(String, String)>,
) -> Result<(), PkgError> {
    let full_dir = if rel_dir.is_empty() {
        root.to_owned()
    } else {
        join_path(root, rel_dir)
    };
    let mut entries = fs.list(&full_dir)?;
    entries.sort();
    for entry in entries {
        let rel = join_path(rel_dir, &entry);
        let full = join_path(root, &rel);
        if fs.is_dir(&full)? {
            walk_dir(fs, root, &rel, out)?;
        } else {
            out.push((rel, full));
        }
    }
    Ok(())
}

pub fn compute_package_digest(fs: &dyn Fs, package_dir: &str) -> Result<Digest, PkgError> {
    let files = collect_relative_files(fs, package_dir)?;
    let mut hasher = blake3::Hasher::new();
    update_framed(&mut hasher, CONTENT_DOMAIN.as_bytes());
    let count = u64::try_from(files.len()).unwrap_or(u64::MAX);
    let _h = hasher.update(&count.to_le_bytes());
    for (rel, full) in files {
        let data = fs.read(&full)?;
        update_framed(&mut hasher, rel.as_bytes());
        update_framed(&mut hasher, &data);
    }
    Ok(Digest::from_hash(hasher.finalize()))
}

#[must_use]
pub fn compute_seal_id(
    manifest: &PackageManifest,
    content_digest: Digest,
    dep_seals: &[(String, Digest)],
) -> Digest {
    let mut sorted = dep_seals.to_vec();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));

    let mut hasher = blake3::Hasher::new();
    update_framed(&mut hasher, SEAL_DOMAIN.as_bytes());
    update_framed(&mut hasher, manifest.name.as_bytes());
    let _m = hasher.update(&manifest.version.major.to_le_bytes());
    let _n = hasher.update(&manifest.version.minor.to_le_bytes());
    let _p = hasher.update(&manifest.version.patch.to_le_bytes());
    let truth_byte = u8::from(manifest.is_standard_truth);
    let _t = hasher.update(&[truth_byte]);
    let _g = hasher.update(&manifest.grants.0.to_le_bytes());
    let _c = hasher.update(content_digest.as_bytes());
    let dep_count = u64::try_from(sorted.len()).unwrap_or(u64::MAX);
    let _d = hasher.update(&dep_count.to_le_bytes());
    for (name, seal) in sorted {
        update_framed(&mut hasher, name.as_bytes());
        let _s = hasher.update(seal.as_bytes());
    }
    Digest::from_hash(hasher.finalize())
}

#[must_use]
pub fn parse_digest_hex(raw: &str) -> Option<Digest> {
    if raw.len() != 64 {
        return None;
    }
    let mut bytes = [0_u8; 32];
    let mut iter = raw.bytes();
    for slot in &mut bytes {
        let hi = hex_nibble(iter.next()?)?;
        let lo = hex_nibble(iter.next()?)?;
        *slot = (hi << 4) | lo;
    }
    Some(Digest(bytes))
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
