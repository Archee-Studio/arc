use crate::error::IoCodecError;
use crate::wire::WireReader;

pub const ALIGNMENT: usize = 8;

pub fn align_up(value: usize, align: usize) -> Result<usize, IoCodecError> {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlignedView<'a> {
    bytes: &'a [u8],
}

impl<'a> AlignedView<'a> {
    pub fn new(bytes: &'a [u8]) -> Result<Self, IoCodecError> {
        let addr = bytes.as_ptr().addr();
        if !addr.is_multiple_of(ALIGNMENT) {
            return Err(IoCodecError::Unaligned {
                addr,
                align: ALIGNMENT,
            });
        }
        Ok(Self { bytes })
    }

    pub const fn as_bytes(&self) -> &'a [u8] {
        self.bytes
    }

    pub const fn len(&self) -> usize {
        self.bytes.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn slice(&self, offset: usize, len: usize) -> Result<&'a [u8], IoCodecError> {
        let end = offset.checked_add(len).ok_or(IoCodecError::Overflow {
            context: "aligned slice",
        })?;
        self.bytes
            .get(offset..end)
            .ok_or(IoCodecError::OutOfBounds {
                offset,
                len,
                total: self.bytes.len(),
            })
    }

    pub fn subview(&self, offset: usize, len: usize) -> Result<AlignedView<'a>, IoCodecError> {
        let sub = self.slice(offset, len)?;
        Self::new(sub)
    }

    pub fn read_array<const N: usize>(&self, offset: usize) -> Result<[u8; N], IoCodecError> {
        let raw = self.slice(offset, N)?;
        raw.try_into().map_err(|err| IoCodecError::Conversion {
            context: "aligned fixed array",
            detail: format!("{err}"),
        })
    }

    pub fn read_u32_le(&self, offset: usize) -> Result<u32, IoCodecError> {
        Ok(u32::from_le_bytes(self.read_array::<4>(offset)?))
    }

    pub fn read_u64_le(&self, offset: usize) -> Result<u64, IoCodecError> {
        Ok(u64::from_le_bytes(self.read_array::<8>(offset)?))
    }

    pub fn read_f64_le(&self, offset: usize) -> Result<f64, IoCodecError> {
        Ok(f64::from_le_bytes(self.read_array::<8>(offset)?))
    }

    pub const fn reader(&self) -> WireReader<'a> {
        WireReader::new(self.bytes)
    }
}
