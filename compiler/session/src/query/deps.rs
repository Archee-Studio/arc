use std::collections::BTreeMap;

use crate::store::{CacheKeyBuilder, StoreKey};

use crate::query::error::QueryError;

const DEPS_DOMAIN: &str = "arc.query.deps.0.1.0";
const ABSENT_TAG: u8 = 0;
const PRESENT_TAG: u8 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DepSet {
    entries: BTreeMap<StoreKey, Option<StoreKey>>,
}

impl DepSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_present(&mut self, key: StoreKey, digest: StoreKey) {
        self.entries.insert(key, Some(digest));
    }

    pub fn record_absent(&mut self, key: StoreKey) {
        self.entries.insert(key, None);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn get(&self, key: &StoreKey) -> Option<&Option<StoreKey>> {
        self.entries.get(key)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&StoreKey, Option<&StoreKey>)> {
        self.entries.iter().map(|(k, v)| (k, v.as_ref()))
    }

    pub fn digest(&self) -> StoreKey {
        let mut builder = CacheKeyBuilder::new(DEPS_DOMAIN);
        builder.put_u64(u64::try_from(self.entries.len()).unwrap_or(u64::MAX));
        for (key, value) in &self.entries {
            builder.put_digest(key);
            builder.put_opt_digest(value.as_ref());
        }
        builder.finish()
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let count = u64::try_from(self.entries.len()).unwrap_or(u64::MAX);
        out.extend_from_slice(&count.to_le_bytes());
        for (key, value) in &self.entries {
            out.extend_from_slice(key.as_bytes());
            match value {
                None => out.push(ABSENT_TAG),
                Some(digest) => {
                    out.push(PRESENT_TAG);
                    out.extend_from_slice(digest.as_bytes());
                }
            }
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, QueryError> {
        let mut cursor = bytes;
        let count = read_u64(&mut cursor)?;
        let mut entries = BTreeMap::new();
        for _ in 0..count {
            let key = read_key(&mut cursor)?;
            let tag = read_u8(&mut cursor)?;
            let value = match tag {
                ABSENT_TAG => None,
                PRESENT_TAG => Some(read_key(&mut cursor)?),
                other => {
                    return Err(QueryError::Codec(format!(
                        "invalid dep presence tag: {other}"
                    )));
                }
            };
            entries.insert(key, value);
        }
        if !cursor.is_empty() {
            return Err(QueryError::Codec(
                "trailing bytes in encoded dep set".to_owned(),
            ));
        }
        Ok(Self { entries })
    }
}

pub(crate) fn read_u8(cursor: &mut &[u8]) -> Result<u8, QueryError> {
    let Some((&first, rest)) = cursor.split_first() else {
        return Err(QueryError::Codec("unexpected eof reading u8".to_owned()));
    };
    *cursor = rest;
    Ok(first)
}

pub(crate) fn read_u64(cursor: &mut &[u8]) -> Result<u64, QueryError> {
    let Some((head, rest)) = cursor.split_at_checked(8) else {
        return Err(QueryError::Codec("unexpected eof reading u64".to_owned()));
    };
    let mut buf = [0u8; 8];
    buf.copy_from_slice(head);
    *cursor = rest;
    Ok(u64::from_le_bytes(buf))
}

pub(crate) fn read_key(cursor: &mut &[u8]) -> Result<StoreKey, QueryError> {
    let Some((head, rest)) = cursor.split_at_checked(32) else {
        return Err(QueryError::Codec("unexpected eof reading key".to_owned()));
    };
    let mut buf = [0u8; 32];
    buf.copy_from_slice(head);
    *cursor = rest;
    Ok(StoreKey::from_bytes(buf))
}
