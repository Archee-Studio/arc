use crate::air::{AirError, Digest, HotUnitView};

use crate::link::model::{ConservationNet, FoldedBody, ResolvedLayer};

fn push_u32_len(out: &mut Vec<u8>, len: usize, label: &str) -> Result<(), AirError> {
    let n = u32::try_from(len).map_err(|err| AirError::Codec(format!("{label} overflow: {err}")))?;
    out.extend_from_slice(&n.to_le_bytes());
    Ok(())
}

fn hash_len(hasher: &mut blake3::Hasher, len: usize) {
    let n = u64::try_from(len).unwrap_or(u64::MAX);
    hasher.update(&n.to_le_bytes());
}

fn hash_str(hasher: &mut blake3::Hasher, text: &str) {
    let bytes = text.as_bytes();
    hash_len(hasher, bytes.len());
    hasher.update(bytes);
}

pub(crate) fn compute_world_digest(
    ordered_units: &[HotUnitView<'_>],
    resolved_layers: &[ResolvedLayer],
    conservation_nets: &[ConservationNet],
    machine: Option<&[u8]>,
) -> Digest {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"arc.link.world.0.1.0");
    hash_len(&mut hasher, ordered_units.len());
    for unit in ordered_units {
        hash_str(&mut hasher, unit.package);
        hasher.update(unit.seal_id.as_bytes());
        hasher.update(unit.body_id.as_bytes());
    }
    hash_len(&mut hasher, resolved_layers.len());
    for layer in resolved_layers {
        hash_str(&mut hasher, &layer.service);
        hash_str(&mut hasher, &layer.layer);
        hasher.update(layer.digest.as_bytes());
    }
    hash_len(&mut hasher, conservation_nets.len());
    for net in conservation_nets {
        hasher.update(&net.net_id.to_le_bytes());
        hasher.update(&[net.domain.as_u8()]);
        hasher.update(&net.effort_dims.to_le_bytes());
        hasher.update(&net.flow_dims.to_le_bytes());
        hash_len(&mut hasher, net.endpoints.len());
        for ep in &net.endpoints {
            hash_str(&mut hasher, &ep.package);
            hash_str(&mut hasher, &ep.port);
            hasher.update(&ep.topo_id.to_le_bytes());
        }
    }
    if let Some(machine) = machine {
        hash_len(&mut hasher, machine.len());
        hasher.update(machine);
    }
    Digest::from_hash(hasher.finalize())
}

pub(crate) fn encode_port_nets(nets: &[ConservationNet]) -> Result<Vec<u8>, AirError> {
    let mut out = Vec::with_capacity(nets.len().saturating_mul(64).saturating_add(4));
    push_u32_len(&mut out, nets.len(), "net count")?;
    for net in nets {
        out.extend_from_slice(&net.net_id.to_le_bytes());
        out.push(net.domain.as_u8());
        out.extend_from_slice(&net.effort_dims.to_le_bytes());
        out.extend_from_slice(&net.flow_dims.to_le_bytes());
        push_u32_len(&mut out, net.endpoints.len(), "endpoint count")?;
        for ep in &net.endpoints {
            let pkg_bytes = ep.package.as_bytes();
            let port_bytes = ep.port.as_bytes();
            push_u32_len(&mut out, pkg_bytes.len(), "package name")?;
            out.extend_from_slice(pkg_bytes);
            push_u32_len(&mut out, port_bytes.len(), "port name")?;
            out.extend_from_slice(port_bytes);
            out.extend_from_slice(&ep.topo_id.to_le_bytes());
        }
    }
    Ok(out)
}

pub(crate) fn encode_linked_summary(
    units: &[HotUnitView<'_>],
    resolved_layers: &[ResolvedLayer],
    folded_bodies: &[FoldedBody],
    world_digest: Digest,
) -> Result<Vec<u8>, AirError> {
    let cap = 48
        + units.len().saturating_mul(84)
        + resolved_layers.len().saturating_mul(32)
        + folded_bodies.len().saturating_mul(36);
    let mut out = Vec::with_capacity(cap);
    out.extend_from_slice(world_digest.as_bytes());
    push_u32_len(&mut out, units.len(), "package count")?;
    for unit in units {
        let name = unit.package.as_bytes();
        push_u32_len(&mut out, name.len(), "package name")?;
        out.extend_from_slice(name);
        out.extend_from_slice(unit.seal_id.as_bytes());
        out.extend_from_slice(unit.body_id.as_bytes());
    }
    push_u32_len(&mut out, resolved_layers.len(), "layer count")?;
    for layer in resolved_layers {
        out.extend_from_slice(layer.digest.as_bytes());
    }
    push_u32_len(&mut out, folded_bodies.len(), "folded body count")?;
    for body in folded_bodies {
        out.extend_from_slice(body.body_digest.as_bytes());
        push_u32_len(&mut out, body.instances.len(), "instance count")?;
    }
    Ok(out)
}
