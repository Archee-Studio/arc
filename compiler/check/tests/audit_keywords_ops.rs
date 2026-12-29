use std::fs;
use std::path::Path;

use arc_air::SemVer;
use arc_check::{CheckError, compile_unit};
use arc_units::Dims;

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn load_arcl(rel: &str) -> String {
    let path = repo_root().join("../..").join(rel);
    match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(err) => unreachable!("failed to read {}: {err}", path.display()),
    }
}

fn check_ok(pkg: &str, src: &str) {
    if let Err(err) = compile_unit(pkg, SemVer::new(0, 1, 0), &[(pkg, src)]) {
        unreachable!("{pkg} should pass compile_unit, got: {err}");
    }
}

fn check_err(pkg: &str, src: &str) -> CheckError {
    match compile_unit(pkg, SemVer::new(0, 1, 0), &[(pkg, src)]) {
        Ok(_) => unreachable!("{pkg} should fail compile_unit"),
        Err(err) => err,
    }
}

#[test]
fn compiles_all_std_and_norm_pkg_units() {
    let units = [
        ("std_ports", "std/core/ports.arcl"),
        ("std_norm", "std/core/norm.arcl"),
        ("std_env_ambient", "std/env/ambient.arcl"),
        ("std_env_fluid", "std/env/fluid.arcl"),
        ("std_env_shop", "std/env/shop.arcl"),
        ("std_env_code", "std/env/code.arcl"),
        ("std_math_mechanics", "std/math/mechanics.arcl"),
        ("std_math_fluid", "std/math/fluid.arcl"),
        ("std_math_elec", "std/math/elec.arcl"),
        ("pkg_iso", "pkg/norms/iso/iso.arcl"),
        ("pkg_tcvn", "pkg/norms/tcvn/tcvn.arcl"),
        ("pkg_ipc", "pkg/norms/ipc/ipc.arcl"),
        ("pkg_asme", "pkg/norms/asme/asme.arcl"),
    ];
    let mut failures = Vec::new();
    for (pkg, rel) in units {
        let src = load_arcl(rel);
        if let Err(err) = compile_unit(pkg, SemVer::new(0, 1, 0), &[(rel, &src)]) {
            failures.push(format!("{rel}: {err}"));
        }
    }
    let inline_units = [
        (
            "pump_unit",
            r#"arcl 0.1.0
pub port FlowPort { domain: Fluid, dir: In, effort: Pressure, flow: MassFlow }
pub trait FluidEnv { temp: Temp }
pub part Stage(mdot: MassFlow = 42 kg/s given "spec") needs { FluidEnv } {
    port inlet: FlowPort
    let head: Pressure = 28 MPa per "NASA-STD-5012B:2019#4.2"
    invariant mdot > 0 kg/s && head > 0 MPa, "positive stage"
}
"#,
        ),
        (
            "arm_unit",
            r#"arcl 0.1.0
pub port BusPort { domain: Electrical, dir: In, effort: Voltage, flow: Current }
pub part Joint(tau: Torque = 65 N*m/rad given "spec") {
    port bus: BusPort
    let max_i: Current = 2.0 A per "ASME Y14.5-2018#1.1"
    invariant tau > 0 N*m/rad && max_i > 0 A, "joint bounds"
}
"#,
        ),
        (
            "pcb_unit",
            r#"arcl 0.1.0
pub port RailPort { domain: Electrical, dir: In, effort: Voltage, flow: Current }
pub part Reg(v_in: Voltage = 28 V given "spec") {
    port rail: RailPort
    let clr: Length = 0.65 mm per "IPC-2221B:2012#Table-6-1"
    invariant v_in > 0 V && clr >= 0.1 mm, "clearance"
}
"#,
        ),
        (
            "tower_unit",
            r#"arcl 0.1.0
pub port LoadPort { domain: Mechanical, dir: In, effort: Force, flow: Velocity }
pub part Bay(axial: Force = 680 kN given "spec") {
    port top: LoadPort
    let lam: f64 = 43.3 per "TCVN 5575:2012#7.4.1"
    invariant axial > 0 kN && lam > 0, "slenderness"
}
"#,
        ),
    ];
    for (pkg, src) in inline_units {
        if let Err(err) = compile_unit(pkg, SemVer::new(0, 1, 0), &[(pkg, src)]) {
            failures.push(format!("{pkg}: {err}"));
        }
    }
    assert!(failures.is_empty(), "FAILURES:\n{}", failures.join("\n"));
}

