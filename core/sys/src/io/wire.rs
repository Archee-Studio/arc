use crate::io::error::IoCodecError;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WireWriter {
    buf: Vec<u8>,
}

impl WireWriter {
    pub const fn new() -> Self {
        Self { buf: Vec::new() }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buf: Vec::with_capacity(capacity),
        }
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.buf
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub fn clear(&mut self) {
        self.buf.clear();
    }

    pub fn write_u8(&mut self, value: u8) {
        self.buf.push(value);
    }

    pub fn write_bool(&mut self, value: bool) {
        self.buf.push(u8::from(value));
    }

    pub fn write_u16(&mut self, value: u16) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    pub fn write_u32(&mut self, value: u32) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    pub fn write_u64(&mut self, value: u64) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    pub fn write_i32(&mut self, value: i32) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    pub fn write_i64(&mut self, value: i64) {
        self.buf.extend_from_slice(&value.to_le_bytes());
    }

    pub fn write_f32(&mut self, value: f32) {
        let canonical = if value == 0.0 { 0.0_f32 } else { value };
        self.buf.extend_from_slice(&canonical.to_le_bytes());
    }

    pub fn write_f64(&mut self, value: f64) {
        let canonical = if value == 0.0 { 0.0_f64 } else { value };
        self.buf.extend_from_slice(&canonical.to_le_bytes());
    }

    pub fn write_raw(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), IoCodecError> {
        let len = u32::try_from(bytes.len()).map_err(|_err| IoCodecError::Overflow {
            context: "wire byte length",
        })?;
        self.write_u32(len);
        self.buf.extend_from_slice(bytes);
        Ok(())
    }

    pub fn write_str(&mut self, text: &str) -> Result<(), IoCodecError> {
        self.write_bytes(text.as_bytes())
    }

    pub fn pad_to_align(&mut self, align: usize) -> Result<usize, IoCodecError> {
        let target = align_up(self.buf.len(), align)?;
        let pad = target
            .checked_sub(self.buf.len())
            .ok_or(IoCodecError::Overflow {
                context: "wire alignment padding",
            })?;
        self.buf.resize(target, 0);
        Ok(pad)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct WireReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> WireReader<'a> {
    pub const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    pub const fn pos(&self) -> usize {
        self.pos
    }

    pub const fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    pub const fn is_empty(&self) -> bool {
        self.remaining() == 0
    }

    pub fn take(&mut self, len: usize) -> Result<&'a [u8], IoCodecError> {
        let end = self.pos.checked_add(len).ok_or(IoCodecError::Overflow {
            context: "wire reader offset",
        })?;
        let slice = self.bytes.get(self.pos..end).ok_or(IoCodecError::Truncated {
            need: end,
            got: self.bytes.len(),
        })?;
        self.pos = end;
        Ok(slice)
    }

    pub fn read_array<const N: usize>(&mut self) -> Result<[u8; N], IoCodecError> {
        let raw = self.take(N)?;
        let arr: [u8; N] = raw.try_into().map_err(|err| IoCodecError::Conversion {
            context: "wire fixed array",
            detail: format!("{err}"),
        })?;
        Ok(arr)
    }

    pub fn read_u8(&mut self) -> Result<u8, IoCodecError> {
        let [byte] = self.read_array::<1>()?;
        Ok(byte)
    }

    pub fn read_bool(&mut self) -> Result<bool, IoCodecError> {
        let saved = self.pos;
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            value => {
                self.pos = saved;
                Err(IoCodecError::InvalidBool { value })
            }
        }
    }

    pub fn read_u16(&mut self) -> Result<u16, IoCodecError> {
        Ok(u16::from_le_bytes(self.read_array::<2>()?))
    }

    pub fn read_u32(&mut self) -> Result<u32, IoCodecError> {
        Ok(u32::from_le_bytes(self.read_array::<4>()?))
    }

    pub fn read_u64(&mut self) -> Result<u64, IoCodecError> {
        Ok(u64::from_le_bytes(self.read_array::<8>()?))
    }

    pub fn read_i32(&mut self) -> Result<i32, IoCodecError> {
        Ok(i32::from_le_bytes(self.read_array::<4>()?))
    }

    pub fn read_i64(&mut self) -> Result<i64, IoCodecError> {
        Ok(i64::from_le_bytes(self.read_array::<8>()?))
    }

    pub fn read_f32(&mut self) -> Result<f32, IoCodecError> {
        Ok(f32::from_le_bytes(self.read_array::<4>()?))
    }

    pub fn read_f64(&mut self) -> Result<f64, IoCodecError> {
        Ok(f64::from_le_bytes(self.read_array::<8>()?))
    }

    pub fn read_bytes(&mut self) -> Result<&'a [u8], IoCodecError> {
        let saved = self.pos;
        let len_u32 = self.read_u32()?;
        let len = match usize::try_from(len_u32) {
            Ok(v) => v,
            Err(_err) => {
                self.pos = saved;
                return Err(IoCodecError::Overflow {
                    context: "wire byte length",
                });
            }
        };
        match self.take(len) {
            Ok(slice) => Ok(slice),
            Err(err) => {
                self.pos = saved;
                Err(err)
            }
        }
    }

    pub fn read_str(&mut self) -> Result<&'a str, IoCodecError> {
        let saved = self.pos;
        let raw = self.read_bytes()?;
        match std::str::from_utf8(raw) {
            Ok(text) => Ok(text),
            Err(err) => {
                self.pos = saved;
                Err(IoCodecError::InvalidUtf8 {
                    detail: err.to_string(),
                })
            }
        }
    }

    pub fn skip_padding(&mut self, align: usize) -> Result<usize, IoCodecError> {
        let saved = self.pos;
        let target = align_up(self.pos, align)?;
        let pad = target
            .checked_sub(self.pos)
            .ok_or(IoCodecError::Overflow {
                context: "wire skip padding",
            })?;
        let skipped = self.take(pad)?;
        for &byte in skipped {
            if byte != 0 {
                self.pos = saved;
                return Err(IoCodecError::InvalidTag {
                    context: "alignment padding",
                    tag: byte,
                });
            }
        }
        Ok(pad)
    }
}

fn align_up(value: usize, align: usize) -> Result<usize, IoCodecError> {
    if align == 0 || !align.is_power_of_two() {
        return Err(IoCodecError::InvalidAlignment { align });
    }
    let rem = value % align;
    if rem == 0 {
        return Ok(value);
    }
    let pad = align
        .checked_sub(rem)
        .ok_or(IoCodecError::Overflow { context: "align_up" })?;
    value
        .checked_add(pad)
        .ok_or(IoCodecError::Overflow { context: "align_up" })
}
