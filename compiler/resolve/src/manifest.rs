use std::collections::BTreeMap;
use std::fmt;

use arc_air::{GrantSet, SemVer};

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
                out.push(hex_upper(byte >> 4));
                out.push(hex_upper(byte & 0x0f));
            }
            b if b.is_ascii_graphic() => out.push(char::from(b)),
            b => {
                out.push('%');
                out.push(hex_upper(b >> 4));
                out.push(hex_upper(b & 0x0f));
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
            let hi = hex_value(iter.next()?)?;
            let lo = hex_value(iter.next()?)?;
            bytes.push((hi << 4) | lo);
        } else {
            bytes.push(byte);
        }
    }
    String::from_utf8(bytes).ok()
}

fn hex_upper(nibble: u8) -> char {
    match nibble {
        0 => '0',
        1 => '1',
        2 => '2',
        3 => '3',
        4 => '4',
        5 => '5',
        6 => '6',
        7 => '7',
        8 => '8',
        9 => '9',
        10 => 'A',
        11 => 'B',
        12 => 'C',
        13 => 'D',
        14 => 'E',
        _ => 'F',
    }
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
