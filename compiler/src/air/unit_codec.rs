use crate::air::container::{HotSections, encode_air, read_hot_sections};
use crate::air::header::{
    AirError, AirPacket, FLAG_HAS_PROOFS, FLAG_HAS_SPANS, SectionCodec, SectionKind,
    SectionPayload,
};
use crate::air::types::{
    BodyInstance, DepSeal, Digest, EffectNeed, EffectProvide, ExportedSymbol, GrantSet,
    PackageInterface, Phase, PortDirection, PortDomain, PortSignature, SemVer, SymbolKind,
    UnitPhase,
};
use crate::air::wire::{
    Cursor, StringPool, decode_strings, get_string, push_len, push_opt_digest, push_opt_envelope,
    push_opt_interval,
};

const HOT_SCHEMA_VER: u16 = 1;

pub fn encode_body_instances(instances: &[BodyInstance]) -> Result<Vec<u8>, AirError> {
    let mut sorted = instances.to_vec();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let mut out = Vec::new();
    push_len(&mut out, sorted.len())?;
    for inst in &sorted {
        let name = inst.name.as_bytes();
        push_len(&mut out, name.len())?;
        out.extend_from_slice(name);
        out.extend_from_slice(inst.body_digest.as_bytes());
        for m in inst.transform {
            out.extend_from_slice(&m.to_le_bytes());
        }
    }
    Ok(out)
}

pub fn decode_body_instances(bytes: &[u8]) -> Result<Vec<BodyInstance>, AirError> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let mut cur = Cursor::new(bytes);
    let count = usize::try_from(cur.u32()?)
        .map_err(|err| AirError::Codec(format!("body count overflow: {err}")))?;
    let mut out = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let len = usize::try_from(cur.u32()?)
            .map_err(|err| AirError::Codec(format!("body name length overflow: {err}")))?;
        let raw = cur.take(len)?;
        let name = std::str::from_utf8(raw)
            .map_err(|err| AirError::Codec(format!("invalid utf8 in body name: {err}")))?
            .to_owned();
        let body_digest = cur.digest()?;
        let mut transform = [0.0_f64; 16];
        for slot in &mut transform {
            *slot = cur.f64()?;
        }
        out.push(BodyInstance {
            name,
            body_digest,
            transform,
        });
    }
    Ok(out)
}

