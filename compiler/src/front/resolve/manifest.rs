use std::collections::BTreeMap;
use std::fmt;

use crate::mid::air::{GrantSet, SemVer};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DepSource {
    WorkspacePath(String),
    Registry { version_req: SemVer },
    Git { url: String, rev: String },
}

impl DepSource {
    #[must_use]
    pub fn encode_canonical(&self) -> String {
        match self {
            Self::WorkspacePath(path) => format!("path:{}", escape_field(path)),
            Self::Registry { version_req } => format!("registry:{version_req}"),
            Self::Git { url, rev } => {
                format!("git:{}@{}", escape_field(url), escape_field(rev))
            }
        }
    }

    pub fn decode_canonical(raw: &str) -> Option<Self> {
        if let Some(rest) = raw.strip_prefix("path:") {
            let path = unescape_field(rest)?;
            if path.is_empty() {
                return None;
            }
            return Some(Self::WorkspacePath(path));
        }
        if let Some(rest) = raw.strip_prefix("registry:") {
            let version_req = parse_semver(rest)?;
            return Some(Self::Registry { version_req });
        }
        if let Some(rest) = raw.strip_prefix("git:") {
            let (raw_url, raw_rev) = rest.split_once('@')?;
            let url = unescape_field(raw_url)?;
            let rev = unescape_field(raw_rev)?;
            if url.is_empty() || rev.is_empty() {
                return None;
            }
            return Some(Self::Git { url, rev });
        }
        None
    }
}

impl fmt::Display for DepSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.encode_canonical())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DepSpec {
    pub name: String,
    pub source: DepSource,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageManifest {
    pub name: String,
    pub version: SemVer,
    pub deps: Vec<DepSpec>,
    pub grants: GrantSet,
    pub is_standard_truth: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkspaceManifest {
    pub members: Vec<String>,
    pub approved_grants: BTreeMap<String, GrantSet>,
}

pub(crate) fn parse_semver(raw: &str) -> Option<SemVer> {
    let mut parts = raw.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer::new(major, minor, patch))
}

pub(crate) fn escape_field(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        match byte {
            b'%' | b' ' | b'\t' | b'\n' | b'\r' | b'@' => {
                out.push('%');
                out.push_str(&arc_sys::io::hash::hex_encode(&[byte]).to_ascii_uppercase());
            }
            b if b.is_ascii_graphic() => out.push(char::from(b)),
            b => {
                out.push('%');
                out.push_str(&arc_sys::io::hash::hex_encode(&[b]).to_ascii_uppercase());
            }
        }
    }
    out
}

pub(crate) fn unescape_field(raw: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(raw.len());
    let mut iter = raw.bytes();
    while let Some(byte) = iter.next() {
        if byte == b'%' {
            let pair = [iter.next()?, iter.next()?];
            let pair_str = std::str::from_utf8(&pair).ok()?;
            let decoded = arc_sys::io::hash::hex_decode(pair_str).ok()?;
            bytes.push(*decoded.first()?);
        } else {
            bytes.push(byte);
        }
    }
    String::from_utf8(bytes).ok()
}
