use std::fmt;

use crate::store::error::StoreError;

pub const STORE_KEY_DOMAIN: &str = "arc.store.key.0.1.0";
pub const STORE_SCHEMA_VERSION: u64 = 1;

const TAG_STR: u8 = 1;
const TAG_BYTES: u8 = 2;
const TAG_U64: u8 = 3;
const TAG_DIGEST: u8 = 4;
const TAG_OPT_DIGEST: u8 = 5;

const OPT_ABSENT: u8 = 0;
const OPT_PRESENT: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StoreKey([u8; 32]);

impl StoreKey {
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn hash_bytes(bytes: &[u8]) -> Self {
        Self(*blake3::hash(bytes).as_bytes())
    }

    pub fn to_hex(&self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(64);
        for byte in self.0 {
            let hi = usize::from(byte >> 4);
            let lo = usize::from(byte & 0x0f);
            if let (Some(&h), Some(&l)) = (HEX.get(hi), HEX.get(lo)) {
                out.push(char::from(h));
                out.push(char::from(l));
            }
        }
        out
    }

    pub fn from_hex(hex: &str) -> Result<Self, StoreError> {
        let bytes = hex.as_bytes();
        if bytes.len() != 64 {
            return Err(StoreError::InvalidHex);
        }
        let mut out = [0u8; 32];
        let (pairs, rem) = bytes.as_chunks::<2>();
        if !rem.is_empty() {
            return Err(StoreError::InvalidHex);
        }
        for (slot, pair) in out.iter_mut().zip(pairs) {
            *slot = (decode_nibble(pair[0])? << 4) | decode_nibble(pair[1])?;
        }
        Ok(Self(out))
    }

    pub fn shard_prefix(&self) -> String {
        let hex = self.to_hex();
        hex.get(0..2).map(str::to_owned).unwrap_or_default()
    }
}

impl fmt::Display for StoreKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

fn decode_nibble(b: u8) -> Result<u8, StoreError> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        _ => Err(StoreError::InvalidHex),
    }
}

fn len_le_bytes(len: usize) -> [u8; 8] {
    u64::try_from(len).unwrap_or(u64::MAX).to_le_bytes()
}

#[derive(Clone, Debug)]
pub struct CacheKeyBuilder {
    hasher: blake3::Hasher,
}

impl CacheKeyBuilder {
    pub fn new(domain: &str) -> Self {
        let mut builder = Self {
            hasher: blake3::Hasher::new(),
        };
        builder.put_str(STORE_KEY_DOMAIN);
        builder.put_u64(STORE_SCHEMA_VERSION);
        builder.put_str(domain);
        builder
    }

    pub fn with_default_domain() -> Self {
        Self::new("arc.store.entry.0.1.0")
    }

    pub fn put_str(&mut self, value: &str) -> &mut Self {
        self.hasher.update(&[TAG_STR]);
        self.hasher.update(&len_le_bytes(value.len()));
        self.hasher.update(value.as_bytes());
        self
    }

    pub fn put_bytes(&mut self, value: &[u8]) -> &mut Self {
        self.hasher.update(&[TAG_BYTES]);
        self.hasher.update(&len_le_bytes(value.len()));
        self.hasher.update(value);
        self
    }

    pub fn put_u64(&mut self, value: u64) -> &mut Self {
        self.hasher.update(&[TAG_U64]);
        self.hasher.update(&value.to_le_bytes());
        self
    }

    pub fn put_digest(&mut self, digest: &StoreKey) -> &mut Self {
        self.hasher.update(&[TAG_DIGEST]);
        self.hasher.update(digest.as_bytes());
        self
    }

    pub fn put_opt_digest(&mut self, digest: Option<&StoreKey>) -> &mut Self {
        self.hasher.update(&[TAG_OPT_DIGEST]);
        match digest {
            None => {
                self.hasher.update(&[OPT_ABSENT]);
            }
            Some(d) => {
                self.hasher.update(&[OPT_PRESENT]);
                self.hasher.update(d.as_bytes());
            }
        }
        self
    }

    pub fn finish(self) -> StoreKey {
        StoreKey::from_bytes(*self.hasher.finalize().as_bytes())
    }
}
