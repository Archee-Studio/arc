use std::collections::BTreeMap;

use arc_compiler::air::{
    BodyInstance, Connection, DepSeal, Digest, Dims, EffectNeed, EffectProvide, ExportedSymbol,
    GrantSet, Interval, PackageInterface, PortDirection, PortDomain, PortSignature, SemVer,
    SymbolKind,
};
use arc_compiler::link::WorkspacePolicy;

pub(crate) fn digest_of(label: &[u8]) -> Digest {
    Digest::from_hash(blake3::hash(label))
}

pub(crate) fn identity_xform(tx: f64, ty: f64, tz: f64) -> [f64; 16] {
    [
        1.0, 0.0, 0.0, tx, 0.0, 1.0, 0.0, ty, 0.0, 0.0, 1.0, tz, 0.0, 0.0, 0.0, 1.0,
    ]
}

pub(crate) fn turbopump_interface(bolt_count: usize) -> PackageInterface {
    let bolt_digest = digest_of(b"iso4762-m8x30-inconel718");
    let mut body_instances = Vec::with_capacity(bolt_count + 1);
    body_instances.push(BodyInstance {
        name: "impeller_rotor".to_owned(),
        body_digest: digest_of(b"impeller-7blade-v4"),
        transform: identity_xform(0.0, 0.0, 0.0),
    });
    for i in 0..bolt_count {
        let angle = f64::from(u32::try_from(i).unwrap_or(0)) * 0.13;
        body_instances.push(BodyInstance {
            name: format!("flange_bolt_{i:02}"),
            body_digest: bolt_digest,
            transform: identity_xform(angle.cos() * 95.0, angle.sin() * 95.0, 12.0),
        });
    }

    PackageInterface {
        package: "turbopump".to_owned(),
        version: SemVer::new(1, 2, 0),
        is_standard_truth: false,
        exports: vec![ExportedSymbol {
            name: "main_shaft_d".to_owned(),
            kind: SymbolKind::Const,
            dims: Dims::LENGTH,
            tolerance: Some(Interval {
                lo: 39.984,
                hi: 40.000,
            }),
            envelope_mm: Some([-120.0, -120.0, 0.0, 120.0, 120.0, 260.0]),
        }],
        ports: vec![
            PortSignature {
                name: "lox_outlet".to_owned(),
                domain: PortDomain::Fluid,
                direction: PortDirection::Out,
                effort_dims: Dims::PRESSURE,
                flow_dims: Dims::MASS_FLOW,
                tolerance: Some(Interval {
                    lo: 27.8e6,
                    hi: 28.2e6,
                }),
                required: true,
                topo_id: 0xAA01_0001,
            },
            PortSignature {
                name: "case_thermal".to_owned(),
                domain: PortDomain::Thermal,
                direction: PortDirection::Bidirectional,
                effort_dims: Dims::TEMPERATURE,
                flow_dims: Dims::HEAT_FLUX,
                tolerance: None,
                required: true,
                topo_id: 0xAA01_0002,
            },
        ],
        dep_seals: Vec::new(),
        needs: vec![
            EffectNeed {
                service: "env.Fluid".to_owned(),
                constraint: Some("cryo".to_owned()),
            },
            EffectNeed {
                service: "shop.Process".to_owned(),
                constraint: None,
            },
        ],
        provides: Vec::new(),
        grants: GrantSet::NONE,
        body_instances,
    }
}

pub(crate) fn injector_interface(turbopump_seal: Option<Digest>) -> PackageInterface {
    PackageInterface {
        package: "cryo_injector".to_owned(),
        version: SemVer::new(1, 0, 0),
        is_standard_truth: false,
        exports: vec![ExportedSymbol {
            name: "manifold_pressure".to_owned(),
            kind: SymbolKind::Const,
            dims: Dims::PRESSURE,
            tolerance: None,
            envelope_mm: Some([-90.0, -90.0, 0.0, 90.0, 90.0, 80.0]),
        }],
        ports: vec![
            PortSignature {
                name: "lox_inlet".to_owned(),
                domain: PortDomain::Fluid,
                direction: PortDirection::In,
                effort_dims: Dims::PRESSURE,
                flow_dims: Dims::MASS_FLOW,
                tolerance: Some(Interval {
                    lo: 27.5e6,
                    hi: 28.5e6,
                }),
                required: true,
                topo_id: 0xBB01_0001,
            },
            PortSignature {
                name: "body_thermal".to_owned(),
                domain: PortDomain::Thermal,
                direction: PortDirection::Bidirectional,
                effort_dims: Dims::TEMPERATURE,
                flow_dims: Dims::HEAT_FLUX,
                tolerance: None,
                required: true,
                topo_id: 0xBB01_0002,
            },
            PortSignature {
                name: "solenoid_28v".to_owned(),
                domain: PortDomain::Electrical,
                direction: PortDirection::In,
                effort_dims: Dims::VOLTAGE,
                flow_dims: Dims::CURRENT,
                tolerance: Some(Interval { lo: 26.0, hi: 30.0 }),
                required: true,
                topo_id: 0xBB01_0003,
            },
        ],
        dep_seals: vec![DepSeal {
            package: "turbopump".to_owned(),
            min_version: SemVer::new(1, 0, 0),
            expected_seal: turbopump_seal,
        }],
        needs: vec![EffectNeed {
            service: "env.Fluid".to_owned(),
            constraint: Some("cryo".to_owned()),
        }],
        provides: Vec::new(),
        grants: GrantSet::NONE,
        body_instances: vec![BodyInstance {
            name: "pintle_body".to_owned(),
            body_digest: digest_of(b"pintle-injector-v2"),
            transform: identity_xform(0.0, 0.0, 260.0),
        }],
    }
}

