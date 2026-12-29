use arc_compiler::syntax::{
    Expr, ItemKind, OriginKind, OriginTarget, PartMember, UseTarget, format_file, parse,
};

type TestResult = Result<(), String>;

fn check(cond: bool, msg: impl Into<String>) -> TestResult {
    if cond { Ok(()) } else { Err(msg.into()) }
}

fn assert_parse_roundtrip(src: &str) -> TestResult {
    let out = parse(src);
    check(
        out.is_ok(),
        format!("unexpected parse errors: {:?}", out.errors),
    )?;
    check(
        out.green.text() == src,
        "green CST failed lossless text round-trip".to_owned(),
    )?;
    let formatted = format_file(&out.file);
    let reparsed = parse(&formatted);
    check(
        reparsed.is_ok(),
        format!(
            "formatted source failed to reparse: {:?}\n---\n{formatted}",
            reparsed.errors
        ),
    )?;
    let reformatted = format_file(&reparsed.file);
    check(
        formatted == reformatted,
        format!("formatter not idempotent:\nA:\n{formatted}\nB:\n{reformatted}"),
    )?;
    let rereparsed = parse(&reformatted);
    check(
        reparsed.green.green_hash() == rereparsed.green.green_hash(),
        "green_hash mismatch across canonical reformat".to_owned(),
    )?;
    Ok(())
}

#[test]
fn frontier_turbopump_stage() -> TestResult {
    let src = r#"arcl 0.1.0

use std.mech.{Impeller, ShaftSeal}
use pkg.materials.Inconel718 as Alloy

type PositiveWall = Length where self >= 1.5 mm

pub part TurbopumpStage(
    flow: MassFlow = 42 kg/s given "cycle deck rev 4",
    inlet_p: Pressure = 28 MPa given "boosted LOX discharge",
    toughness: FractureToughness = 15 MPa * m^(1/2) per "AMS 5662",
    stages: Count = 2,
) needs { env.CryoLOX, shop.SlmInconel718 }
  requires flow >= 38 kg/s, "minimum propellant flow"
  ensures stages >= 1 {
    port lox_in: fluid.Inlet(inlet_p)
    port lox_out: fluid.Outlet
    solve d_shaft: Length in 18 mm..80 mm
    let t_wall: PositiveWall = 3.2 mm measured "CT scan lot 19"
    let base = Impeller { d: 120 mm, flow }
    eq 16 * flow / (3.14159 * d_shaft^3) == 280 MPa
    rel coaxial(lox_in, lox_out)
    connect lox_in.flow -> lox_out.flow
    invariant t_wall >= 1.5 mm per "ASME VIII-2", "minimum wall"
    if stages > 1 {
        next = TurbopumpStage {
            flow,
            inlet_p,
            toughness,
            stages: stages - 1,
            ..base,
        }
    }
}

pub prop cavitation_margin(flow: MassFlow in 38..46 kg/s, temp: Temp in 85 K..96 K) per "NASA SP-8052" {
    flow > 0 kg/s && temp < 100 K
}

pub spec PumpHousing per "ASME BPVC VIII-2" {
    per "ISO 13709"
    invariant burst_ratio >= 1.5 per asme_viii.clause("4.1"), "burst factor"
}
"#;
    assert_parse_roundtrip(src)?;
    let out = parse(src);
    let header = out
        .file
        .header
        .ok_or_else(|| "missing arcl header".to_owned())?;
    check(header.version.major == 0, "expected major 0")?;
    check(header.version.minor == 1, "expected minor 1")?;
    check(header.version.patch == 0, "expected patch 0")?;
    check(out.file.items.len() == 6, format!("expected 6 items, got {}", out.file.items.len()))?;
    let Some(first) = out.file.items.first() else {
        return Err("missing first item".to_owned());
    };
    if let ItemKind::Use(u) = &first.kind {
        check(matches!(u.target, UseTarget::Group(_)), "expected grouped use")?;
    } else {
        return Err("expected use item".to_owned());
    }
    let Some(part_item) = out.file.items.get(3) else {
        return Err("missing part item".to_owned());
    };
    if let ItemKind::Part(p) = &part_item.kind {
        check(p.name == "TurbopumpStage", "unexpected part name")?;
        check(p.needs.is_some(), "expected needs clause")?;
        check(p.contracts.len() == 2, "expected 2 contracts")?;
        let has_per_invariant = p.members.iter().any(|m| {
            matches!(
                m,
                PartMember::Invariant {
                    origin: Some(o),
                    ..
                } if o.kind == OriginKind::Per
                    && matches!(&o.target, OriginTarget::Text(t) if t == "ASME VIII-2")
            )
        });
        check(has_per_invariant, "expected invariant with per origin")?;
    } else {
        return Err("expected part decl".to_owned());
    }
    Ok(())
}

