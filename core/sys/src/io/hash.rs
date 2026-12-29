use blake3::Hasher;

use crate::io::error::IoCodecError;

const HEX_LOWER: [u8; 16] = *b"0123456789abcdef";

#[must_use]
pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for &byte in bytes {
        let hi = usize::from(byte >> 4);
        let lo = usize::from(byte & 0x0f);
        if let (Some(&hc), Some(&lc)) = (HEX_LOWER.get(hi), HEX_LOWER.get(lo)) {
            out.push(char::from(hc));
            out.push(char::from(lc));
        }
    }
    out
}

pub fn hex_decode(input: &str) -> Result<Vec<u8>, IoCodecError> {
    let raw = input.as_bytes();
    if !raw.len().is_multiple_of(2) {
        return Err(IoCodecError::Conversion {
            context: "hex_decode",
            detail: format!("odd hex length {}", raw.len()),
        });
    }
    let mut out = Vec::with_capacity(raw.len() / 2);
    let mut iter = raw.iter().copied();
    while let (Some(hi_b), Some(lo_b)) = (iter.next(), iter.next()) {
        let hi = decode_nibble(hi_b)?;
        let lo = decode_nibble(lo_b)?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

pub fn hex_decode_32(input: &str) -> Result<[u8; 32], IoCodecError> {
    let bytes = hex_decode(input)?;
    let len = bytes.len();
    bytes.try_into().map_err(|_err| IoCodecError::Conversion {
        context: "hex_decode_32",
        detail: format!("expected 32 bytes, got {len}"),
    })
}

fn decode_nibble(byte: u8) -> Result<u8, IoCodecError> {
    match byte {
        b'0'..=b'9' => Ok(byte.saturating_sub(b'0')),
        b'a'..=b'f' => Ok(byte.saturating_sub(b'a').saturating_add(10)),
        b'A'..=b'F' => Ok(byte.saturating_sub(b'A').saturating_add(10)),
        other => Err(IoCodecError::Conversion {
            context: "hex_decode",
            detail: format!("invalid hex byte 0x{other:02x}"),
        }),
    }
}

#[derive(Clone, Debug, Default)]
pub struct FramedHasher {
    inner: Hasher,
}

impl FramedHasher {
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Hasher::new(),
        }
    }

    pub fn update_raw(&mut self, bytes: &[u8]) {
        let _h = self.inner.update(bytes);
    }

    pub fn update_u64(&mut self, value: u64) {
        let _h = self.inner.update(&value.to_le_bytes());
    }

    pub fn update_f64(&mut self, value: f64) {
        let canonical = if value == 0.0 { 0.0 } else { value };
        let _h = self.inner.update(&canonical.to_le_bytes());
    }

    pub fn update_bytes(&mut self, bytes: &[u8]) {
        let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        self.update_u64(len);
        let _h = self.inner.update(bytes);
    }

    pub fn update_str(&mut self, text: &str) {
        self.update_bytes(text.as_bytes());
    }

    pub fn update_u32_framed(&mut self, bytes: &[u8]) -> Result<(), IoCodecError> {
        let len = u32::try_from(bytes.len()).map_err(|_err| IoCodecError::Overflow {
            context: "u32 framed hash length",
        })?;
        let _h = self.inner.update(&len.to_le_bytes());
        let _h = self.inner.update(bytes);
        Ok(())
    }

    #[must_use]
    pub fn finalize_bytes(self) -> [u8; 32] {
        *self.inner.finalize().as_bytes()
    }

    #[must_use]
    pub fn finalize_hex(self) -> String {
        hex_encode(&self.finalize_bytes())
    }
}
