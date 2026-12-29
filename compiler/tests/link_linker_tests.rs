mod link_common;
use link_common as common;

use arc_compiler::air::{
    BodyInstance, Connection, Dims, EffectNeed, EffectProvide, GrantSet, PackageInterface,
    PortDirection, PortDomain, PortSignature, SectionCodec, SectionKind, SectionPayload, SemVer,
    decode_unit_hot, encode_unit, verify_file_digest,
};
use arc_compiler::link::{
    ChangeKind, EcoImpact, LinkError, SubjectKind, WorkspacePolicy, diff_interfaces, link_units,
};

use common::{
    digest_of, flight_pcb_interface, identity_xform, injector_interface, standard_policy,
    turbopump_interface,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn check(cond: bool, msg: &str) -> TestResult {
    if cond {
        Ok(())
    } else {
        Err(msg.into())
    }
}

#[test]
fn link_coupled_turbopump_injector_and_flight_pcb() -> TestResult {
    let heavy_cold_mesh = vec![0xA5_u8; 256 * 1024];
    let pump_pkt = encode_unit(
        &turbopump_interface(48),
        vec![
            SectionPayload {
                kind: SectionKind::MeshBlob,
                schema_ver: 1,
                codec: SectionCodec::Raw,
                data: heavy_cold_mesh,
            },
            SectionPayload {
                kind: SectionKind::Spans,
                schema_ver: 1,
                codec: SectionCodec::Raw,
                data: b"turbopump.arcl:1..420".to_vec(),
            },
        ],
    )?;

    let inj_pkt = encode_unit(&injector_interface(Some(pump_pkt.header.seal_id)), Vec::new())?;
    let pcb_pkt = encode_unit(&flight_pcb_interface(64, GrantSet::NATIVE_FFI), Vec::new())?;

    verify_file_digest(&pump_pkt.bytes)?;

    let policy = standard_policy();
    let linked = link_units(&[&pump_pkt.bytes, &inj_pkt.bytes, &pcb_pkt.bytes], &policy)?;

    check(linked.metrics.packages == 3, "expected 3 packages")?;
    check(linked.metrics.conservation_nets == 3, "expected 3 nets")?;
    check(
        linked.metrics.total_body_instances == 49 + 1 + 64,
        "unexpected body instance count",
    )?;
    check(
        linked.metrics.unique_folded_bodies == 4,
        "expected 4 unique folded bodies",
    )?;
    check(
        linked.metrics.folded_duplicates == 110,
        "expected 110 folded duplicates",
    )?;
    check(
        linked.metrics.hot_bytes_read < 4 * 1024,
        "hot_bytes_read exceeded 4 KiB; must skip 256 KiB cold mesh",
    )?;
    check(
        linked.metrics.total_input_bytes > 256 * 1024,
        "expected >256 KiB total input",
    )?;

    let linked_reversed = link_units(&[&pcb_pkt.bytes, &inj_pkt.bytes, &pump_pkt.bytes], &policy)?;
    check(
        linked.world_digest == linked_reversed.world_digest,
        "world_digest must be input-order independent",
    )
}

#[test]
fn debug_spans_and_private_body_edits_preserve_seal_id() -> TestResult {
    let iface = turbopump_interface(12);
    let mut edited_iface = iface.clone();
    edited_iface.body_instances.push(BodyInstance {
        name: "internal_stiffener_rib".to_owned(),
        body_digest: digest_of(b"stiffener-rib-v2"),
        transform: identity_xform(0.0, 0.0, 40.0),
    });

    let a = encode_unit(
        &iface,
        vec![SectionPayload {
            kind: SectionKind::Spans,
            schema_ver: 1,
            codec: SectionCodec::Raw,
            data: b"line 1..40 display:mm".to_vec(),
        }],
    )?;
    let b = encode_unit(
        &iface,
        vec![SectionPayload {
            kind: SectionKind::Spans,
            schema_ver: 1,
            codec: SectionCodec::Raw,
            data: b"line 1..99 display:m comments:added".to_vec(),
        }],
    )?;
    let c = encode_unit(&edited_iface, Vec::new())?;

    check(a.header.seal_id == b.header.seal_id, "spans changed seal")?;
    check(a.header.body_id == b.header.body_id, "spans changed body")?;
    check(
        a.header.file_digest != b.header.file_digest,
        "file digest must cover spans",
    )?;
    check(
        a.header.seal_id == c.header.seal_id,
        "private body edit changed seal_id",
    )?;
    check(
        a.header.body_id != c.header.body_id,
        "private body edit must change body_id",
    )
}

#[test]
fn eco_classifies_major_port_break_and_minor_optional_addition() -> TestResult {
    let old = turbopump_interface(8);
    let mut minor_new = old.clone();
    minor_new.ports.push(PortSignature {
        name: "vibration_accel".to_owned(),
        domain: PortDomain::Signal,
        direction: PortDirection::Out,
        effort_dims: Dims::DIMENSIONLESS,
        flow_dims: Dims::DIMENSIONLESS,
        tolerance: None,
        required: false,
        topo_id: 0xAA01_0099,
    });
    let mut major_new = old.clone();
    if let Some(port) = major_new.ports.first_mut() {
        port.effort_dims = Dims::FORCE;
    }

    let old_pkt = encode_unit(&old, Vec::new())?;
    let minor_pkt = encode_unit(&minor_new, Vec::new())?;
    let major_pkt = encode_unit(&major_new, Vec::new())?;

    let old_hot = decode_unit_hot(&old_pkt.bytes)?;
    let minor_hot = decode_unit_hot(&minor_pkt.bytes)?;
    let major_hot = decode_unit_hot(&major_pkt.bytes)?;

    let minor_rep = diff_interfaces(
        &old_hot.interface,
        &minor_hot.interface,
        old_hot.seal_id,
        minor_hot.seal_id,
    );
    check(minor_rep.impact == EcoImpact::Minor, "expected Minor ECO")?;

    let major_rep = diff_interfaces(
        &old_hot.interface,
        &major_hot.interface,
        old_hot.seal_id,
        major_hot.seal_id,
    );
    check(major_rep.impact == EcoImpact::Major, "expected Major ECO")
}

#[test]
fn rejects_si8_dimension_mismatch_unapproved_grant_and_ambiguous_provider() -> TestResult {
    let pump_pkt = encode_unit(&turbopump_interface(4), Vec::new())?;
    let mut bad_inj = injector_interface(None);
    if let Some(p) = bad_inj.ports.get_mut(2) {
        p.effort_dims = Dims::POWER;
    }
    let inj_pkt = encode_unit(&bad_inj, Vec::new())?;
    let pcb_pkt = encode_unit(&flight_pcb_interface(4, GrantSet::GPU_COMPUTE), Vec::new())?;

    let grant_err = link_units(
        &[&pump_pkt.bytes, &inj_pkt.bytes, &pcb_pkt.bytes],
        &standard_policy(),
    );
    check(
        matches!(grant_err, Err(LinkError::UnapprovedGrant { .. })),
        "expected UnapprovedGrant",
    )?;

    let mut policy = standard_policy();
    policy
        .approved_grants
        .insert("flight_controller_pcb".to_owned(), GrantSet::GPU_COMPUTE);
    let dim_err = link_units(&[&pump_pkt.bytes, &inj_pkt.bytes, &pcb_pkt.bytes], &policy);
    check(
        matches!(dim_err, Err(LinkError::PortDimensionMismatch(_))),
        "expected PortDimensionMismatch",
    )?;

    let good_inj = encode_unit(&injector_interface(None), Vec::new())?;
    policy.workspace_provides.push(EffectProvide {
        service: "env.Fluid".to_owned(),
        layer: "env.RP1Kerosene".to_owned(),
        digest: digest_of(b"layer:env.RP1Kerosene:0.1.0"),
    });
    let amb_err = link_units(&[&pump_pkt.bytes, &good_inj.bytes, &pcb_pkt.bytes], &policy);
    check(
        matches!(amb_err, Err(LinkError::AmbiguousEffectProvider { .. })),
        "expected AmbiguousEffectProvider",
    )
}

#[test]
fn world_digest_distinguishes_layer_and_port_boundaries() -> TestResult {
    let mk_layer_pkg = |svc: &str, layer: &str| -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let iface = PackageInterface {
            package: "svc_pkg".to_owned(),
            version: SemVer::new(1, 0, 0),
            is_standard_truth: false,
            exports: Vec::new(),
            ports: Vec::new(),
            dep_seals: Vec::new(),
            needs: vec![EffectNeed {
                service: svc.to_owned(),
                constraint: None,
            }],
            provides: vec![EffectProvide {
                service: svc.to_owned(),
                layer: layer.to_owned(),
                digest: digest_of(b"shared-layer-digest"),
            }],
            grants: GrantSet::NONE,
            body_instances: Vec::new(),
        };
        Ok(encode_unit(&iface, Vec::new())?.bytes)
    };
    let a = mk_layer_pkg("env.ab", "c")?;
    let b = mk_layer_pkg("env.a", "bc")?;
    let policy = WorkspacePolicy::default();
    let la = link_units(&[&a], &policy)?;
    let lb = link_units(&[&b], &policy)?;
    check(
        la.world_digest != lb.world_digest,
        "layer service/name boundary must affect world_digest",
    )?;

    type PairFixture = (Vec<u8>, Vec<u8>, WorkspacePolicy);
    let mk_pair = |from_pkg: &str, from_port: &str| -> Result<PairFixture, Box<dyn std::error::Error>> {
        let src = PackageInterface {
            package: from_pkg.to_owned(),
            version: SemVer::new(1, 0, 0),
            is_standard_truth: false,
            exports: Vec::new(),
            ports: vec![PortSignature {
                name: from_port.to_owned(),
                domain: PortDomain::Signal,
                direction: PortDirection::Out,
                effort_dims: Dims::DIMENSIONLESS,
                flow_dims: Dims::DIMENSIONLESS,
                tolerance: None,
                required: true,
                topo_id: 1,
            }],
            dep_seals: Vec::new(),
            needs: Vec::new(),
            provides: Vec::new(),
            grants: GrantSet::NONE,
            body_instances: Vec::new(),
        };
        let sink = PackageInterface {
            package: "sink".to_owned(),
            version: SemVer::new(1, 0, 0),
            is_standard_truth: false,
            exports: Vec::new(),
            ports: vec![PortSignature {
                name: "in".to_owned(),
                domain: PortDomain::Signal,
                direction: PortDirection::In,
                effort_dims: Dims::DIMENSIONLESS,
                flow_dims: Dims::DIMENSIONLESS,
                tolerance: None,
                required: true,
                topo_id: 2,
            }],
            dep_seals: Vec::new(),
            needs: Vec::new(),
            provides: Vec::new(),
            grants: GrantSet::NONE,
            body_instances: Vec::new(),
        };
        let mut pol = WorkspacePolicy::default();
        pol.connections.push(Connection {
            from_pkg: from_pkg.to_owned(),
            from_port: from_port.to_owned(),
            to_pkg: "sink".to_owned(),
            to_port: "in".to_owned(),
        });
        Ok((
            encode_unit(&src, Vec::new())?.bytes,
            encode_unit(&sink, Vec::new())?.bytes,
            pol,
        ))
    };
    let (p1, s1, pol1) = mk_pair("pump_a", "out")?;
    let (p2, s2, pol2) = mk_pair("pump_", "aout")?;
    let out1 = link_units(&[&p1, &s1], &pol1)?;
    let out2 = link_units(&[&p2, &s2], &pol2)?;
    check(
        out1.world_digest != out2.world_digest,
        "endpoint package/port boundary must affect world_digest",
    )
}

