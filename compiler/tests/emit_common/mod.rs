use std::collections::BTreeMap;

use arc_compiler::air::{
    BodyInstance, Connection, DepSeal, Digest, Dims, EffectNeed, EffectProvide, ExportedSymbol,
    GrantSet, Interval, PackageInterface, PortDirection, PortDomain, PortSignature, SemVer,
    SymbolKind, encode_unit,
};
use arc_compiler::emit::{PackageSummary, SolvedParam, WatExpr, WatFunction};
use arc_compiler::link::{LinkedOutput, WorkspacePolicy, link_units};

pub(crate) type TestResult = Result<(), Box<dyn std::error::Error>>;

pub(crate) fn check(cond: bool, msg: &str) -> TestResult {
    if cond { Ok(()) } else { Err(msg.into()) }
}

pub(crate) fn digest_of(label: &[u8]) -> Digest {
    Digest::from_hash(blake3::hash(label))
}

fn identity_xform(tx: f64, ty: f64, tz: f64) -> [f64; 16] {
    [
        1.0, 0.0, 0.0, tx, 0.0, 1.0, 0.0, ty, 0.0, 0.0, 1.0, tz, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn turbopump_interface(bolt_count: usize) -> PackageInterface {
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

fn injector_interface(turbopump_seal: Digest) -> PackageInterface {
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
            expected_seal: Some(turbopump_seal),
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

fn flight_pcb_interface(cap_count: usize) -> PackageInterface {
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
        grants: GrantSet::NATIVE_FFI,
        body_instances,
    }
}

fn standard_policy() -> WorkspacePolicy {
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

pub(crate) struct CoupledFixture {
    pub(crate) linked: LinkedOutput,
    pub(crate) packages: Vec<PackageSummary>,
    pub(crate) solved_params: Vec<SolvedParam>,
    pub(crate) wat_functions: Vec<WatFunction>,
}

pub(crate) fn build_fixture(reverse_order: bool) -> Result<CoupledFixture, Box<dyn std::error::Error>> {
    let pump_iface = turbopump_interface(48);
    let pump_pkt = encode_unit(&pump_iface, Vec::new())?;
    let inj_iface = injector_interface(pump_pkt.header.seal_id);
    let inj_pkt = encode_unit(&inj_iface, Vec::new())?;
    let pcb_iface = flight_pcb_interface(64);
    let pcb_pkt = encode_unit(&pcb_iface, Vec::new())?;

    let policy = standard_policy();
    let linked = if reverse_order {
        link_units(&[&pcb_pkt.bytes, &inj_pkt.bytes, &pump_pkt.bytes], &policy)?
    } else {
        link_units(&[&pump_pkt.bytes, &inj_pkt.bytes, &pcb_pkt.bytes], &policy)?
    };

    let mut packages = vec![
        PackageSummary {
            name: pump_iface.package,
            version: pump_iface.version,
            seal_id: pump_pkt.header.seal_id,
            body_id: pump_pkt.header.body_id,
        },
        PackageSummary {
            name: inj_iface.package,
            version: inj_iface.version,
            seal_id: inj_pkt.header.seal_id,
            body_id: inj_pkt.header.body_id,
        },
        PackageSummary {
            name: pcb_iface.package,
            version: pcb_iface.version,
            seal_id: pcb_pkt.header.seal_id,
            body_id: pcb_pkt.header.body_id,
        },
    ];
    if reverse_order {
        packages.reverse();
    }

    let mut solved_params = vec![
        SolvedParam {
            name: "turbopump.discharge_pressure_pa".to_owned(),
            value: 28_000_000.0,
            unit: "Pa".to_owned(),
            dims: Dims::PRESSURE,
        },
        SolvedParam {
            name: "cryo_injector.throat_offset_m".to_owned(),
            value: -0.0,
            unit: "m".to_owned(),
            dims: Dims::LENGTH,
        },
        SolvedParam {
            name: "flight_controller_pcb.bus_voltage_v".to_owned(),
            value: 28.0,
            unit: "V".to_owned(),
            dims: Dims::VOLTAGE,
        },
    ];
    if reverse_order {
        solved_params.reverse();
    }

    let tip_speed_sq = WatExpr::Mul(
        Box::new(WatExpr::Mul(
            Box::new(WatExpr::Param(0)),
            Box::new(WatExpr::Param(1)),
        )),
        Box::new(WatExpr::Mul(
            Box::new(WatExpr::Param(0)),
            Box::new(WatExpr::Param(1)),
        )),
    );
    let burst_margin_body = WatExpr::Div(
        Box::new(WatExpr::Const(1.03e9)),
        Box::new(WatExpr::Mul(
            Box::new(WatExpr::Const(8190.0)),
            Box::new(tip_speed_sq),
        )),
    );
    let wat_functions = vec![
        WatFunction {
            name: "turbopump.burst_margin".to_owned(),
            params: vec!["omega_rad_s".to_owned(), "radius_m".to_owned()],
            body: burst_margin_body,
        },
        WatFunction {
            name: "cryo_injector.orifice_velocity".to_owned(),
            params: vec!["delta_p_pa".to_owned(), "rho_kg_m3".to_owned()],
            body: WatExpr::Sqrt(Box::new(WatExpr::Div(
                Box::new(WatExpr::Mul(
                    Box::new(WatExpr::Const(2.0)),
                    Box::new(WatExpr::Param(0)),
                )),
                Box::new(WatExpr::Param(1)),
            ))),
        },
    ];

    Ok(CoupledFixture {
        linked,
        packages,
        solved_params,
        wat_functions,
    })
}