pub fn encode_unit(
    interface: &PackageInterface,
    extra_sections: Vec<SectionPayload>,
) -> Result<AirPacket<UnitPhase>, AirError> {
    let mut pool = StringPool::new();
    let pkg_id = pool.intern(&interface.package)?;

    let mut exports = interface.exports.clone();
    exports.sort_by(|a, b| a.name.cmp(&b.name));
    let mut ports = interface.ports.clone();
    ports.sort_by(|a, b| a.name.cmp(&b.name));
    let mut dep_seals = interface.dep_seals.clone();
    dep_seals.sort_by(|a, b| a.package.cmp(&b.package));
    let mut needs = interface.needs.clone();
    needs.sort_by(|a, b| (&a.service, &a.constraint).cmp(&(&b.service, &b.constraint)));
    let mut provides = interface.provides.clone();
    provides.sort_by(|a, b| (&a.service, &a.layer, a.digest).cmp(&(&b.service, &b.layer, b.digest)));

    let mut types_buf = Vec::new();
    push_len(&mut types_buf, ports.len())?;
    for port in &ports {
        types_buf.push(port.domain.as_u8());
        types_buf.push(port.direction.as_u8());
        types_buf.extend_from_slice(&port.effort_dims.to_le_bytes());
        types_buf.extend_from_slice(&port.flow_dims.to_le_bytes());
        push_opt_interval(&mut types_buf, port.tolerance);
    }

    let mut iface_buf = Vec::new();
    iface_buf.extend_from_slice(&pkg_id.to_le_bytes());
    iface_buf.extend_from_slice(&interface.version.major.to_le_bytes());
    iface_buf.extend_from_slice(&interface.version.minor.to_le_bytes());
    iface_buf.extend_from_slice(&interface.version.patch.to_le_bytes());
    iface_buf.push(u8::from(interface.is_standard_truth));

    push_len(&mut iface_buf, exports.len())?;
    for sym in &exports {
        iface_buf.extend_from_slice(&pool.intern(&sym.name)?.to_le_bytes());
        iface_buf.push(sym.kind.as_u8());
        iface_buf.extend_from_slice(&sym.dims.to_le_bytes());
        push_opt_interval(&mut iface_buf, sym.tolerance);
        push_opt_envelope(&mut iface_buf, sym.envelope_mm);
    }

    push_len(&mut iface_buf, ports.len())?;
    for (type_idx, port) in ports.iter().enumerate() {
        let tid = u32::try_from(type_idx)
            .map_err(|err| AirError::Codec(format!("port index overflow: {err}")))?;
        iface_buf.extend_from_slice(&pool.intern(&port.name)?.to_le_bytes());
        iface_buf.extend_from_slice(&tid.to_le_bytes());
        iface_buf.push(u8::from(port.required));
        iface_buf.extend_from_slice(&port.topo_id.to_le_bytes());
    }

    push_len(&mut iface_buf, dep_seals.len())?;
    for dep in &dep_seals {
        iface_buf.extend_from_slice(&pool.intern(&dep.package)?.to_le_bytes());
        iface_buf.extend_from_slice(&dep.min_version.major.to_le_bytes());
        iface_buf.extend_from_slice(&dep.min_version.minor.to_le_bytes());
        iface_buf.extend_from_slice(&dep.min_version.patch.to_le_bytes());
        push_opt_digest(&mut iface_buf, dep.expected_seal);
    }

    let mut eff_buf = Vec::new();
    eff_buf.extend_from_slice(&interface.grants.0.to_le_bytes());
    push_len(&mut eff_buf, needs.len())?;
    for need in &needs {
        eff_buf.extend_from_slice(&pool.intern(&need.service)?.to_le_bytes());
        match &need.constraint {
            None => eff_buf.push(0),
            Some(c) => {
                eff_buf.push(1);
                eff_buf.extend_from_slice(&pool.intern(c)?.to_le_bytes());
            }
        }
    }
    push_len(&mut eff_buf, provides.len())?;
    for prov in &provides {
        eff_buf.extend_from_slice(&pool.intern(&prov.service)?.to_le_bytes());
        eff_buf.extend_from_slice(&pool.intern(&prov.layer)?.to_le_bytes());
        eff_buf.extend_from_slice(prov.digest.as_bytes());
    }

    let has_spans = extra_sections.iter().any(|s| s.kind == SectionKind::Spans);
    let has_proofs = extra_sections.iter().any(|s| s.kind == SectionKind::Proofs);
    let has_geom = extra_sections.iter().any(|s| s.kind == SectionKind::GeomOps);
    let flags = (if has_spans { FLAG_HAS_SPANS } else { 0 })
        | (if has_proofs { FLAG_HAS_PROOFS } else { 0 });

    let mut sections = vec![
        SectionPayload {
            kind: SectionKind::Strings,
            schema_ver: HOT_SCHEMA_VER,
            codec: SectionCodec::Raw,
            data: pool.encode()?,
        },
        SectionPayload {
            kind: SectionKind::Types,
            schema_ver: HOT_SCHEMA_VER,
            codec: SectionCodec::Raw,
            data: types_buf,
        },
        SectionPayload {
            kind: SectionKind::Interface,
            schema_ver: HOT_SCHEMA_VER,
            codec: SectionCodec::Raw,
            data: iface_buf,
        },
        SectionPayload {
            kind: SectionKind::EffectsGrants,
            schema_ver: HOT_SCHEMA_VER,
            codec: SectionCodec::Raw,
            data: eff_buf,
        },
    ];
    if !has_geom && !interface.body_instances.is_empty() {
        sections.push(SectionPayload {
            kind: SectionKind::GeomOps,
            schema_ver: HOT_SCHEMA_VER,
            codec: SectionCodec::Raw,
            data: encode_body_instances(&interface.body_instances)?,
        });
    }
    sections.extend(extra_sections);
    let bytes = encode_air(Phase::Unit, flags, sections)?;
    AirPacket::<UnitPhase>::from_bytes(bytes)
}

