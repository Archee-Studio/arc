use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::SealError;
use super::hash::semantic_hashes;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealFile {
    pub seals: BTreeMap<String, String>,
}

impl SealFile {
    #[must_use]
    pub fn new(seals: BTreeMap<String, String>) -> Self {
        Self { seals }
    }

    #[must_use]
    pub fn to_toml(&self) -> String {
        let mut out = String::from("[seals]\n");
        for (part, digest) in &self.seals {
            let key = format_toml_key(part);
            out.push_str(&key);
            out.push_str(" = \"");
            out.push_str(digest);
            out.push_str("\"\n");
        }
        out
    }

    pub fn from_toml(text: &str) -> Result<Self, SealError> {
        let mut seals = BTreeMap::new();
        for (idx, raw) in text.lines().enumerate() {
            let line_no = idx + 1;
            let trimmed = strip_comment(raw).trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                let inner = trimmed
                    .strip_prefix('[')
                    .and_then(|s| s.strip_suffix(']'))
                    .map(str::trim)
                    .unwrap_or("");
                if inner == "seals" {
                    continue;
                }
                return Err(SealError::InvalidFormat(format!(
                    "line {line_no}: unexpected section [{inner}]"
                )));
            }
            let Some((raw_key, raw_val)) = trimmed.split_once('=') else {
                return Err(SealError::InvalidFormat(format!(
                    "line {line_no}: expected key = \"hash\""
                )));
            };
            let key = parse_toml_key(raw_key.trim(), line_no)?;
            let val = parse_quoted(raw_val.trim(), line_no)?;
            validate_digest(&key, &val)?;
            if seals.insert(key.clone(), val).is_some() {
                return Err(SealError::InvalidFormat(format!(
                    "line {line_no}: duplicate seal for `{key}`"
                )));
            }
        }
        Ok(Self { seals })
    }

    pub fn to_json(&self) -> Result<String, SealError> {
        serde_json::to_string_pretty(self).map_err(|err| SealError::Serialization(err.to_string()))
    }

    pub fn from_json(text: &str) -> Result<Self, SealError> {
        let parsed: Self =
            serde_json::from_str(text).map_err(|err| SealError::InvalidFormat(err.to_string()))?;
        for (part, digest) in &parsed.seals {
            validate_digest(part, digest)?;
        }
        Ok(parsed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SealViolation {
    Tampered {
        part: String,
        expected: String,
        actual: String,
    },
    Missing {
        part: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealReport {
    pub ok: bool,
    pub checked: usize,
    pub intact: Vec<String>,
    pub violations: Vec<SealViolation>,
}

impl SealReport {
    #[must_use]
    pub const fn is_ok(&self) -> bool {
        self.ok
    }
}

pub fn seal_parts(source: &str, names: &[&str]) -> Result<SealFile, SealError> {
    let hashes = semantic_hashes(source)?;
    let mut seals = BTreeMap::new();
    for &name in names {
        let Some(digest) = hashes.get(name) else {
            return Err(SealError::UnknownPart(name.to_owned()));
        };
        seals.insert(name.to_owned(), digest.clone());
    }
    Ok(SealFile { seals })
}

pub fn seal_all(source: &str) -> Result<SealFile, SealError> {
    let hashes = semantic_hashes(source)?;
    Ok(SealFile { seals: hashes })
}

pub fn verify_seals(source: &str, seal: &SealFile) -> Result<SealReport, SealError> {
    let hashes = semantic_hashes(source)?;
    let mut intact = Vec::new();
    let mut violations = Vec::new();
    for (part, expected) in &seal.seals {
        match hashes.get(part) {
            None => violations.push(SealViolation::Missing { part: part.clone() }),
            Some(actual) if actual != expected => violations.push(SealViolation::Tampered {
                part: part.clone(),
                expected: expected.clone(),
                actual: actual.clone(),
            }),
            Some(_) => intact.push(part.clone()),
        }
    }
    Ok(SealReport {
        ok: violations.is_empty(),
        checked: seal.seals.len(),
        intact,
        violations,
    })
}

fn validate_digest(part: &str, digest: &str) -> Result<(), SealError> {
    if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(SealError::InvalidFormat(format!(
            "part `{part}` has invalid SHA-256 digest `{digest}`"
        )));
    }
    Ok(())
}

fn strip_comment(line: &str) -> &str {
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_quotes = !in_quotes;
            continue;
        }
        if ch == '#' && !in_quotes {
            return line.get(..idx).unwrap_or(line);
        }
    }
    line
}

fn is_bare_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn format_toml_key(key: &str) -> String {
    if is_bare_key(key) {
        return key.to_owned();
    }
    let mut out = String::with_capacity(key.len() + 2);
    out.push('"');
    for ch in key.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn parse_toml_key(raw: &str, line_no: usize) -> Result<String, SealError> {
    if raw.starts_with('"') {
        return parse_quoted(raw, line_no);
    }
    if is_bare_key(raw) {
        return Ok(raw.to_owned());
    }
    Err(SealError::InvalidFormat(format!(
        "line {line_no}: invalid key `{raw}`"
    )))
}

fn parse_quoted(raw: &str, line_no: usize) -> Result<String, SealError> {
    let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return Err(SealError::InvalidFormat(format!(
            "line {line_no}: expected quoted string, found `{raw}`"
        )));
    };
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => {
                    return Err(SealError::InvalidFormat(format!(
                        "line {line_no}: invalid escape \\{other}"
                    )));
                }
                None => {
                    return Err(SealError::InvalidFormat(format!(
                        "line {line_no}: trailing backslash"
                    )));
                }
            }
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}
