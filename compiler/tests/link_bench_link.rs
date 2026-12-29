use std::collections::BTreeMap;
use std::time::Instant;

use arc_compiler::air::{
    BodyInstance, Connection, Digest, Dims, EffectNeed, EffectProvide, GrantSet, PackageInterface,
    PortDirection, PortDomain, PortSignature, SectionCodec, SectionKind, SectionPayload, SemVer,
    encode_unit,
};
use arc_compiler::link::{WorkspacePolicy, link_units};

fn digest_of(label: &[u8]) -> Digest {
    Digest::from_hash(blake3::hash(label))
}

fn identity_xform(tx: f64, ty: f64, tz: f64) -> [f64; 16] {
    [
        1.0, 0.0, 0.0, tx, 0.0, 1.0, 0.0, ty, 0.0, 0.0, 1.0, tz, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn check(cond: bool, msg: &str) -> Result<(), Box<dyn std::error::Error>> {
    if cond { Ok(()) } else { Err(msg.into()) }
}

#[test]
fn link_256_packages_4096_ports() -> Result<(), Box<dyn std::error::Error>> {
    let pkg_count: usize = 256;
    let ports_per_pkg: usize = 16;
    let shared_bolt = digest_of(b"iso4014-m10-ti6al4v");

    let mut packets = Vec::with_capacity(pkg_count);
    let mut connections = Vec::with_capacity(pkg_count * (ports_per_pkg / 2));

    for idx in 0..pkg_count {
        let mut ports = Vec::with_capacity(ports_per_pkg);
        for p in 0..ports_per_pkg {
            let is_out = p % 2 == 0;
            ports.push(PortSignature {
                name: format!("port_{p:02}"),
                domain: if p < 8 {
                    PortDomain::Mechanical
                } else {
                    PortDomain::Electrical
                },
                direction: if is_out {
                    PortDirection::Out
                } else {
                    PortDirection::In
                },
                effort_dims: if p < 8 { Dims::TORQUE } else { Dims::VOLTAGE },
                flow_dims: if p < 8 {
                    Dims::ANGULAR_VELOCITY
                } else {
                    Dims::CURRENT
                },
                tolerance: None,
                required: true,
                topo_id: u64::try_from(idx * 100 + p).unwrap_or(0),
            });
        }
        let iface = PackageInterface {
            package: format!("actuator_module_{idx:03}"),
            version: SemVer::new(1, 0, 0),
            is_standard_truth: false,
            exports: Vec::new(),
            ports,
            dep_seals: Vec::new(),
            needs: vec![EffectNeed {
                service: "env.Ambient".to_owned(),
                constraint: None,
            }],
            provides: Vec::new(),
            grants: GrantSet::NONE,
            body_instances: vec![
                BodyInstance {
                    name: "housing_bolt_a".to_owned(),
                    body_digest: shared_bolt,
                    transform: identity_xform(10.0, 0.0, 0.0),
                },
                BodyInstance {
                    name: "housing_bolt_b".to_owned(),
                    body_digest: shared_bolt,
                    transform: identity_xform(-10.0, 0.0, 0.0),
                },
            ],
        };
        let pkt = encode_unit(
            &iface,
            vec![SectionPayload {
                kind: SectionKind::MeshBlob,
                schema_ver: 1,
                codec: SectionCodec::Raw,
                data: vec![0x55_u8; 8192],
            }],
        )?;
        packets.push(pkt);

        let next = (idx + 1) % pkg_count;
        for p in (0..ports_per_pkg).step_by(2) {
            connections.push(Connection {
                from_pkg: format!("actuator_module_{idx:03}"),
                from_port: format!("port_{p:02}"),
                to_pkg: format!("actuator_module_{next:03}"),
                to_port: format!("port_{:02}", p + 1),
            });
        }
    }

    let policy = WorkspacePolicy {
        approved_grants: BTreeMap::new(),
        workspace_provides: vec![EffectProvide {
            service: "env.Ambient".to_owned(),
            layer: "env.EarthSeaLevel".to_owned(),
            digest: digest_of(b"layer:env.EarthSeaLevel:0.1.0"),
        }],
        connections,
    };

    let slices: Vec<&[u8]> = packets.iter().map(|p| p.bytes.as_slice()).collect();
    let runs: u32 = 20;
    let start = Instant::now();
    let mut last_metrics = None;
    for _ in 0..runs {
        let linked = link_units(&slices, &policy)?;
        last_metrics = Some(linked.metrics);
    }
    let avg_us = start.elapsed().as_micros() / u128::from(runs);
    let Some(metrics) = last_metrics else {
        return Err("missing benchmark metrics".into());
    };
    check(metrics.packages == 256, "expected 256 packages")?;
    check(metrics.total_ports == 4096, "expected 4096 ports")?;
    check(metrics.unique_folded_bodies == 1, "expected 1 folded body")?;
    check(
        metrics.folded_duplicates == 511,
        "expected 511 folded duplicates",
    )?;
    check(
        metrics.hot_bytes_read * 4 < metrics.total_input_bytes,
        "hot_bytes_read must be under 25% of total input",
    )?;
    eprintln!(
        "rust_link_bench: 256 pkgs, 4096 ports, avg={} us, hot={} B / total={} B",
        avg_us, metrics.hot_bytes_read, metrics.total_input_bytes
    );
    Ok(())
}