#[test]
fn eco_reports_removed_need_and_provide_changes() -> TestResult {
    let mut old = turbopump_interface(1);
    old.provides.push(EffectProvide {
        service: "env.Fluid".to_owned(),
        layer: "env.CryoLOX".to_owned(),
        digest: digest_of(b"lox-v1"),
    });
    let mut removed_prov = old.clone();
    removed_prov.provides.clear();
    let mut changed_prov = old.clone();
    if let Some(p) = changed_prov.provides.first_mut() {
        p.digest = digest_of(b"lox-v2");
    }
    let mut removed_need = old.clone();
    removed_need.needs.clear();

    let old_pkt = encode_unit(&old, Vec::new())?;
    let rp_pkt = encode_unit(&removed_prov, Vec::new())?;
    let cp_pkt = encode_unit(&changed_prov, Vec::new())?;
    let rn_pkt = encode_unit(&removed_need, Vec::new())?;

    let old_h = decode_unit_hot(&old_pkt.bytes)?;
    let rp_h = decode_unit_hot(&rp_pkt.bytes)?;
    let cp_h = decode_unit_hot(&cp_pkt.bytes)?;
    let rn_h = decode_unit_hot(&rn_pkt.bytes)?;

    let rp_rep = diff_interfaces(&old_h.interface, &rp_h.interface, old_h.seal_id, rp_h.seal_id);
    check(rp_rep.impact == EcoImpact::Major, "removing provide must be Major")?;
    check(
        rp_rep.changes.iter().any(|c| {
            c.subject == SubjectKind::EffectProvide && c.kind == ChangeKind::Removed
        }),
        "missing removed provide change entry",
    )?;

    let cp_rep = diff_interfaces(&old_h.interface, &cp_h.interface, old_h.seal_id, cp_h.seal_id);
    check(cp_rep.impact == EcoImpact::Major, "changing provide digest must be Major")?;
    check(
        cp_rep.changes.iter().any(|c| {
            c.subject == SubjectKind::EffectProvide && c.kind == ChangeKind::Changed("digest")
        }),
        "missing changed provide digest entry",
    )?;

    let rn_rep = diff_interfaces(&old_h.interface, &rn_h.interface, old_h.seal_id, rn_h.seal_id);
    check(rn_rep.impact == EcoImpact::Minor, "removing need must be Minor")?;
    check(
        rn_rep.changes.iter().any(|c| {
            c.subject == SubjectKind::EffectNeed && c.kind == ChangeKind::Removed
        }),
        "missing removed need change entry",
    )
}

