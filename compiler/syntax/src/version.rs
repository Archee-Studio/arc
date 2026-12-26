use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::VERSION;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ArcVersion {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("invalid arc version `{0}`: expected MAJOR.MINOR.PATCH")]
pub struct ParseArcVersionError(pub String);

pub const SUPPORTED_MIN: ArcVersion = ArcVersion::new(0, 1, 0);
pub const SUPPORTED_MAX: ArcVersion = ArcVersion::new(0, 2, 0);

pub const COMPILER_VERSION: ArcVersion = match ArcVersion::parse(VERSION) {
    Some(version) => version,
    None => SUPPORTED_MIN,
};

pub const DEFAULT_EDITION: Edition = Edition::V01;
pub const CURRENT_EDITION: Edition = Edition::V02;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Edition {
    V01,
    V02,
}

impl Edition {
    #[must_use]
    pub const fn from_version(version: ArcVersion) -> Option<Self> {
        if version.major != 0 {
            return None;
        }
        match (version.minor, version.patch) {
            (1, _) => Some(Self::V01),
            (2, 0) => Some(Self::V02),
            _ => None,
        }
    }

    #[must_use]
    pub const fn for_file(version: Option<ArcVersion>) -> Self {
        match version {
            Some(version) => match Self::from_version(version) {
                Some(edition) => edition,
                None => DEFAULT_EDITION,
            },
            None => DEFAULT_EDITION,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::V01 => "0.1",
            Self::V02 => "0.2",
        }
    }

    #[must_use]
    pub const fn min_version(self) -> ArcVersion {
        match self {
            Self::V01 => SUPPORTED_MIN,
            Self::V02 => SUPPORTED_MAX,
        }
    }

    #[must_use]
    pub const fn is_legacy(self) -> bool {
        matches!(self, Self::V01)
    }

    #[must_use]
    pub const fn is_strict(self) -> bool {
        matches!(self, Self::V02)
    }

    #[must_use]
    pub const fn allows_implicit_export(self) -> bool {
        matches!(self, Self::V01)
    }

    #[must_use]
    pub const fn requires_explicit_units(self) -> bool {
        matches!(self, Self::V02)
    }

    #[must_use]
    pub const fn forbids_duplicate_imports(self) -> bool {
        matches!(self, Self::V02)
    }
}

impl fmt::Display for Edition {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.label())
    }
}

const fn digit(byte: u8) -> Option<u16> {
    match byte {
        b'0' => Some(0),
        b'1' => Some(1),
        b'2' => Some(2),
        b'3' => Some(3),
        b'4' => Some(4),
        b'5' => Some(5),
        b'6' => Some(6),
        b'7' => Some(7),
        b'8' => Some(8),
        b'9' => Some(9),
        _ => None,
    }
}

const fn parse_part(mut bytes: &[u8]) -> Option<(u16, &[u8])> {
    let [first, rest @ ..] = bytes else {
        return None;
    };
    let Some(mut value) = digit(*first) else {
        return None;
    };
    bytes = rest;
    if *first == b'0' {
        return Some((0, bytes));
    }
    while let [byte, rest @ ..] = bytes {
        let Some(place) = digit(*byte) else {
            break;
        };
        let Some(shifted) = value.checked_mul(10) else {
            return None;
        };
        let Some(next) = shifted.checked_add(place) else {
            return None;
        };
        value = next;
        bytes = rest;
    }
    Some((value, bytes))
}

impl ArcVersion {
    #[must_use]
    pub const fn new(major: u16, minor: u16, patch: u16) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    #[must_use]
    pub const fn parse(text: &str) -> Option<Self> {
        let Some((major, rest)) = parse_part(text.as_bytes()) else {
            return None;
        };
        let [b'.', rest @ ..] = rest else {
            return None;
        };
        let Some((minor, rest)) = parse_part(rest) else {
            return None;
        };
        let [b'.', rest @ ..] = rest else {
            return None;
        };
        let Some((patch, rest)) = parse_part(rest) else {
            return None;
        };
        if !rest.is_empty() {
            return None;
        }
        Some(Self::new(major, minor, patch))
    }

    #[must_use]
    pub const fn is_older_than(self, other: Self) -> bool {
        if self.major != other.major {
            return self.major < other.major;
        }
        if self.minor != other.minor {
            return self.minor < other.minor;
        }
        self.patch < other.patch
    }

    #[must_use]
    pub const fn is_supported(self) -> bool {
        self.major == 0 && !self.is_older_than(SUPPORTED_MIN) && !SUPPORTED_MAX.is_older_than(self)
    }

    #[must_use]
    pub const fn edition(self) -> Option<Edition> {
        Edition::from_version(self)
    }
}

impl fmt::Display for ArcVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl FromStr for ArcVersion {
    type Err = ParseArcVersionError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text).ok_or_else(|| ParseArcVersionError(text.to_owned()))
    }
}

#[cfg(test)]
#[path = "version.test.rs"]
mod tests;
