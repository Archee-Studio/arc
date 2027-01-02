use crate::air::{
    FLAG_HAS_SPANS, Phase, PortDirection, PortDomain, SectionKind, SemVer, decode_unit_hot,
    parse_directory, section_slice, verify_file_digest,
};
use crate::provenance::decode_provenance;
use arc_kernel::units::Dims;

use crate::check::{CheckError, SymbolTable, Ty, compile_unit, resolve_type_str};

const TURBOPUMP_SRC: &str = r#"trait FluidEnv {
    density: density,
    inlet_pressure: pressure,
}

layer lox_env: FluidEnv {
    density = 1141 kg / m^3
    inlet_pressure = 0.4 MPa
}

pub port FluidIn {
    domain: Fluid,
    dir: In,
    effort: pressure,
    flow: mass_flow,
}

pub port FluidOut {
    domain: Fluid,
    dir: Out,
    effort: pressure,
    flow: mass_flow,
}

pub part turbopump_stage(stages: u32, mdot: mass_flow, head: pressure) needs { FluidEnv } {
    port inlet: FluidIn
    port outlet: FluidOut
    let shaft_clearance: length = 0.25 mm per "ISO 286-2:2010#Table-1"
    let stage_flow: mass_flow = mdot + 42 kg / s
    let stage_head: pressure = head + 28 MPa
    require stage_flow == mdot + 42 kg / s
    require stage_head == head + 28 MPa
    if stages > 1 {
        let next = turbopump_stage { stages: stages - 1, mdot: mdot, head: head }
    }
}
"#;

const TURBOPUMP_REFORMATTED_PREFIX: &str = "\n\n\n";
const TURBOPUMP_REFORMATTED_BODY: &str = r#"trait FluidEnv {
    density: density,
    inlet_pressure: pressure,
}

layer lox_env: FluidEnv {
    density = 1141 kg / m^3
    inlet_pressure = 0.4 MPa
}

pub port FluidIn {
    domain: Fluid,
    dir: In,
    effort: pressure,
    flow: mass_flow,
}

pub port FluidOut {
    domain: Fluid,
    dir: Out,
    effort: pressure,
    flow: mass_flow,
}

pub part turbopump_stage(
    stages: u32,
    mdot: mass_flow,
    head: pressure,
) needs { FluidEnv } {
    port inlet: FluidIn
    port outlet: FluidOut
    let shaft_clearance: length = 0.25 mm per "ISO 286-2:2010#Table-1"
    let stage_flow: mass_flow = mdot + 42 kg / s
    let stage_head: pressure = head + 28 MPa
    require stage_flow == mdot + 42 kg / s
    require stage_head == head + 28 MPa
    if stages > 1 {
        let next = turbopump_stage { stages: stages - 1, mdot: mdot, head: head }
    }
}
"#;

const CRYO_INJECTOR_SRC: &str = r#"trait PropellantProps {
    bulk_temp: temperature,
}

pub port LoxFeed {
    domain: Fluid,
    dir: In,
    effort: pressure,
    flow: mass_flow,
}

pub part cryo_injector(mdot: mass_flow, area: area, rho: density) needs { PropellantProps } {
    port lox_in: LoxFeed
    let nozzle_vel: velocity = mdot / (rho * area)
    let dyn_head: pressure = rho * nozzle_vel * nozzle_vel
    require dyn_head == 0.5 * rho * nozzle_vel * nozzle_vel
    require nozzle_vel > 5 m / s per "NASA-STD-5012B#4.3.1", "minimum injector velocity"
}
"#;

const FLIGHT_PCB_SRC: &str = r#"pub port BusOut {
    domain: Electrical,
    dir: Out,
    effort: voltage,
    flow: current,
}

pub port BusIn {
    domain: Electrical,
    dir: In,
    effort: voltage,
    flow: current,
}

pub part power_reg(v_in: voltage, r_sense: resistance) {
    port supply_out: BusOut
    let trace_clearance: length = 1.2 mm per "IPC-2221B#6.2"
    let sense_current: current = v_in / r_sense
    require sense_current * r_sense == v_in
}

pub part mcu_core(v_rail: voltage, i_load: current) {
    port rail_in: BusIn
    let core_power: power = v_rail * i_load
    require core_power == v_rail * i_load
}

