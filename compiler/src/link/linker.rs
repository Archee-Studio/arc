use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use crate::air::{
    AirPacket, Digest, EffectProvide, GrantSet, HotUnitView, LinkedPhase, Phase, SectionCodec,
    SectionKind, SectionPayload, decode_unit_hot_view, encode_air,
};

use crate::link::encode::{compute_world_digest, encode_linked_summary, encode_port_nets};
use crate::link::error::LinkError;
use crate::link::model::{FoldedBody, FoldedInstance, LinkMetrics, LinkedOutput, ResolvedLayer};
use crate::link::ports::{build_conservation_nets, find_pkg_idx};
use crate::link::WorkspacePolicy;

fn verify_deps_and_grants(
    units: &[HotUnitView<'_>],
    policy: &WorkspacePolicy,
) -> Result<(), LinkError> {
    for unit in units {
        if unit.grants.has_unknown_bits() {
            return Err(LinkError::UnknownGrantBits {
                package: unit.package.to_owned(),
                bits: unit.grants.0 & !GrantSet::ALL_KNOWN,
            });
        }
        let approved = policy
            .approved_grants
            .get(unit.package)
            .copied()
            .unwrap_or(GrantSet::NONE);
        let missing = unit.grants.missing_from(approved);
        if !missing.is_empty() {
            return Err(LinkError::UnapprovedGrant {
                package: unit.package.to_owned(),
                missing: missing.0,
            });
        }

        for dep in &unit.dep_seals {
            let Some(target_idx) = find_pkg_idx(units, dep.package) else {
                return Err(LinkError::MissingDependency {
                    from: unit.package.to_owned(),
                    missing: dep.package.to_owned(),
                });
            };
            let Some(target) = units.get(target_idx) else {
                return Err(LinkError::MissingDependency {
                    from: unit.package.to_owned(),
                    missing: dep.package.to_owned(),
                });
            };
            if !target.version.compatible_with(dep.min_version) {
                return Err(LinkError::VersionConflict {
                    from: unit.package.to_owned(),
                    dep: dep.package.to_owned(),
                    required: dep.min_version,
                    found: target.version,
                });
            }
            if let Some(expected) = dep.expected_seal
                && target.seal_id != expected
            {
                return Err(LinkError::SealMismatch {
                    from: unit.package.to_owned(),
                    dep: dep.package.to_owned(),
                    expected,
                    actual: target.seal_id,
                });
            }
        }
    }
    Ok(())
}

fn resolve_layers<'a>(
    units: &[HotUnitView<'a>],
    workspace_provides: &'a [EffectProvide],
) -> Result<Vec<ResolvedLayer>, LinkError> {
    let mut providers: BTreeMap<&'a str, (&'a str, Digest, Option<&'a str>)> = BTreeMap::new();
    let mut register = |service: &'a str,
                        layer: &'a str,
                        digest: Digest,
                        source: Option<&'a str>|
     -> Result<(), LinkError> {
        match providers.entry(service) {
            Entry::Vacant(slot) => {
                slot.insert((layer, digest, source));
                Ok(())
            }
            Entry::Occupied(slot) => {
                let &(existing_layer, existing_digest, _) = slot.get();
                if existing_layer == layer && existing_digest == digest {
                    Ok(())
                } else {
                    Err(LinkError::AmbiguousEffectProvider {
                        service: service.to_owned(),
                        first: existing_layer.to_owned(),
                        second: layer.to_owned(),
                    })
                }
            }
        }
    };

    for prov in workspace_provides {
        register(&prov.service, &prov.layer, prov.digest, None)?;
    }
    for unit in units {
        for prov in &unit.provides {
            register(prov.service, prov.layer, prov.digest, Some(unit.package))?;
        }
    }

    let mut used_services: BTreeSet<&'a str> = BTreeSet::new();
    for unit in units {
        for need in &unit.needs {
            if !providers.contains_key(need.service) {
                return Err(LinkError::MissingEffectProvider {
                    package: unit.package.to_owned(),
                    service: need.service.to_owned(),
                });
            }
            used_services.insert(need.service);
        }
    }

    Ok(used_services
        .into_iter()
        .filter_map(|svc| {
            providers.get(svc).map(|&(layer, digest, source)| ResolvedLayer {
                service: svc.to_owned(),
                layer: layer.to_owned(),
                digest,
                source_package: source.map(str::to_owned),
            })
        })
        .collect())
}

fn fold_bodies(units: &[HotUnitView<'_>]) -> (Vec<FoldedBody>, usize) {
    let mut icf_map: BTreeMap<Digest, Vec<FoldedInstance>> = BTreeMap::new();
    let mut total: usize = 0;
    for unit in units {
        for inst in &unit.body_instances {
            total = total.saturating_add(1);
            icf_map
                .entry(inst.body_digest)
                .or_default()
                .push(FoldedInstance {
                    package: unit.package.to_owned(),
                    name: inst.name.to_owned(),
                    transform: inst.transform,
                });
        }
    }
    let folded = icf_map
        .into_iter()
        .map(|(body_digest, instances)| FoldedBody {
            body_digest,
            instances,
        })
        .collect();
    (folded, total)
}

pub fn link_units(
    unit_buffers: &[&[u8]],
    policy: &WorkspacePolicy,
) -> Result<LinkedOutput, LinkError> {
    link_machine(unit_buffers, policy, None)
}

pub fn link_machine(
    unit_buffers: &[&[u8]],
    policy: &WorkspacePolicy,
    machine: Option<Vec<u8>>,
) -> Result<LinkedOutput, LinkError> {
    if unit_buffers.is_empty() {
        return Err(LinkError::EmptyWorkspace);
    }

    let mut total_input_bytes: usize = 0;
    let mut hot_bytes_read: usize = 0;
    let mut units: Vec<HotUnitView<'_>> = Vec::with_capacity(unit_buffers.len());

    for &buf in unit_buffers {
        total_input_bytes = total_input_bytes.saturating_add(buf.len());
        let decoded = decode_unit_hot_view(buf)?;
        hot_bytes_read = hot_bytes_read.saturating_add(decoded.hot_bytes_read);
        units.push(decoded);
    }

    units.sort_unstable_by(|a, b| a.package.cmp(b.package));
    for pair in units.windows(2) {
        if let [a, b] = pair
            && a.package == b.package
        {
            return Err(LinkError::DuplicatePackage(a.package.to_owned()));
        }
    }

    verify_deps_and_grants(&units, policy)?;
    let resolved_layers = resolve_layers(&units, &policy.workspace_provides)?;
    let (conservation_nets, total_ports) = build_conservation_nets(&units, &policy.connections)?;
    let (folded_bodies, total_body_instances) = fold_bodies(&units);
    let unique_folded_bodies = folded_bodies.len();
    let folded_duplicates = total_body_instances.saturating_sub(unique_folded_bodies);

    let world_digest = compute_world_digest(
        &units,
        &resolved_layers,
        &conservation_nets,
        machine.as_deref(),
    );

    let summary_bytes =
        encode_linked_summary(&units, &resolved_layers, &folded_bodies, world_digest)?;
    let port_nets_bytes = encode_port_nets(&conservation_nets)?;
    let mut sections = vec![
        SectionPayload {
            kind: SectionKind::Interface,
            schema_ver: 1,
            codec: SectionCodec::Raw,
            data: summary_bytes,
        },
        SectionPayload {
            kind: SectionKind::PortNets,
            schema_ver: 1,
            codec: SectionCodec::Raw,
            data: port_nets_bytes,
        },
    ];
    sections.extend(machine.map(|data| SectionPayload {
        kind: SectionKind::Machine,
        schema_ver: 1,
        codec: SectionCodec::Raw,
        data,
    }));
    let linked_bytes = encode_air(Phase::Linked, 0, sections)?;
    let packet = AirPacket::<LinkedPhase>::from_bytes(linked_bytes)?;

    let metrics = LinkMetrics {
        packages: units.len(),
        hot_bytes_read,
        total_input_bytes,
        total_ports,
        conservation_nets: conservation_nets.len(),
        total_body_instances,
        unique_folded_bodies,
        folded_duplicates,
    };

    Ok(LinkedOutput {
        world_digest,
        packet,
        conservation_nets,
        resolved_layers,
        folded_bodies,
        metrics,
    })
}
