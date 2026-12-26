use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::DepError;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Semver {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Semver {
    #[must_use]
    pub const fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DepError> {
        let trimmed = raw.trim();
        let mut parts = trimmed.split('.');
        let Some(major_s) = parts.next() else {
            return Err(invalid_semver(raw, "expected major.minor.patch"));
        };
        let Some(minor_s) = parts.next() else {
            return Err(invalid_semver(raw, "expected major.minor.patch"));
        };
        let Some(patch_s) = parts.next() else {
            return Err(invalid_semver(raw, "expected major.minor.patch"));
        };
        if parts.next().is_some() {
            return Err(invalid_semver(raw, "too many dot-separated components"));
        }
        Ok(Self {
            major: parse_num(major_s).ok_or_else(|| invalid_semver(raw, "invalid major"))?,
            minor: parse_num(minor_s).ok_or_else(|| invalid_semver(raw, "invalid minor"))?,
            patch: parse_num(patch_s).ok_or_else(|| invalid_semver(raw, "invalid patch"))?,
        })
    }
}

impl fmt::Display for Semver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl FromStr for Semver {
    type Err = DepError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

fn invalid_semver(raw: &str, reason: &'static str) -> DepError {
    DepError::InvalidSemver {
        value: raw.to_owned(),
        reason,
    }
}

fn parse_num(raw: &str) -> Option<u64> {
    if raw.is_empty() || (raw.len() > 1 && raw.starts_with('0')) {
        return None;
    }
    if !raw.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    raw.parse::<u64>().ok()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CompOp {
    Any,
    Caret,
    Tilde,
    Ge,
    Le,
    Gt,
    Lt,
    Eq,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Comparator {
    op: CompOp,
    major: u64,
    minor: Option<u64>,
    patch: Option<u64>,
}

impl Comparator {
    fn matches(self, ver: &Semver) -> bool {
        let base = Semver::new(self.major, self.minor.unwrap_or(0), self.patch.unwrap_or(0));
        match self.op {
            CompOp::Any => true,
            CompOp::Eq => match (self.minor, self.patch) {
                (Some(_), Some(_)) => *ver == base,
                (Some(m), None) => ver.major == self.major && ver.minor == m,
                (None, _) => ver.major == self.major,
            },
            CompOp::Ge => *ver >= base,
            CompOp::Le => match (self.minor, self.patch) {
                (Some(_), Some(_)) => *ver <= base,
                (Some(m), None) => {
                    ver.major < self.major || (ver.major == self.major && ver.minor <= m)
                }
                (None, _) => ver.major <= self.major,
            },
            CompOp::Gt => match (self.minor, self.patch) {
                (Some(_), Some(_)) => *ver > base,
                (Some(m), None) => {
                    ver.major > self.major || (ver.major == self.major && ver.minor > m)
                }
                (None, _) => ver.major > self.major,
            },
            CompOp::Lt => *ver < base,
            CompOp::Tilde => {
                if *ver < base {
                    return false;
                }
                match self.minor {
                    Some(m) => match m.checked_add(1) {
                        Some(next_m) => *ver < Semver::new(self.major, next_m, 0),
                        None => self
                            .major
                            .checked_add(1)
                            .is_none_or(|next_maj| *ver < Semver::new(next_maj, 0, 0)),
                    },
                    None => self
                        .major
                        .checked_add(1)
                        .is_none_or(|next_maj| *ver < Semver::new(next_maj, 0, 0)),
                }
            }
            CompOp::Caret => {
                if *ver < base {
                    return false;
                }
                let upper = if self.major > 0 {
                    self.major.checked_add(1).map(|m| Semver::new(m, 0, 0))
                } else if let Some(minor) = self.minor {
                    if minor > 0 || self.patch.is_none() {
                        minor.checked_add(1).map(|m| Semver::new(0, m, 0))
                    } else {
                        self.patch
                            .unwrap_or(0)
                            .checked_add(1)
                            .map(|p| Semver::new(0, 0, p))
                    }
                } else {
                    Some(Semver::new(1, 0, 0))
                };
                upper.is_none_or(|limit| *ver < limit)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SemverReq {
    comparators: Vec<Comparator>,
}

impl SemverReq {
    pub fn parse(raw: &str) -> Result<Self, DepError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(DepError::InvalidReq {
                value: raw.to_owned(),
                reason: "requirement must not be empty",
            });
        }
        let mut comparators = Vec::new();
        for piece in trimmed.split(',') {
            let item = piece.trim();
            if item.is_empty() {
                return Err(DepError::InvalidReq {
                    value: raw.to_owned(),
                    reason: "empty comparator",
                });
            }
            comparators.push(parse_comparator(raw, item)?);
        }
        Ok(Self { comparators })
    }

    #[must_use]
    pub fn matches(&self, ver: &Semver) -> bool {
        self.comparators.iter().all(|comp| comp.matches(ver))
    }
}

fn parse_comparator(raw: &str, item: &str) -> Result<Comparator, DepError> {
    if item == "*" {
        return Ok(Comparator {
            op: CompOp::Any,
            major: 0,
            minor: None,
            patch: None,
        });
    }
    let (op, rest) = if let Some(s) = item.strip_prefix(">=") {
        (CompOp::Ge, s.trim())
    } else if let Some(s) = item.strip_prefix("<=") {
        (CompOp::Le, s.trim())
    } else if let Some(s) = item.strip_prefix('>') {
        (CompOp::Gt, s.trim())
    } else if let Some(s) = item.strip_prefix('<') {
        (CompOp::Lt, s.trim())
    } else if let Some(s) = item.strip_prefix('^') {
        (CompOp::Caret, s.trim())
    } else if let Some(s) = item.strip_prefix('~') {
        (CompOp::Tilde, s.trim())
    } else if let Some(s) = item.strip_prefix('=') {
        (CompOp::Eq, s.trim())
    } else {
        (CompOp::Eq, item)
    };
    let mut parts = rest.split('.');
    let major = parts
        .next()
        .and_then(parse_num)
        .ok_or_else(|| DepError::InvalidReq {
            value: raw.to_owned(),
            reason: "invalid major version",
        })?;
    let mut saw_wild = false;
    let minor = match parts.next() {
        Some("*") if op == CompOp::Eq => {
            saw_wild = true;
            None
        }
        Some(s) => Some(parse_num(s).ok_or_else(|| DepError::InvalidReq {
            value: raw.to_owned(),
            reason: "invalid minor version",
        })?),
        None => None,
    };
    let patch = match parts.next() {
        Some("*") if !saw_wild && op == CompOp::Eq => None,
        Some(_) if saw_wild => {
            return Err(DepError::InvalidReq {
                value: raw.to_owned(),
                reason: "wildcard must be the last component",
            });
        }
        Some(s) => Some(parse_num(s).ok_or_else(|| DepError::InvalidReq {
            value: raw.to_owned(),
            reason: "invalid patch version",
        })?),
        None => None,
    };
    if parts.next().is_some() {
        return Err(DepError::InvalidReq {
            value: raw.to_owned(),
            reason: "too many version components",
        });
    }
    Ok(Comparator {
        op,
        major,
        minor,
        patch,
    })
}