#[test]
fn si8_rad_separation_is_strictly_enforced() {
    let bad_tip = r#"arcl 0.1.0
pub fn bad_tip(d: Length, w: AngularVelocity) -> Velocity {
    0.5 * d * w
}
"#;
    assert!(matches!(
        check_err("bad_tip", bad_tip),
        CheckError::DimensionMismatch { op: "return", .. }
    ));

    let bad_shear = r#"arcl 0.1.0
pub fn bad_shear(t: Torque, d: Length) -> Stress {
    16 * t / (3.141592653589793 * d^3)
}
"#;
    assert!(matches!(
        check_err("bad_shear", bad_shear),
        CheckError::DimensionMismatch { op: "return", .. }
    ));

    let bad_torque = r#"arcl 0.1.0
pub part bad_arm(m: Mass, l: Length) {
    let t: Torque = m * 9.80665 m/s^2 * l
}
"#;
    assert!(matches!(
        check_err("bad_torque", bad_torque),
        CheckError::DimensionMismatch { op: "=", .. }
    ));

    let good_si8 = r#"arcl 0.1.0
pub fn tip(d: Length, w: AngularVelocity) -> Velocity {
    0.5 * d * w / (1 rad)
}
pub fn shear(t: Torque, d: Length) -> Stress {
    16 * t * (1 rad) / (3.141592653589793 * d^3)
}
pub fn power_from_shaft(t: Torque, w: AngularVelocity) -> Power {
    t * w
}
pub fn inv_len_roundtrip(d: Length) -> Length {
    d^(-1) * d * d
}
"#;
    check_ok("good_si8", good_si8);
}

#[test]
fn operators_pipe_match_if_for_range_tol_fit_unary_logic() {
    let good_ops = r#"arcl 0.1.0
pub enum Mode { A, B }
pub fn double_len(x: Length) -> Length {
    2 * x
}
pub part ops_ok(m: Mode) {
    let l1: Length = 10 mm @ H7/k6
    let l2: Length = 10 mm +- 0.5 mm
    let l3: Length = 10 mm +- 5%
    let l4: Length = 5 mm |> double_len
    let l5: Length = 5 mm |> double_len()
    let l6: Length = if true { 2 m } else { 3 m }
    let l7: Length = match m {
        .A => 1 m,
        .B => 2 m,
    }
    let xs = [1 m, 2 m, 3 m] |> filter(|x| x > 1 m)
    let ys = for i in 1..=5 where i > 2 { i + 1 }
    let neg_l: Length = -l1
    let ok_flag: Bool = !(true && false) || (2 m in 1 m..=5 m)
    invariant ok_flag && l4 == 10 mm && l5 == 10 mm && l6 > 0 m && l7 > 0 m
    invariant l2 > 0 mm && l3 > 0 mm && neg_l < 0 mm
}
"#;
    check_ok("good_ops", good_ops);

    let bad_fit = r#"arcl 0.1.0
pub part p() { let x = 10 kg @ H7/k6 }
"#;
    assert!(matches!(
        check_err("bad_fit", bad_fit),
        CheckError::DimensionMismatch {
            op: "@",
            lhs: Dims::MASS,
            rhs: Dims::LENGTH,
            ..
        }
    ));

    let bad_tol_dim = r#"arcl 0.1.0
pub part p() { let x = 10 mm +- 1 kg }
"#;
    assert!(matches!(
        check_err("bad_tol_dim", bad_tol_dim),
        CheckError::DimensionMismatch { op: "+-", .. }
    ));

    let bad_tol_scalar = r#"arcl 0.1.0
pub part p() { let x = 10 mm +- 1 }
"#;
    assert!(matches!(
        check_err("bad_tol_scalar", bad_tol_scalar),
        CheckError::DimensionMismatch { op: "+-", .. }
    ));

    let bad_tol_pct = r#"arcl 0.1.0
pub part p() { let x = 10 mm +- 5 m% }
"#;
    assert!(matches!(
        check_err("bad_tol_pct", bad_tol_pct),
        CheckError::DimensionMismatch { op: "+-", .. }
    ));

    let bad_range = r#"arcl 0.1.0
pub part p() { let r = 1 kg..=5 m }
"#;
    assert!(matches!(
        check_err("bad_range", bad_range),
        CheckError::DimensionMismatch { op: "..", .. }
    ));

    let bad_if = r#"arcl 0.1.0
pub part p(c: Bool) { let x = if c { 1 m } else { 1 kg } }
"#;
    assert!(matches!(
        check_err("bad_if", bad_if),
        CheckError::DimensionMismatch { op: "if/else", .. }
    ));

    let bad_if_cond = r#"arcl 0.1.0
pub part p() { let x = if 5 m { 1 } else { 2 } }
"#;
    assert!(matches!(
        check_err("bad_if_cond", bad_if_cond),
        CheckError::TypeMismatch { .. }
    ));

    let bad_match = r#"arcl 0.1.0
pub enum E { X, Y }
pub part p(e: E) {
    let x = match e {
        .X => 1 m,
        .Y => 1 s,
    }
}
"#;
    assert!(matches!(
        check_err("bad_match", bad_match),
        CheckError::DimensionMismatch { op: "match", .. }
    ));

    let bad_pipe = r#"arcl 0.1.0
pub fn need_len(x: Length) -> Length { x }
pub part p() { let y = 5 kg |> need_len }
"#;
    assert!(matches!(
        check_err("bad_pipe", bad_pipe),
        CheckError::DimensionMismatch { op: "|>", .. }
    ));

    let bad_for_var = r#"arcl 0.1.0
pub part p() {
    let ys = for d in 1 m..=5 m { d + 1 kg }
}
"#;
    assert!(matches!(
        check_err("bad_for_var", bad_for_var),
        CheckError::DimensionMismatch { op: "+", .. }
    ));

    let bad_in = r#"arcl 0.1.0
pub part p() { invariant 1 kg in 1 m..=5 m }
"#;
    assert!(matches!(
        check_err("bad_in", bad_in),
        CheckError::DimensionMismatch { op: "in", .. }
    ));

    let bad_logic = r#"arcl 0.1.0
pub part p() { invariant 1 m && true }
"#;
    assert!(matches!(
        check_err("bad_logic", bad_logic),
        CheckError::TypeMismatch { .. }
    ));

    let bad_not = r#"arcl 0.1.0
pub part p() { invariant !5 m }
"#;
    assert!(matches!(
        check_err("bad_not", bad_not),
        CheckError::TypeMismatch { .. }
    ));

    let bad_neg = r#"arcl 0.1.0
pub part p() { let x = -true }
"#;
    assert!(matches!(
        check_err("bad_neg", bad_neg),
        CheckError::TypeMismatch { .. }
    ));

    let bad_bool_add = r#"arcl 0.1.0
pub part p() { let x = true + 1 }
"#;
    assert!(matches!(
        check_err("bad_bool_add", bad_bool_add),
        CheckError::TypeMismatch { .. }
    ));
}