pub part flight_controller_pcb(v_bus: voltage, r_sense: resistance, i_load: current) {
    let reg = power_reg { v_in: v_bus, r_sense: r_sense }
    let mcu = mcu_core { v_rail: v_bus, i_load: i_load }
    join reg.supply_out, mcu.rail_in
}
"#;

#[test]
fn compiles_turbopump_stage_to_sealed_air_packet() {
    let version = SemVer::new(0, 1, 0);
    let unit = match compile_unit("turbopump", version, &[("stage.arcl", TURBOPUMP_SRC)]) {
        Ok(u) => u,
        Err(err) => unreachable!("turbopump should compile cleanly: {err}"),
    };

    assert_eq!(unit.packet.header.phase, Phase::Unit);
    assert_eq!(unit.packet.header.format_semver(), (0, 1, 0));
    assert_ne!(unit.packet.header.flags & FLAG_HAS_SPANS, 0);

    let verified = verify_file_digest(&unit.packet.bytes);
    assert!(verified.is_ok());

    let hot = match decode_unit_hot(&unit.packet.bytes) {
        Ok(h) => h,
        Err(err) => unreachable!("hot decode failed: {err}"),
    };
    assert_eq!(hot.seal_id, unit.seal_id);
    assert_eq!(hot.interface.package, "turbopump");
    assert_eq!(hot.interface.version, version);
    assert!(hot.interface.needs.iter().any(|n| n.service == "FluidEnv"));
    assert!(hot.interface.provides.iter().any(|p| p.layer == "lox_env"));
    assert!(hot.interface.ports.iter().any(|p| {
        p.name == "FluidIn"
            && p.domain == PortDomain::Fluid
            && p.direction == PortDirection::In
    }));
    assert!(
        unit.checked
            .parts
            .get("turbopump_stage")
            .is_some_and(|p| p.recursive)
    );

    let entries = match parse_directory(&unit.packet.bytes, &unit.packet.header) {
        Ok(e) => e,
        Err(err) => unreachable!("directory parse failed: {err}"),
    };
    let prov_entry = entries.iter().find(|e| e.kind == SectionKind::Provenance);
    assert!(prov_entry.is_some());
    assert!(entries.iter().any(|e| e.kind == SectionKind::Spans));

    if let Some(pe) = prov_entry {
        let slice = match section_slice(&unit.packet.bytes, pe) {
            Ok(s) => s,
            Err(err) => unreachable!("prov slice failed: {err}"),
        };
        let graph = match decode_provenance(slice) {
            Ok(g) => g,
            Err(err) => unreachable!("prov decode failed: {err}"),
        };
        assert_eq!(graph.len(), 1);
    }
}

#[test]
fn seal_id_invariant_under_formatting_and_comments() {
    let version = SemVer::new(0, 1, 0);
    let slash_pair = ["/", "/"].concat();
    let comment_line = format!("{slash_pair} LCH4 turbopump stage rev 4\n");
    let decorated = format!(
        "{TURBOPUMP_REFORMATTED_PREFIX}{comment_line}{TURBOPUMP_REFORMATTED_BODY}\n{slash_pair} trailing note\n"
    );

    let a = match compile_unit("turbopump", version, &[("stage.arcl", TURBOPUMP_SRC)]) {
        Ok(u) => u,
        Err(err) => unreachable!("baseline compile failed: {err}"),
    };
    let b = match compile_unit("turbopump", version, &[("stage.arcl", &decorated)]) {
        Ok(u) => u,
        Err(err) => unreachable!("decorated compile failed: {err}"),
    };

    assert_eq!(a.seal_id, b.seal_id);
    assert_eq!(a.body_id, b.body_id);
    assert_ne!(a.file_digest, b.file_digest);
}

#[test]
fn compiles_cryo_injector_and_flight_controller_pcb() {
    let version = SemVer::new(0, 1, 0);
    let cryo = compile_unit("cryo_injector", version, &[("injector.arcl", CRYO_INJECTOR_SRC)]);
    assert!(cryo.is_ok(), "cryo injector failed: {:?}", cryo.err());

    let pcb = match compile_unit("flight_pcb", version, &[("pcb.arcl", FLIGHT_PCB_SRC)]) {
        Ok(u) => u,
        Err(err) => unreachable!("flight pcb compile failed: {err}"),
    };
    let hot = match decode_unit_hot(&pcb.packet.bytes) {
        Ok(h) => h,
        Err(err) => unreachable!("pcb hot decode failed: {err}"),
    };
    assert!(hot.interface.ports.iter().any(|p| {
        p.name == "BusOut"
            && p.domain == PortDomain::Electrical
            && p.direction == PortDirection::Out
    }));
    assert_eq!(pcb.checked.provenance.len(), 1);
}