#[test]
fn rejects_bidirectional_self_port_connection() -> TestResult {
    let iface = PackageInterface {
        package: "loop_pkg".to_owned(),
        version: SemVer::new(1, 0, 0),
        is_standard_truth: false,
        exports: Vec::new(),
        ports: vec![PortSignature {
            name: "therm".to_owned(),
            domain: PortDomain::Thermal,
            direction: PortDirection::Bidirectional,
            effort_dims: Dims::TEMPERATURE,
            flow_dims: Dims::HEAT_FLUX,
            tolerance: None,
            required: true,
            topo_id: 7,
        }],
        dep_seals: Vec::new(),
        needs: Vec::new(),
        provides: Vec::new(),
        grants: GrantSet::NONE,
        body_instances: Vec::new(),
    };
    let pkt = encode_unit(&iface, Vec::new())?;
    let mut policy = WorkspacePolicy::default();
    policy.connections.push(Connection {
        from_pkg: "loop_pkg".to_owned(),
        from_port: "therm".to_owned(),
        to_pkg: "loop_pkg".to_owned(),
        to_port: "therm".to_owned(),
    });
    let res = link_units(&[&pkt.bytes], &policy);
    check(
        matches!(res, Err(LinkError::SelfPortConnection { .. })),
        "expected SelfPortConnection",
    )
}