#[test]
fn ports_contracts_refinements_layers_per_and_recursion() {
    let good_imported_ports = r#"arcl 0.1.0
use std.core.ports.{Duct, Rail}
pub part a() {
    port d_in: Duct
    port d_out: Duct
    connect d_in -> d_out
}
"#;
    check_ok("good_imported_ports", good_imported_ports);

    let bad_imported_mismatch = r#"arcl 0.1.0
use std.core.ports.{Duct, Rail}
pub part a() {
    port d_in: Duct
    port r_out: Rail
    connect d_in -> r_out
}
"#;
    assert!(matches!(
        check_err("bad_imported_mismatch", bad_imported_mismatch),
        CheckError::InvalidPortConnection { .. }
    ));

    let bad_unknown_port = r#"arcl 0.1.0
pub part a() {
    port p_in: GhostPort
}
"#;
    assert!(matches!(
        check_err("bad_unknown_port", bad_unknown_port),
        CheckError::UnresolvedSymbol { kind: "port", .. }
    ));

    let bad_per_str = r#"arcl 0.1.0
pub part a() {
    let x: Length = 1 mm per "NOT_A_NORM"
}
"#;
    assert!(matches!(
        check_err("bad_per_str", bad_per_str),
        CheckError::InvalidNormRef { .. }
    ));

    let bad_per_expr = r#"arcl 0.1.0
pub part a() {
    let x: Length = 1 mm per missing_std.clause("1.1")
}
"#;
    assert!(matches!(
        check_err("bad_per_expr", bad_per_expr),
        CheckError::InvalidNormRef { .. }
    ));

    let bad_ensures = r#"arcl 0.1.0
pub fn f(x: Length) -> Length
  ensures result > 0 kg {
    x
}
"#;
    assert!(matches!(
        check_err("bad_ensures", bad_ensures),
        CheckError::DimensionMismatch { op: ">", .. }
    ));

    let bad_where = r#"arcl 0.1.0
pub type BadLen = Length where self > 0 kg
"#;
    assert!(matches!(
        check_err("bad_where", bad_where),
        CheckError::DimensionMismatch { op: ">", .. }
    ));

    let bad_solve = r#"arcl 0.1.0
pub part p() {
    solve d: Length in 1 kg..5 kg
}
"#;
    assert!(matches!(
        check_err("bad_solve", bad_solve),
        CheckError::DimensionMismatch { op: "in", .. }
    ));

    let bad_prop_domain = r#"arcl 0.1.0
pub prop p(x: Length in 1 s..5 s) {
    x > 0 m
}
"#;
    assert!(matches!(
        check_err("bad_prop_domain", bad_prop_domain),
        CheckError::DimensionMismatch { op: "in", .. }
    ));

    let bad_layer_val = r#"arcl 0.1.0
trait T { x: Length }
layer L: T { x = 5 kg }
"#;
    assert!(matches!(
        check_err("bad_layer_val", bad_layer_val),
        CheckError::DimensionMismatch { op: "=", .. }
    ));

    let bad_layer_method = r#"arcl 0.1.0
trait T { fn f(x: Length) -> Length }
layer L: T {
    fn f(x: Length) -> Length { 5 kg }
}
"#;
    assert!(matches!(
        check_err("bad_layer_method", bad_layer_method),
        CheckError::DimensionMismatch { op: "return", .. }
    ));

    let bad_inv_body = r#"arcl 0.1.0
pub part p() { invariant 5 m }
"#;
    assert!(matches!(
        check_err("bad_inv_body", bad_inv_body),
        CheckError::TypeMismatch { .. }
    ));

    let unguarded_match = r#"arcl 0.1.0
pub enum E { Go, Stop }
pub part r(n: u32, e: E) {
    let x = match e {
        .Go => r { n: n - 1, e: .Stop },
        .Stop => 0,
    }
}
"#;
    assert!(matches!(
        check_err("unguarded_match", unguarded_match),
        CheckError::UnguardedRecursion { .. }
    ));

    let unguarded_for = r#"arcl 0.1.0
pub part r(n: u32) {
    let xs = for i in 1..3 { r { n: n - 1 } }
}
"#;
    assert!(matches!(
        check_err("unguarded_for", unguarded_for),
        CheckError::UnguardedRecursion { .. }
    ));

    let mutual_unguarded = r#"arcl 0.1.0
pub part a() { let x = b {} }
pub part b() { let y = a {} }
"#;
    assert!(matches!(
        check_err("mutual_unguarded", mutual_unguarded),
        CheckError::UnguardedRecursion { .. }
    ));

    let guarded_let_unwind = r#"arcl 0.1.0
pub part step(n: u32) {
    if n > 0 {
        let next_n = n - 1
        let child = step { n: next_n }
    }
}
"#;
    check_ok("guarded_let_unwind", guarded_let_unwind);
}

