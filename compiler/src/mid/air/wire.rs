use std::collections::BTreeMap;

use crate::mid::air::Dims;
use crate::mid::air::header::AirError;
use crate::mid::air::types::{Digest, Interval};

pub(crate) struct StringPool {
    index: BTreeMap<String, u32>,
    items: Vec<String>,
}

impl StringPool {
    pub(crate) fn new() -> Self {
        Self {
            index: BTreeMap::new(),
            items: Vec::new(),
        }
    }

    pub(crate) fn intern(&mut self, text: &str) -> Result<u32, AirError> {
        if let Some(&id) = self.index.get(text) {
            return Ok(id);
        }
        let id = u32::try_from(self.items.len())
            .map_err(|err| AirError::Codec(format!("string pool overflow: {err}")))?;
        self.items.push(text.to_owned());
        self.index.insert(text.to_owned(), id);
        Ok(id)
    }

    pub(crate) fn encode(&self) -> Result<Vec<u8>, AirError> {
        let mut out = Vec::new();
        push_len(&mut out, self.items.len())?;
        for item in &self.items {
            let bytes = item.as_bytes();
            push_len(&mut out, bytes.len())?;
            out.extend_from_slice(bytes);
        }
        Ok(out)
    }
}

pub(crate) struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    pub(crate) const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    pub(crate) fn take(&mut self, n: usize) -> Result<&'a [u8], AirError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| AirError::Codec("cursor overflow".to_owned()))?;
        let slice = self.bytes.get(self.pos..end).ok_or(AirError::Truncated {
            need: end,
            got: self.bytes.len(),
        })?;
        self.pos = end;
        Ok(slice)
    }

    fn take_array<const N: usize>(&mut self) -> Result<[u8; N], AirError> {
        self.take(N)?
            .try_into()
            .map_err(|err| AirError::Codec(format!("expected {N} bytes: {err}")))
    }

    pub(crate) fn u8(&mut self) -> Result<u8, AirError> {
        let arr: [u8; 1] = self.take_array()?;
        Ok(arr[0])
    }

    pub(crate) fn u32(&mut self) -> Result<u32, AirError> {
        Ok(u32::from_le_bytes(self.take_array()?))
    }

    pub(crate) fn u64(&mut self) -> Result<u64, AirError> {
        Ok(u64::from_le_bytes(self.take_array()?))
    }

    pub(crate) fn f64(&mut self) -> Result<f64, AirError> {
        Ok(f64::from_le_bytes(self.take_array()?))
    }

    pub(crate) fn dims(&mut self) -> Result<Dims, AirError> {
        Ok(Dims::from_le_bytes(self.take_array()?))
    }

    pub(crate) fn digest(&mut self) -> Result<Digest, AirError> {
        Ok(Digest(self.take_array()?))
    }

    pub(crate) fn opt_interval(&mut self) -> Result<Option<Interval>, AirError> {
        match self.u8()? {
            0 => Ok(None),
            1 => Ok(Some(Interval {
                lo: self.f64()?,
                hi: self.f64()?,
            })),
            tag => Err(AirError::Codec(format!("invalid interval tag {tag}"))),
        }
    }

    pub(crate) fn opt_envelope(&mut self) -> Result<Option<[f64; 6]>, AirError> {
        match self.u8()? {
            0 => Ok(None),
            1 => Ok(Some([
                self.f64()?,
                self.f64()?,
                self.f64()?,
                self.f64()?,
                self.f64()?,
                self.f64()?,
            ])),
            tag => Err(AirError::Codec(format!("invalid envelope tag {tag}"))),
        }
    }

    pub(crate) fn opt_digest(&mut self) -> Result<Option<Digest>, AirError> {
        match self.u8()? {
            0 => Ok(None),
            1 => Ok(Some(self.digest()?)),
            tag => Err(AirError::Codec(format!("invalid digest tag {tag}"))),
        }
    }
}

pub(crate) fn push_len(out: &mut Vec<u8>, len: usize) -> Result<(), AirError> {
    let n =
        u32::try_from(len).map_err(|err| AirError::Codec(format!("length exceeds u32: {err}")))?;
    out.extend_from_slice(&n.to_le_bytes());
    Ok(())
}

pub(crate) fn push_opt_interval(out: &mut Vec<u8>, interval: Option<Interval>) {
    match interval {
        None => out.push(0),
        Some(iv) => {
            out.push(1);
            out.extend_from_slice(&iv.lo.to_le_bytes());
            out.extend_from_slice(&iv.hi.to_le_bytes());
        }
    }
}

pub(crate) fn push_opt_envelope(out: &mut Vec<u8>, env: Option<[f64; 6]>) {
    match env {
        None => out.push(0),
        Some(coords) => {
            out.push(1);
            for c in coords {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
    }
}

pub(crate) fn push_opt_digest(out: &mut Vec<u8>, digest: Option<Digest>) {
    match digest {
        None => out.push(0),
        Some(d) => {
            out.push(1);
            out.extend_from_slice(d.as_bytes());
        }
    }
}

pub(crate) fn decode_strings(bytes: &[u8]) -> Result<Vec<String>, AirError> {
    let mut cur = Cursor::new(bytes);
    let count = usize::try_from(cur.u32()?)
        .map_err(|err| AirError::Codec(format!("string count overflow: {err}")))?;
    let mut out = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let len = usize::try_from(cur.u32()?)
            .map_err(|err| AirError::Codec(format!("string length overflow: {err}")))?;
        let raw = cur.take(len)?;
        let s = std::str::from_utf8(raw)
            .map_err(|err| AirError::Codec(format!("invalid utf8 in string pool: {err}")))?;
        out.push(s.to_owned());
    }
    Ok(out)
}

pub(crate) fn get_string(pool: &[String], id: u32) -> Result<String, AirError> {
    let idx =
        usize::try_from(id).map_err(|err| AirError::Codec(format!("string id overflow: {err}")))?;
    pool.get(idx)
        .cloned()
        .ok_or_else(|| AirError::Codec(format!("string id {id} out of bounds")))
}
