use crate::mid::air::{
    AirPacket, Digest, Phase, SectionCodec, SectionKind, SectionPayload, SolvedPhase, encode_air,
    parse_directory, section_slice,
};
use arc_kernel::units::Dims;

use crate::back::solve::error::SolveError;
use crate::back::solve::system::{SolvedSystem, SolvedVar};

const SOLVED_VALS_SCHEMA_VER: u16 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct DecodedSolvedVals {
    pub linked_world_digest: Digest,
    pub max_residual: f64,
    pub vars: Vec<SolvedVar>,
}

fn push_u32_len(out: &mut Vec<u8>, len: usize, label: &str) -> Result<(), SolveError> {
    let n = u32::try_from(len).map_err(|err| SolveError::Codec(format!("{label} overflow: {err}")))?;
    out.extend_from_slice(&n.to_le_bytes());
    Ok(())
}

fn encode_strings(vars: &[&SolvedVar]) -> Result<Vec<u8>, SolveError> {
    let mut out = Vec::new();
    push_u32_len(&mut out, vars.len(), "string count")?;
    for var in vars {
        let bytes = var.name.as_bytes();
        push_u32_len(&mut out, bytes.len(), "string length")?;
        out.extend_from_slice(bytes);
    }
    Ok(out)
}

fn encode_solved_vals(
    linked_world_digest: Digest,
    max_residual: f64,
    vars: &[&SolvedVar],
) -> Result<Vec<u8>, SolveError> {
    let mut out = Vec::with_capacity(44_usize.saturating_add(vars.len().saturating_mul(64)));
    out.extend_from_slice(linked_world_digest.as_bytes());
    let canonical_res = if max_residual == 0.0 {
        0.0
    } else {
        max_residual
    };
    out.extend_from_slice(&canonical_res.to_le_bytes());
    push_u32_len(&mut out, vars.len(), "solved variable count")?;
    for var in vars {
        let name_bytes = var.name.as_bytes();
        push_u32_len(&mut out, name_bytes.len(), "variable name length")?;
        out.extend_from_slice(name_bytes);
        let air_dims = crate::mid::air::Dims(var.dims.0);
        out.extend_from_slice(&air_dims.to_le_bytes());
        let canonical_val = if var.value == 0.0 { 0.0 } else { var.value };
        out.extend_from_slice(&canonical_val.to_le_bytes());
        out.extend_from_slice(&var.lo.to_le_bytes());
        out.extend_from_slice(&var.hi.to_le_bytes());
    }
    Ok(out)
}

pub fn emit_solved_air(
    linked_world_digest: Digest,
    solved: &SolvedSystem,
) -> Result<AirPacket<SolvedPhase>, SolveError> {
    let mut ordered: Vec<&SolvedVar> = solved.vars.iter().collect();
    ordered.sort_by(|a, b| a.name.cmp(&b.name));

    let strings_data = encode_strings(&ordered)?;
    let solved_data = encode_solved_vals(linked_world_digest, solved.max_residual, &ordered)?;

    let sections = vec![
        SectionPayload {
            kind: SectionKind::Strings,
            schema_ver: 1,
            codec: SectionCodec::Raw,
            data: strings_data,
        },
        SectionPayload {
            kind: SectionKind::SolvedVals,
            schema_ver: SOLVED_VALS_SCHEMA_VER,
            codec: SectionCodec::Raw,
            data: solved_data,
        },
    ];

    let bytes = encode_air(Phase::Solved, 0, sections)?;
    Ok(AirPacket::<SolvedPhase>::from_bytes(bytes)?)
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
        let air_dims = crate::mid::air::Dims::from_le_bytes(cur.take_array()?);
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
