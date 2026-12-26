use std::path::Path;

use arc_cad::{resolve_chain, resolve_profile};
use arc_design::Value;
use sha2::{Digest as _, Sha256};

use crate::folder::lock::LockError;
use crate::folder::project::{SourceStore, read_pack_bytes};

pub(crate) fn hash_len(hasher: &mut Sha256, len: usize) {
    hasher.update(u64::try_from(len).unwrap_or(u64::MAX).to_le_bytes());
}

pub(crate) fn hash_str(hasher: &mut Sha256, text: &str) {
    hash_len(hasher, text.len());
    hasher.update(text.as_bytes());
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex_lower(&hasher.finalize())
}

pub(crate) fn hex_lower(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for &byte in bytes {
        let hi = usize::from(byte >> 4);
        let lo = usize::from(byte & 0x0f);
        if let Some(&ch) = DIGITS.get(hi) {
            out.push(char::from(ch));
        }
        if let Some(&ch) = DIGITS.get(lo) {
            out.push(char::from(ch));
        }
    }
    out
}

pub(crate) fn hash_standard(
    profile: &str,
    language: Option<&str>,
    overlay: Option<&str>,
    root: &Path,
    store: &dyn SourceStore,
) -> Result<String, LockError> {
    let chain = resolve_chain(profile).map_err(|err| LockError::Standard {
        profile: profile.to_owned(),
        reason: match err {
            arc_cad::ChainError::UnknownProfile => "unknown profile",
            arc_cad::ChainError::UnknownBase => "unknown base profile",
            arc_cad::ChainError::Cycle => "inheritance cycle",
        },
    })?;
    let facets = resolve_profile(profile).map_err(|err| LockError::Standard {
        profile: profile.to_owned(),
        reason: match err {
            arc_cad::ChainError::UnknownProfile => "unknown profile",
            arc_cad::ChainError::UnknownBase => "unknown base profile",
            arc_cad::ChainError::Cycle => "inheritance cycle",
        },
    })?;
    let mut hasher = Sha256::new();
    hash_len(&mut hasher, chain.len());
    for link in chain {
        hash_str(&mut hasher, link);
    }
    hash_value(&mut hasher, &facets);
    if language.is_some() || overlay.is_some() {
        hasher.update(*b"EXT");
        hash_opt_str(&mut hasher, language);
        hash_opt_str(&mut hasher, overlay);
        if let Some(rel) = overlay {
            let bytes = read_pack_bytes(rel, root, store)?;
            hash_str(&mut hasher, &sha256_hex(&bytes));
        }
    }
    Ok(hex_lower(&hasher.finalize()))
}

fn hash_opt_str(hasher: &mut Sha256, text: Option<&str>) {
    match text {
        Some(value) => {
            hasher.update([1u8]);
            hash_str(hasher, value);
        }
        None => hasher.update([0u8]),
    }
}

fn hash_value(hasher: &mut Sha256, value: &Value) {
    match value {
        Value::Number(quantity) => {
            hasher.update(*b"N");
            let raw_bits = quantity.base.to_bits();
            let bits = if raw_bits == (-0.0_f64).to_bits() {
                0u64
            } else {
                raw_bits
            };
            hasher.update(bits.to_le_bytes());
            for dim in quantity.dims {
                hasher.update(dim.to_le_bytes());
            }
            hash_opt_str(hasher, quantity.unit.as_deref());
            hash_opt_str(hasher, quantity.fit.as_deref());
        }
        Value::Text(text) => {
            hasher.update(*b"T");
            hash_str(hasher, text);
        }
        Value::Flag(flag) => {
            hasher.update([b'F', u8::from(*flag)]);
        }
        Value::List(items) => {
            hasher.update(*b"L");
            hash_len(hasher, items.len());
            for item in items {
                hash_value(hasher, item);
            }
        }
        Value::Record(fields) => {
            hasher.update(*b"R");
            let mut sorted: Vec<(&str, &Value)> = fields
                .iter()
                .map(|(key, val)| (key.as_str(), val))
                .collect();
            sorted.sort_by(|a, b| a.0.cmp(b.0));
            hash_len(hasher, sorted.len());
            for (key, val) in sorted {
                hash_str(hasher, key);
                hash_value(hasher, val);
            }
        }
        Value::Thing { id, path } => {
            hasher.update(*b"H");
            hash_len(hasher, *id);
            hash_str(hasher, path);
        }
    }
}