#[test]
fn resolves_compound_unit_and_named_physical_types() {
    let table = SymbolTable::default();
    let span = crate::syntax::Span::EMPTY;
    assert_eq!(
        resolve_type_str("mass / length^3", &table, span),
        Ok(Ty::Qty(Dims::DENSITY))
    );
    assert_eq!(
        resolve_type_str("ang_vel", &table, span),
        Ok(Ty::Qty(Dims::ANGULAR_VELOCITY))
    );
    assert_eq!(
        resolve_type_str("heat_flux", &table, span),
        Ok(Ty::Qty(Dims::HEAT_FLUX))
    );
    assert_eq!(
        resolve_type_str("voltage", &table, span),
        Ok(Ty::Qty(Dims::VOLTAGE))
    );
    assert_eq!(
        resolve_type_str("resistance", &table, span),
        Ok(Ty::Qty(Dims::RESISTANCE))
    );
}

#[test]
fn rejects_si8_dimension_mismatch_with_exact_span_and_dims() {
    let src = r#"pub part bad_mixer() {
    let impossible = 42 kg / s + 28 MPa
}
"#;
    let err = match compile_unit("bad_mixer", SemVer::new(0, 1, 0), &[("bad.arcl", src)]) {
        Ok(_) => unreachable!("expected dimension mismatch"),
        Err(e) => e,
    };
    match err {
        CheckError::DimensionMismatch { op, lhs, rhs, span } => {
            assert_eq!(op, "+");
            assert_eq!(lhs, Dims::MASS_FLOW);
            assert_eq!(rhs, Dims::PRESSURE);
            assert!(!span.is_empty());
            assert_eq!(span.slice(src), "42 kg / s + 28 MPa");
        }
        other => unreachable!("expected DimensionMismatch, got {other:?}"),
    }
}

#[test]
fn rejects_unguarded_and_non_decreasing_recursive_parts() {
    let unguarded = r#"pub part infinite_stage(stages: u32) {
    let next = infinite_stage { stages: stages - 1 }
}
"#;
    let err = compile_unit("inf", SemVer::new(0, 1, 0), &[("inf.arcl", unguarded)]);
    assert!(matches!(
        err,
        Err(CheckError::UnguardedRecursion { ref part, .. }) if part == "infinite_stage"
    ));

    let non_dec = r#"pub part stuck_stage(stages: u32) {
    if stages > 1 {
        let next = stuck_stage { stages: stages }
    }
}
"#;
    let err2 = compile_unit("stuck", SemVer::new(0, 1, 0), &[("stuck.arcl", non_dec)]);
    assert!(matches!(
        err2,
        Err(CheckError::NonDecreasingRecursion { ref part, .. }) if part == "stuck_stage"
    ));
}

#[test]
fn rejects_invalid_per_citation_and_unknown_needs_trait() {
    let bad_per = r#"pub part shaft_spec() {
    let tol: length = 0.05 mm per "ISO INVALID"
}
"#;
    let err = compile_unit("bad_per", SemVer::new(0, 1, 0), &[("p.arcl", bad_per)]);
    assert!(matches!(
        err,
        Err(CheckError::InvalidNormRef { ref citation, .. }) if citation == "ISO INVALID"
    ));

    let bad_trait = r#"pub part valve() needs { MissingFluidEnv } {
    let dp: pressure = 1.5 MPa
}
"#;
    let err2 = compile_unit("bad_trait", SemVer::new(0, 1, 0), &[("v.arcl", bad_trait)]);
    assert!(matches!(
        err2,
        Err(CheckError::UnresolvedSymbol { kind: "trait", ref name, .. }) if name == "MissingFluidEnv"
    ));
}

#[test]
fn rejects_duplicate_symbol_and_incompatible_port_connect() {
    let dup = r#"pub part impeller() {
    let d: length = 120 mm
}

pub part impeller() {
    let d: length = 140 mm
}
"#;
    let err = compile_unit("dup", SemVer::new(0, 1, 0), &[("d.arcl", dup)]);
    assert!(matches!(
        err,
        Err(CheckError::DuplicateSymbol { ref name, .. }) if name == "impeller"
    ));

    let bad_connect = r#"pub port FluidOut {
    domain: Fluid,
    dir: Out,
    effort: pressure,
    flow: mass_flow,
}