#[test]
fn frontier_humanoid_arm_higher_order() -> TestResult {
    let src = r#"arcl 0.1.0

enum JointKind {
    Revolute,
    Prismatic,
}

pub part KinematicChain(
    dof: Count = 6,
    make_link: part(length: Length, torque: Torque) -> ArmLink,
    kind: JointKind = .Revolute,
) needs { sim.Multibody } {
    solve reach: Length in 0..=16
    let link = make_link(240 mm, 65 Nm)
    let valid = for p in parts where p.kind == .Cast {
        p.wall >= min_t
    }
    let filtered = xs |> filter(|x| x > 0 mm)
    let weight = match kind {
        .Revolute => 1.2,
        .Prismatic => 1.8,
        _ => 1.0,
    }
    if dof > 1 {
        tail = KinematicChain { dof: dof - 1, make_link, kind }
    }
}

pub fn link_inertia(mass: Mass, len: Length) -> Inertia {
    let raw = provide { env.EarthSeaLevel, sim.Analytical } { mass * len^2 / 3 }
    raw
}

test "6-DOF reach envelope" {
    let arm = KinematicChain { dof: 6, make_link: HarmonicLink, kind: .Revolute }
    invariant arm.dof == 6, "six axes"
}
"#;
    assert_parse_roundtrip(src)?;
    let out = parse(src);
    check(out.file.items.len() == 4, format!("expected 4 items, got {}", out.file.items.len()))?;
    Ok(())
}

#[test]
fn frontier_flight_controller_pcb() -> TestResult {
    let src = r#"arcl 0.1.0

trait PcbStackup {
    layers: Count,
    fn impedance(width: Length) -> Resistance
}

layer Flight6Layer: shop.PcbStackup {
    layers = 6
    fn impedance(width: Length) -> Resistance {
        50 Ohm
    }
}

port PowerRail {
    voltage: Voltage = 3.3 V,
    current: Current = 2.5 A,
}

pub part FlightControllerPcb(
    r_pullup: Resistance = 10 kOhm +- 1% assumed "I2C rise margin",
    v_core: Voltage = 3.3 V given "STM32H7 datasheet",
    t_amb: Temp = 25 degC measured "bench chamber",
) needs { shop.Pcb6Layer, code.Ipc2221 } {
    port rail_3v3: elec.PowerRail(v_core)
    port imu_bus: elec.Spi
    connect rail_3v3.out -> imu_bus.vdd
    invariant r_pullup >= 1 kOhm per "IPC-2221B", "pullup lower bound"
}

invariant thermal_via_density(pitch: Length) per ipc_2221b.clause("6.2") {
    pitch <= 1.2 mm
}
"#;
    assert_parse_roundtrip(src)?;
    let out = parse(src);
    let Some(pcb_item) = out.file.items.get(3) else {
        return Err("missing pcb part".to_owned());
    };
    if let ItemKind::Part(p) = &pcb_item.kind {
        let Some(first_param) = p.params.first() else {
            return Err("missing first param".to_owned());
        };
        check(
            matches!(first_param.default, Some(Expr::Tolerance { .. })),
            "expected tolerance literal 10 kOhm +- 1%".to_owned(),
        )?;
    } else {
        return Err("expected part decl".to_owned());
    }
    Ok(())
}

#[test]
fn frontier_structural_tower_manifests_and_fit() -> TestResult {
    let pkg_src = r#"arcl 0.1.0

package {
    name: "structural_tower",
    version: "0.1.0",
    grants: [],
    deps: ["std.civil", "pkg.steel"],
}

pub part ColumnSplice(
    pin: Length = 40 mm @ H7/k6 per "ISO 286-2:2010#Table-1",
    drift_limit: Ratio = 0.002 per tcvn_5575_2012.clause("7.4.1"),
) {
    invariant drift_limit <= 0.005 per tcvn_5575_2012.clause("7.4.1"), "inter-story drift"
}
"#;
    let ws_src = r#"arcl 0.1.0

workspace arc_tower_stack {
    name: "arc_tower_stack",
    version: "0.1.0",
    members: ["packages/core", "packages/tower", "packages/foundation"],
}
"#;
    assert_parse_roundtrip(pkg_src)?;
    assert_parse_roundtrip(ws_src)?;

    let pkg = parse(pkg_src);
    let Some(part_item) = pkg.file.items.get(1) else {
        return Err("missing ColumnSplice part".to_owned());
    };
    if let ItemKind::Part(p) = &part_item.kind {
        let Some(pin) = p.params.first() else {
            return Err("missing pin param".to_owned());
        };
        check(
            matches!(pin.default, Some(Expr::Fit { .. })),
            "expected ISO fit literal 40 mm @ H7/k6".to_owned(),
        )?;
        let Some(pin_origin) = &pin.origin else {
            return Err("missing pin per origin".to_owned());
        };
        check(pin_origin.kind == OriginKind::Per, "expected per origin")?;
        check(
            matches!(&pin_origin.target, OriginTarget::Text(s) if s == "ISO 286-2:2010#Table-1"),
            "unexpected per text target".to_owned(),
        )?;
        let Some(drift) = p.params.get(1) else {
            return Err("missing drift_limit param".to_owned());
        };
        let Some(drift_origin) = &drift.origin else {
            return Err("missing drift per origin".to_owned());
        };
        check(drift_origin.kind == OriginKind::Per, "expected per origin")?;
        check(
            matches!(&drift_origin.target, OriginTarget::Expr(_)),
            "expected per expression target".to_owned(),
        )?;
    } else {
        return Err("expected part decl".to_owned());
    }
    Ok(())
}