pub(crate) fn flight_pcb_interface(cap_count: usize, grants: GrantSet) -> PackageInterface {
    let cap_digest = digest_of(b"mlcc-0603-100nf-x7r");
    let mut body_instances = Vec::with_capacity(cap_count);
    for i in 0..cap_count {
        let x = f64::from(u32::try_from(i % 8).unwrap_or(0)) * 4.5;
        let y = f64::from(u32::try_from(i / 8).unwrap_or(0)) * 4.5;
        body_instances.push(BodyInstance {
            name: format!("c_decouple_{i:02}"),
            body_digest: cap_digest,
            transform: identity_xform(x, y, 1.6),
        });
    }

    PackageInterface {
        package: "flight_controller_pcb".to_owned(),
        version: SemVer::new(2, 1, 0),
        is_standard_truth: false,
        exports: vec![ExportedSymbol {
            name: "bus_rail".to_owned(),
            kind: SymbolKind::Const,
            dims: Dims::VOLTAGE,
            tolerance: Some(Interval { lo: 27.5, hi: 28.5 }),
            envelope_mm: Some([0.0, 0.0, 0.0, 120.0, 80.0, 2.0]),
        }],
        ports: vec![PortSignature {
            name: "valve_driver_28v".to_owned(),
            domain: PortDomain::Electrical,
            direction: PortDirection::Out,
            effort_dims: Dims::VOLTAGE,
            flow_dims: Dims::CURRENT,
            tolerance: Some(Interval { lo: 27.5, hi: 28.5 }),
            required: true,
            topo_id: 0xCC01_0001,
        }],
        dep_seals: Vec::new(),
        needs: vec![EffectNeed {
            service: "shop.Pcb".to_owned(),
            constraint: None,
        }],
        provides: Vec::new(),
        grants,
        body_instances,
    }
}

pub(crate) fn standard_policy() -> WorkspacePolicy {
    let mut approved_grants = BTreeMap::new();
    approved_grants.insert("flight_controller_pcb".to_owned(), GrantSet::NATIVE_FFI);

    WorkspacePolicy {
        approved_grants,
        workspace_provides: vec![
            EffectProvide {
                service: "env.Fluid".to_owned(),
                layer: "env.CryoLOX".to_owned(),
                digest: digest_of(b"layer:env.CryoLOX:0.1.0"),
            },
            EffectProvide {
                service: "shop.Process".to_owned(),
                layer: "shop.SlmInconel718".to_owned(),
                digest: digest_of(b"layer:shop.SlmInconel718:0.1.0"),
            },
            EffectProvide {
                service: "shop.Pcb".to_owned(),
                layer: "shop.Pcb6LayerIpcClass3".to_owned(),
                digest: digest_of(b"layer:shop.Pcb6LayerIpcClass3:0.1.0"),
            },
        ],
        connections: vec![
            Connection {
                from_pkg: "turbopump".to_owned(),
                from_port: "lox_outlet".to_owned(),
                to_pkg: "cryo_injector".to_owned(),
                to_port: "lox_inlet".to_owned(),
            },
            Connection {
                from_pkg: "turbopump".to_owned(),
                from_port: "case_thermal".to_owned(),
                to_pkg: "cryo_injector".to_owned(),
                to_port: "body_thermal".to_owned(),
            },
            Connection {
                from_pkg: "flight_controller_pcb".to_owned(),
                from_port: "valve_driver_28v".to_owned(),
                to_pkg: "cryo_injector".to_owned(),
                to_port: "solenoid_28v".to_owned(),
            },
        ],
    }
}