pub port ElecIn {
    domain: Electrical,
    dir: In,
    effort: voltage,
    flow: current,
}

pub part pump_half() {
    port p_out: FluidOut
}

pub part motor_half() {
    port e_in: ElecIn
}

pub part bad_rig() {
    let p = pump_half {}
    let m = motor_half {}
    join p.p_out, m.e_in
}
"#;
    let err2 = compile_unit("bad_conn", SemVer::new(0, 1, 0), &[("c.arcl", bad_connect)]);
    assert!(matches!(err2, Err(CheckError::InvalidPortConnection { .. })));
}

#[test]
fn rejects_qty_scalar_cmp_eq_and_qty_bool_arithmetic() {
    let bad_cmp = r#"pub part flow_check() {
    require 42 kg / s > 5
}
"#;
    let e1 = compile_unit("bc", SemVer::new(0, 1, 0), &[("bc.arcl", bad_cmp)]);
    assert!(matches!(
        e1,
        Err(CheckError::DimensionMismatch {
            op: ">",
            lhs: Dims::MASS_FLOW,
            rhs: Dims::DIMENSIONLESS,
            ..
        })
    ));

    let bad_eq = r#"pub part pressure_eq() {
    require 28 MPa == 28
}
"#;
    let e2 = compile_unit("be", SemVer::new(0, 1, 0), &[("be.arcl", bad_eq)]);
    assert!(matches!(
        e2,
        Err(CheckError::DimensionMismatch {
            op: "==",
            lhs: Dims::PRESSURE,
            rhs: Dims::DIMENSIONLESS,
            ..
        })
    ));

    let bad_bool = r#"pub part bool_add() {
    let x = 42 kg / s + true
}
"#;
    let e3 = compile_unit("bb", SemVer::new(0, 1, 0), &[("bb.arcl", bad_bool)]);
    assert!(matches!(e3, Err(CheckError::TypeMismatch { .. })));
}

#[test]
fn layer_method_sees_typed_sibling_value_bindings() {
    let ok_src = r#"pub trait SafetyCode {
    yield_factor: Ratio,
    fn margin_ok(stress: Stress, allowable: Stress) -> Bool
}

pub layer DefaultSafetyCode: SafetyCode {
    fn margin_ok(stress: Stress, allowable: Stress) -> Bool {
        stress > 0 Pa && allowable >= stress * yield_factor
    }
    yield_factor = 1.25
}
"#;
    let ok = compile_unit("safe_ok", SemVer::new(0, 1, 0), &[("safe.arcl", ok_src)]);
    assert!(ok.is_ok(), "unexpected error: {ok:?}");

    let bad_src = r#"pub trait SafetyCode {
    yield_factor: Ratio,
    fn margin_ok(stress: Stress, allowable: Stress) -> Bool
}

pub layer BadSafetyCode: SafetyCode {
    yield_factor = 1.25
    fn margin_ok(stress: Stress, allowable: Stress) -> Bool {
        allowable >= stress + yield_factor
    }
}
"#;
    let bad = compile_unit("safe_bad", SemVer::new(0, 1, 0), &[("safe.arcl", bad_src)]);
    assert!(matches!(bad, Err(CheckError::DimensionMismatch { op: "+", .. })));
}

#[test]
fn termination_respects_named_args_in_part_calls() {
    let valid_src = r#"pub part stage(count: u32, scale: f64) {
    if count > 0 {
        let next = stage(scale: scale, count: count - 1)
    }
}
"#;
    let ok = compile_unit("named_ok", SemVer::new(0, 1, 0), &[("ok.arcl", valid_src)]);
    assert!(ok.is_ok(), "unexpected error: {ok:?}");

    let invalid_src = r#"pub part inf_stage(count: u32, other: u32) {
    if count > 0 {
        let next = inf_stage(other: count - 1, count: count)
    }
}
"#;
    let err = compile_unit("named_bad", SemVer::new(0, 1, 0), &[("bad.arcl", invalid_src)]);
    assert!(matches!(
        err,
        Err(CheckError::NonDecreasingRecursion { ref part, .. }) if part == "inf_stage"
    ));
}