#[test]
fn new_arcl_010_features_check_and_reject_invalid() {
    let valid_100 = r#"arcl 0.1.0

pub unit bar = 1e5 Pa
pub(pkg) unit my_bar = 1e5 Pa
pub(pkg) part pkg_helper() {
    let p: Pressure = 2 my_bar
}

pub port FluidOut {
    domain: Fluid,
    dir: Out,
    effort: pressure,
    flow: mass_flow,
}

pub port FluidIn {
    domain: Fluid,
    dir: In,
    effort: pressure,
    flow: mass_flow,
}

pub trait Material {
    type Grade
    density: Density
    fn allow_stress(temp: Temp) -> Pressure {
        100 MPa
    }
}

pub fn clamp<Q>(val: Q, lo: Q, hi: Q) -> Q decreases val {
    val
}

pub part src_node() {
    port h: FluidOut
}

pub part sink_node() {
    port inp: FluidIn
}

pub part assembly(p_in: Pressure, re: f64, pair: (Length, Length)) {
    @budget(splits: 64)
    solve mach: Ratio in 1.0..5.0 guess 2.0
    eq p_in == 20 bar within 10 Pa
    minimize p_in where p_in > 0 Pa
    maximize p_in where p_in > 0 Pa
    let _helper = pkg_helper {}
    let (d1, d2) = pair
    let bore: Length = 40 mm (+0.025 / -0.000 mm)
    let p_bar: Pressure = p_in as bar
    let p_mybar: Pressure = p_in as my_bar
    let step_path: Text = r"C:\cad\pump.step"
    let normed: Length = 10 mm per ["NASA-STD-5012B:2019#4.2", "ASME BPVC VIII-1:2023#UG-27"]
    let s1 = src_node {}
    let a = sink_node {}
    let b = sink_node {}
    connect s1.h -> [a.inp, b.inp]
    join s1#bottom on a#top {
        preload = 18 kN
    }
    case MaxQ {
        let q: Pressure = 42 kPa
        invariant q < 50 kPa
    }
    sweep wall_t in 2 mm..8 mm step 0.5 mm {
        invariant wall_t >= 2 mm
    }
    let regime = match re {
        ..2300.0 => 0
        2300.0..=4000.0 => 1
        _ if re > 4000.0 => 2
        _ => 3
    }
    let _clamped = clamp(bore, 0 mm, 100 mm)
    let all_ok: Bool = forall x in 1 mm..5 mm { x > 0 mm }
    let any_ok: Bool = exists x in 1 mm..5 mm { x > 2 mm }
    invariant all_ok && any_ok && d1 + d2 >= 0 mm && p_bar == p_mybar && normed > 0 mm && regime >= 0
    invariant step_path == step_path
}

