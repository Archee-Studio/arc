use crate::air::{
    AirPacket, Digest, SectionKind, SolvedPhase, parse_directory, section_slice,
};
use arc_kernel::units::Dims;

use crate::solve::error::SolveError;

#[derive(Clone, Debug, PartialEq)]
pub struct SolvedVar {
    pub name: String,
    pub dims: Dims,
    pub value: f64,
    pub lo: f64,
    pub hi: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedSolvedVals {
    pub linked_world_digest: Digest,
    pub max_residual: f64,
    pub vars: Vec<SolvedVar>,
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], SolveError> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| SolveError::Codec("cursor overflow".to_owned()))?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| SolveError::Codec(format!("truncated solved section: need {end}")))?;
        self.pos = end;
        Ok(slice)
    }

    fn take_array<const N: usize>(&mut self) -> Result<[u8; N], SolveError> {
        self.take(N)?
            .try_into()
            .map_err(|err| SolveError::Codec(format!("expected {N} bytes: {err}")))
    }

    fn u32(&mut self) -> Result<u32, SolveError> {
        Ok(u32::from_le_bytes(self.take_array()?))
    }

    fn f64(&mut self) -> Result<f64, SolveError> {
        Ok(f64::from_le_bytes(self.take_array()?))
    }
}

pub fn decode_solved_vals(packet: &AirPacket<SolvedPhase>) -> Result<DecodedSolvedVals, SolveError> {
    let entries = parse_directory(&packet.bytes, &packet.header)?;
    let entry = entries
        .iter()
        .find(|e| e.kind == SectionKind::SolvedVals)
        .ok_or_else(|| SolveError::Codec("missing 0x20 SOLVED_VALS section".to_owned()))?;
    let data = section_slice(&packet.bytes, entry)?;
    let mut cur = Cursor::new(data);
    let linked_world_digest = Digest(cur.take_array()?);
    let max_residual = cur.f64()?;
    let var_count = usize::try_from(cur.u32()?)
        .map_err(|err| SolveError::Codec(format!("var count overflow: {err}")))?;
    let remaining = data.len().saturating_sub(cur.pos);
    let mut vars = Vec::with_capacity(var_count.min(remaining / 32));
    for _ in 0..var_count {
        let name_len = usize::try_from(cur.u32()?)
            .map_err(|err| SolveError::Codec(format!("name length overflow: {err}")))?;
        let name_raw = cur.take(name_len)?;
        let name = std::str::from_utf8(name_raw)
            .map_err(|err| SolveError::Codec(format!("invalid UTF-8 in solved name: {err}")))?
            .to_owned();
        let air_dims = crate::air::Dims::from_le_bytes(cur.take_array()?);
        let value = cur.f64()?;
        let lo = cur.f64()?;
        let hi = cur.f64()?;
        vars.push(SolvedVar {
            name,
            dims: Dims(air_dims.0),
            value,
            lo,
            hi,
        });
    }
    Ok(DecodedSolvedVals {
        linked_world_digest,
        max_residual,
        vars,
    })
}
