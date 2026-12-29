use crate::mid::air::container::{HotSections, read_hot_sections};
use crate::mid::air::Dims;
use crate::mid::air::header::AirError;
use crate::mid::air::types::{
    Digest, GrantSet, Interval, Phase, PortDirection, PortDomain, SemVer,
};
use crate::mid::air::wire::Cursor;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortView<'a> {
    pub name: &'a str,
    pub domain: PortDomain,
    pub direction: PortDirection,
    pub effort_dims: Dims,
    pub flow_dims: Dims,
    pub tolerance: Option<Interval>,
    pub required: bool,
    pub topo_id: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DepSealView<'a> {
    pub package: &'a str,
    pub min_version: SemVer,
    pub expected_seal: Option<Digest>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectNeedView<'a> {
    pub service: &'a str,
    pub constraint: Option<&'a str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectProvideView<'a> {
    pub service: &'a str,
    pub layer: &'a str,
    pub digest: Digest,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyInstanceView<'a> {
    pub name: &'a str,
    pub body_digest: Digest,
    pub transform: [f64; 16],
}

#[derive(Clone, Debug)]
pub struct HotUnitView<'a> {
    pub package: &'a str,
    pub version: SemVer,
    pub is_standard_truth: bool,
    pub seal_id: Digest,
    pub body_id: Digest,
    pub file_digest: Digest,
    pub grants: GrantSet,
    pub ports: Vec<PortView<'a>>,
    pub dep_seals: Vec<DepSealView<'a>>,
    pub needs: Vec<EffectNeedView<'a>>,
    pub provides: Vec<EffectProvideView<'a>>,
    pub body_instances: Vec<BodyInstanceView<'a>>,
    pub hot_bytes_read: usize,
}

fn decode_str_slices(bytes: &[u8]) -> Result<Vec<&str>, AirError> {
    let mut cur = Cursor::new(bytes);
    let count = usize::try_from(cur.u32()?)
        .map_err(|err| AirError::Codec(format!("string count overflow: {err}")))?;
    let mut out = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let len = usize::try_from(cur.u32()?)
            .map_err(|err| AirError::Codec(format!("string len overflow: {err}")))?;
        let raw = cur.take(len)?;
        let s = std::str::from_utf8(raw)
            .map_err(|err| AirError::Codec(format!("invalid utf8: {err}")))?;
        out.push(s);
    }
    Ok(out)
}

fn get_str<'a>(pool: &[&'a str], id: u32) -> Result<&'a str, AirError> {
    let idx =
        usize::try_from(id).map_err(|err| AirError::Codec(format!("string id overflow: {err}")))?;
    pool.get(idx)
        .copied()
        .ok_or_else(|| AirError::Codec(format!("string id {id} out of bounds")))
}

fn decode_body_views<'a>(bytes: &'a [u8]) -> Result<Vec<BodyInstanceView<'a>>, AirError> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let mut cur = Cursor::new(bytes);
    let count = usize::try_from(cur.u32()?)
        .map_err(|err| AirError::Codec(format!("body count overflow: {err}")))?;
    let mut out = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let len = usize::try_from(cur.u32()?)
            .map_err(|err| AirError::Codec(format!("body name len overflow: {err}")))?;
        let raw = cur.take(len)?;
        let name = std::str::from_utf8(raw)
            .map_err(|err| AirError::Codec(format!("invalid utf8 in body name: {err}")))?;
        let body_digest = cur.digest()?;
        let mut transform = [0.0_f64; 16];
        for slot in &mut transform {
            *slot = cur.f64()?;
        }
        out.push(BodyInstanceView {
            name,
            body_digest,
            transform,
        });
    }
    Ok(out)
}

fn skip_exports(cur: &mut Cursor<'_>) -> Result<(), AirError> {
    let export_count = usize::try_from(cur.u32()?)
        .map_err(|err| AirError::Codec(format!("export count overflow: {err}")))?;
    for _ in 0..export_count {
        let _ = cur.u32()?;
        let _ = cur.u8()?;
        let _ = cur.take(16)?;
        let _ = cur.opt_interval()?;
        let _ = cur.opt_envelope()?;
    }
    Ok(())
}