#[test]
fn check_call_matches_named_arguments_to_declared_params() {
    let valid_src = r#"pub fn energy(mass: mass, vel: velocity) -> energy {
    0.5 * mass * vel * vel
}

pub fn check_valid() -> energy {
    energy(vel: 10 m / s, mass: 2 kg)
}
"#;
    let ok = compile_unit("call_ok", SemVer::new(0, 1, 0), &[("ok.arcl", valid_src)]);
    assert!(ok.is_ok(), "unexpected error: {ok:?}");

    let bad_src = r#"pub fn energy(mass: mass, vel: velocity) -> energy {
    0.5 * mass * vel * vel
}

pub fn check_bad() -> energy {
    energy(vel: 2 kg, mass: 10 m / s)
}
"#;
    let err = compile_unit("call_bad", SemVer::new(0, 1, 0), &[("bad.arcl", bad_src)]);
    assert!(matches!(err, Err(CheckError::Taught { message, .. }) if message == "`vel` of `energy` is a speed, such as `3 m/s`; this is a mass"));

    let pipe_ok = r#"pub fn mix(len: length, mass: mass, time: time) -> velocity {
    len / time
}

pub fn check_pipe_ok() -> velocity {
    (2 m) |> mix(time: 4 s, mass: 3 kg)
}
"#;
    let pok = compile_unit("pipe_ok", SemVer::new(0, 1, 0), &[("pok.arcl", pipe_ok)]);
    assert!(pok.is_ok(), "unexpected error: {pok:?}");

    let pipe_bad = r#"pub fn mix(len: length, mass: mass, time: time) -> velocity {
    len / time
}

pub fn check_pipe_bad() -> velocity {
    (2 m) |> mix(time: 3 kg, mass: 4 s)
}
"#;
    let pbad = compile_unit("pipe_bad", SemVer::new(0, 1, 0), &[("pbad.arcl", pipe_bad)]);
    assert!(matches!(pbad, Err(CheckError::Taught { message, .. }) if message.contains("`time` of `mix` is a time, such as `8 h`; this is a mass")));
}

#[test]
fn unit_decl_supports_negative_and_fractional_exponents() {
    let src = r#"type WaveNumber = (1 m)^(-1)
type RootLength = (1 m)^(1/2)

pub fn check_units() -> Bool {
    let k: WaveNumber = 2 / (1 m)
    let r: RootLength = sqrt(4 m)
    k > 0 / (1 m) && r > sqrt(0 m)
}
"#;
    let ok = compile_unit("unit_exp", SemVer::new(0, 1, 0), &[("u.arcl", src)]);
    assert!(ok.is_ok(), "unexpected error: {ok:?}");
}

#[test]
fn body_id_tracks_solid_shapes_and_internal_sizes() {
    let version = SemVer::new(0, 1, 0);
    let cyl_60 = r#"pub part Spindle() {
    let body = cylinder(d: 20 mm, length: 60 mm)
}
"#;
    let cyl_61 = r#"pub part Spindle() {
    let body = cylinder(d: 20 mm, length: 61 mm)
}
"#;
    let blk_60 = r#"pub part Spindle() {
    let body = block(length: 60 mm, width: 20 mm, height: 20 mm)
}
"#;
    let u_a = match compile_unit("spindle", version, &[("spindle.arcl", cyl_60)]) {
        Ok(u) => u,
        Err(err) => unreachable!("cyl_60 failed: {err}"),
    };
    let u_b = match compile_unit("spindle", version, &[("spindle.arcl", cyl_61)]) {
        Ok(u) => u,
        Err(err) => unreachable!("cyl_61 failed: {err}"),
    };
    let u_c = match compile_unit("spindle", version, &[("spindle.arcl", blk_60)]) {
        Ok(u) => u,
        Err(err) => unreachable!("blk_60 failed: {err}"),
    };
    assert_eq!(u_a.seal_id, u_b.seal_id);
    assert_eq!(u_a.seal_id, u_c.seal_id);
    assert_ne!(u_a.body_id, u_b.body_id);
    assert_ne!(u_a.body_id, u_c.body_id);
    assert_ne!(u_b.body_id, u_c.body_id);
    let hot = match decode_unit_hot(&u_a.packet.bytes) {
        Ok(h) => h,
        Err(err) => unreachable!("hot decode failed: {err}"),
    };
    assert!(!hot.interface.body_instances.is_empty());
}