#[derive(Clone, Debug)]
pub struct DecodedHotUnit {
    pub seal_id: Digest,
    pub body_id: Digest,
    pub file_digest: Digest,
    pub interface: PackageInterface,
    pub hot_bytes_read: usize,
}

pub fn decode_unit_hot(bytes: &[u8]) -> Result<DecodedHotUnit, AirError> {
    let hot: HotSections<'_> = read_hot_sections(bytes)?;
    if hot.header.phase != Phase::Unit {
        return Err(AirError::PhaseMismatch {
            expected: Phase::Unit,
            actual: hot.header.phase,
        });
    }
    let pool = decode_strings(hot.strings)?;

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
    let package = get_string(&pool, icur.u32()?)?;
    let version = SemVer::new(icur.u32()?, icur.u32()?, icur.u32()?);
    let is_standard_truth = icur.u8()? != 0;

    let export_count = usize::try_from(icur.u32()?)
        .map_err(|err| AirError::Codec(format!("export count overflow: {err}")))?;
    let mut exports = Vec::with_capacity(export_count.min(1024));
    for _ in 0..export_count {
        let name = get_string(&pool, icur.u32()?)?;
        let kind_raw = icur.u8()?;
        let kind = SymbolKind::from_u8(kind_raw)
            .ok_or_else(|| AirError::Codec(format!("invalid symbol kind {kind_raw}")))?;
        exports.push(ExportedSymbol {
            name,
            kind,
            dims: icur.dims()?,
            tolerance: icur.opt_interval()?,
            envelope_mm: icur.opt_envelope()?,
        });
    }

    let port_count = usize::try_from(icur.u32()?)
        .map_err(|err| AirError::Codec(format!("port count overflow: {err}")))?;
    let mut ports = Vec::with_capacity(port_count.min(1024));
    for _ in 0..port_count {
        let name = get_string(&pool, icur.u32()?)?;
        let type_idx = usize::try_from(icur.u32()?)
            .map_err(|err| AirError::Codec(format!("port type index overflow: {err}")))?;
        let &(domain, direction, effort_dims, flow_dims, tolerance) = port_types
            .get(type_idx)
            .ok_or_else(|| AirError::Codec(format!("port type index {type_idx} out of bounds")))?;
        ports.push(PortSignature {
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
        dep_seals.push(DepSeal {
            package: get_string(&pool, icur.u32()?)?,
            min_version: SemVer::new(icur.u32()?, icur.u32()?, icur.u32()?),
            expected_seal: icur.opt_digest()?,
        });
    }

    let body_instances = match hot.geom_ops {
        Some(raw) => decode_body_instances(raw)?,
        None => Vec::new(),
    };

    let mut ecur = Cursor::new(hot.effects_grants);
    let grants = GrantSet(ecur.u32()?);
    let need_count = usize::try_from(ecur.u32()?)
        .map_err(|err| AirError::Codec(format!("need count overflow: {err}")))?;
    let mut needs = Vec::with_capacity(need_count.min(1024));
    for _ in 0..need_count {
        let service = get_string(&pool, ecur.u32()?)?;
        let constraint = match ecur.u8()? {
            0 => None,
            1 => Some(get_string(&pool, ecur.u32()?)?),
            tag => return Err(AirError::Codec(format!("invalid constraint tag {tag}"))),
        };
        needs.push(EffectNeed {
            service,
            constraint,
        });
    }
    let provide_count = usize::try_from(ecur.u32()?)
        .map_err(|err| AirError::Codec(format!("provide count overflow: {err}")))?;
    let mut provides = Vec::with_capacity(provide_count.min(1024));
    for _ in 0..provide_count {
        provides.push(EffectProvide {
            service: get_string(&pool, ecur.u32()?)?,
            layer: get_string(&pool, ecur.u32()?)?,
            digest: ecur.digest()?,
        });
    }

    Ok(DecodedHotUnit {
        seal_id: hot.header.seal_id,
        body_id: hot.header.body_id,
        file_digest: hot.header.file_digest,
        interface: PackageInterface {
            package,
            version,
            is_standard_truth,
            exports,
            ports,
            dep_seals,
            needs,
            provides,
            grants,
            body_instances,
        },
        hot_bytes_read: hot.hot_bytes_read,
    })
}