test "expected fail" expect_fail {
    invariant 1 == 2, "expected failure"
}
"#;
    let compiled = match compile_unit("v100", SemVer::new(0, 1, 0), &[("v100.arcl", valid_100)]) {
        Ok(u) => u,
        Err(err) => unreachable!("valid 100-feature fixture should compile: {err}"),
    };
    let exported: Vec<&str> = compiled
        .checked
        .symbols
        .iter()
        .filter(|s| s.is_pub)
        .map(|s| s.name.as_str())
        .collect();
    assert!(exported.contains(&"bar"));
    assert!(exported.contains(&"assembly"));
    assert!(!exported.contains(&"my_bar"));
    assert!(!exported.contains(&"pkg_helper"));

    let bad_cast = r#"arcl 0.1.0
pub part p() {
    let x = 40 mm as kg
}
"#;
    assert!(matches!(
        check_err("bad_cast", bad_cast),
        CheckError::DimensionMismatch {
            op: "as",
            lhs: Dims::LENGTH,
            rhs: Dims::MASS,
            ..
        }
    ));

    let bad_asym_upper = r#"arcl 0.1.0
pub part p() {
    let x = 40 mm (+0.025 kg / -0.000 mm)
}
"#;
    assert!(matches!(
        check_err("bad_asym_upper", bad_asym_upper),
        CheckError::DimensionMismatch {
            op: "+-",
            lhs: Dims::LENGTH,
            rhs: Dims::MASS,
            ..
        }
    ));

    let bad_asym_lower = r#"arcl 0.1.0
pub part p() {
    let x = 40 mm (+0.025 / -0.000 kg)
}
"#;
    assert!(matches!(
        check_err("bad_asym_lower", bad_asym_lower),
        CheckError::DimensionMismatch {
            op: "+-",
            lhs: Dims::LENGTH,
            rhs: Dims::MASS,
            ..
        }
    ));

    let bad_multi_per = r#"arcl 0.1.0
pub part p() {
    let x: Length = 10 mm per ["NASA-STD-5012B:2019#4.2", "INVALID"]
}
"#;
    assert!(matches!(
        check_err("bad_multi_per", bad_multi_per),
        CheckError::InvalidNormRef { ref citation, .. } if citation == "INVALID"
    ));

    let bad_sweep_step = r#"arcl 0.1.0
pub part p() {
    sweep wall_t in 2 mm..8 mm step 1 kg {
        invariant wall_t >= 2 mm
    }
}
"#;
    assert!(matches!(
        check_err("bad_sweep_step", bad_sweep_step),
        CheckError::DimensionMismatch { op: "step", .. }
    ));

    let bad_quantifier = r#"arcl 0.1.0
pub part p() {
    let q = forall x in 1 mm..5 mm { x }
}
"#;
    assert!(matches!(
        check_err("bad_quantifier", bad_quantifier),
        CheckError::TypeMismatch { .. }
    ));

    let bad_guard = r#"arcl 0.1.0
pub part p(n: u32) {
    let x = match n {
        1 if 5 mm => 1
        _ => 2
    }
}
"#;
    assert!(matches!(
        check_err("bad_guard", bad_guard),
        CheckError::TypeMismatch { .. }
    ));

    let bad_multi_connect = r#"arcl 0.1.0
pub port FOut {
    domain: Fluid,
    dir: Out,
    effort: pressure,
    flow: mass_flow,
}
pub port FIn {
    domain: Fluid,
    dir: In,
    effort: pressure,
    flow: mass_flow,
}
pub port EIn {
    domain: Electrical,
    dir: In,
    effort: voltage,
    flow: current,
}
pub part s() { port o: FOut }
pub part ok_t() { port i: FIn }
pub part bad_t() { port i: EIn }
pub part top() {
    let a = s {}
    let b = ok_t {}
    let c = bad_t {}
    connect a.o -> [b.i, c.i]
}
"#;
    assert!(matches!(
        check_err("bad_multi_connect", bad_multi_connect),
        CheckError::InvalidPortConnection { .. }
    ));
}