pub fn decode_unit_hot_view<'a>(bytes: &'a [u8]) -> Result<HotUnitView<'a>, AirError> {
    let hot: HotSections<'a> = read_hot_sections(bytes)?;
    if hot.header.phase != Phase::Unit {
        return Err(AirError::PhaseMismatch {
            expected: Phase::Unit,
            actual: hot.header.phase,
        });
    }
    let pool = decode_str_slices(hot.strings)?;

    let mut tcur = Cursor::new(hot.types);
    let port_type_count = usize::try_from(tcur.u32()?)
        .map_err(|err| AirError::Codec(format!("port type count overflow: {err}")))?;
    let mut port_types = Vec::with_capacity(port_type_count.min(1024));
    for _ in 0..port_type_count {
        let domain_raw = tcur.u8()?;
        let domain = PortDomain::from_u8(domain_raw)
            .ok_or_else(|| AirError::Codec(format!("invalid port domain {domain_raw}")))?;
        let dir_raw = tcur.u8()?;
        let direction = PortDirection::from_u8(dir_raw)
            .ok_or_else(|| AirError::Codec(format!("invalid port direction {dir_raw}")))?;
        port_types.push((domain, direction, tcur.dims()?, tcur.dims()?, tcur.opt_interval()?));
    }

    let mut icur = Cursor::new(hot.interface);
    let package = get_str(&pool, icur.u32()?)?;
    let version = SemVer::new(icur.u32()?, icur.u32()?, icur.u32()?);
    let is_standard_truth = icur.u8()? != 0;

    skip_exports(&mut icur)?;

    let port_count = usize::try_from(icur.u32()?)
        .map_err(|err| AirError::Codec(format!("port count overflow: {err}")))?;
    let mut ports = Vec::with_capacity(port_count.min(1024));
    for _ in 0..port_count {
        let name = get_str(&pool, icur.u32()?)?;
        let type_idx = usize::try_from(icur.u32()?)
            .map_err(|err| AirError::Codec(format!("port type index overflow: {err}")))?;
        let &(domain, direction, effort_dims, flow_dims, tolerance) = port_types
            .get(type_idx)
            .ok_or_else(|| AirError::Codec(format!("port type index {type_idx} out of bounds")))?;
        ports.push(PortView {
            name,
            domain,
            direction,
            effort_dims,
            flow_dims,
            tolerance,
            required: icur.u8()? != 0,
            topo_id: icur.u64()?,
        });
    }

    let dep_count = usize::try_from(icur.u32()?)
        .map_err(|err| AirError::Codec(format!("dep count overflow: {err}")))?;
    let mut dep_seals = Vec::with_capacity(dep_count.min(1024));
    for _ in 0..dep_count {
        dep_seals.push(DepSealView {
            package: get_str(&pool, icur.u32()?)?,
            min_version: SemVer::new(icur.u32()?, icur.u32()?, icur.u32()?),
            expected_seal: icur.opt_digest()?,
        });
    }

    let body_instances = match hot.geom_ops {
        Some(raw) => decode_body_views(raw)?,
        None => Vec::new(),
    };

    let mut ecur = Cursor::new(hot.effects_grants);
    let grants = GrantSet(ecur.u32()?);
    let need_count = usize::try_from(ecur.u32()?)
        .map_err(|err| AirError::Codec(format!("need count overflow: {err}")))?;
    let mut needs = Vec::with_capacity(need_count.min(1024));
    for _ in 0..need_count {
        let service = get_str(&pool, ecur.u32()?)?;
        let constraint = match ecur.u8()? {
            0 => None,
            1 => Some(get_str(&pool, ecur.u32()?)?),
            tag => return Err(AirError::Codec(format!("invalid constraint tag {tag}"))),
        };
        needs.push(EffectNeedView {
            service,
            constraint,
        });
    }
    let provide_count = usize::try_from(ecur.u32()?)
        .map_err(|err| AirError::Codec(format!("provide count overflow: {err}")))?;
    let mut provides = Vec::with_capacity(provide_count.min(1024));
    for _ in 0..provide_count {
        provides.push(EffectProvideView {
            service: get_str(&pool, ecur.u32()?)?,
            layer: get_str(&pool, ecur.u32()?)?,
            digest: ecur.digest()?,
        });
    }

    Ok(HotUnitView {
        package,
        version,
        is_standard_truth,
        seal_id: hot.header.seal_id,
        body_id: hot.header.body_id,
        file_digest: hot.header.file_digest,
        grants,
        ports,
        dep_seals,
        needs,
        provides,
        body_instances,
        hot_bytes_read: hot.hot_bytes_read,
    })
}
