use arc_compiler::air::SemVer;
use arc_compiler::check::{CheckError, compile_unit};
use arc_kernel::units::Dims;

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
fn polymorphic_linear_zero_allows_linear_and_rejects_temp_and_nonzero() {
    let ok_src = r#"//! Linear zero checks.
arcl 0.1.0

pub part beam(torque: Torque, load: Force = 0, span_len: Length = 0.0) {
    let f: Force = 0
    let z: Length = -0
    let residual: Force = f + 0
    let mirrored: Torque = 0 - torque
    eq residual == 0
    eq 0 == load
    solve balance: Force in 0 N..100 N guess 0
    invariant torque >= 0
    invariant 0 <= torque
    invariant f == 0 && z == 0 m && span_len >= 0 && mirrored <= 0
    invariant (load - 0) == 0 && (0 + load) == 0
}
"#;
    check_ok("linear_zero_ok", ok_src);

    let bad_temp_eq = r#"arcl 0.1.0
pub part heater(temp: Temperature) {
    invariant temp == 0
}
"#;
    assert!(matches!(
        check_err("bad_temp_eq", bad_temp_eq),
        CheckError::DimensionMismatch {
            op: "==",
            lhs: Dims::TEMPERATURE,
            rhs: Dims::DIMENSIONLESS,
            ..
        }
    ));

    let bad_temp_let = r#"arcl 0.1.0
pub part heater() {
    let t: Temperature = 0
}
"#;
    assert!(matches!(
        check_err("bad_temp_let", bad_temp_let),
        CheckError::DimensionMismatch {
            op: "=",
            lhs: Dims::TEMPERATURE,
            rhs: Dims::DIMENSIONLESS,
            ..
        }
    ));

    let bad_temp_default = r#"arcl 0.1.0
pub part heater(t: Temp = 0) {
    invariant t > 0 K
}
"#;
    assert!(matches!(
        check_err("bad_temp_default", bad_temp_default),
        CheckError::DimensionMismatch {
            op: "=",
            lhs: Dims::TEMPERATURE,
            rhs: Dims::DIMENSIONLESS,
            ..
        }
    ));

    let bad_temp_add = r#"arcl 0.1.0
pub part heater(t: Temperature) {
    let t2 = t + 0
}
"#;
    assert!(matches!(
        check_err("bad_temp_add", bad_temp_add),
        CheckError::DimensionMismatch {
            op: "+",
            lhs: Dims::TEMPERATURE,
            rhs: Dims::DIMENSIONLESS,
            ..
        }
    ));

    let bad_nonzero_let = r#"arcl 0.1.0
pub part shaft() {
    let d: Length = 40
}
"#;
    assert!(matches!(
        check_err("bad_nonzero_let", bad_nonzero_let),
        CheckError::DimensionMismatch {
            op: "=",
            lhs: Dims::LENGTH,
            rhs: Dims::DIMENSIONLESS,
            ..
        }
    ));

    let bad_nonzero_cmp = r#"arcl 0.1.0
pub part shaft(torque: Torque) {
    invariant torque >= 5
}
"#;
    assert!(matches!(
        check_err("bad_nonzero_cmp", bad_nonzero_cmp),
        CheckError::DimensionMismatch {
            op: ">=",
            lhs: Dims::TORQUE,
            rhs: Dims::DIMENSIONLESS,
            ..
        }
    ));

    let bad_nonzero_eq = r#"arcl 0.1.0
pub part shaft(residual: Force) {
    eq residual == 1
}
"#;
    assert!(matches!(
        check_err("bad_nonzero_eq", bad_nonzero_eq),
        CheckError::DimensionMismatch {
            op: "==",
            lhs: Dims::FORCE,
            rhs: Dims::DIMENSIONLESS,
            ..
        }
    ));

    let bad_nonzero_add = r#"arcl 0.1.0
pub part shaft(f: Force) {
    let f2 = f + 1
}
"#;
    assert!(matches!(
        check_err("bad_nonzero_add", bad_nonzero_add),
        CheckError::DimensionMismatch {
            op: "+",
            lhs: Dims::FORCE,
            rhs: Dims::DIMENSIONLESS,
            ..
        }
    ));
}

#[test]
fn factored_units_propagate_through_ranges_and_nested_lists() {
    let ok_src = r#"//! Factored unit propagation.
arcl 0.1.0

pub part nozzle() {
    let flow = 38..46 kg/s
    let offsets = [0, 20, 80] mm
    let pts = [[0, 0], [60, 0], [0, 60]] mm
    let first: Length = offsets[0]
    let corner_x: Length = pts[1][0]
    invariant 40 kg/s in flow
    invariant first + 1 mm == 1 mm
    invariant corner_x == 60 mm
}
"#;
    check_ok("factored_ok", ok_src);

    let bad_range_member = r#"arcl 0.1.0
pub part nozzle() {
    let flow = 38..46 kg/s
    invariant 40 m in flow
}
"#;
    assert!(matches!(
        check_err("bad_range_member", bad_range_member),
        CheckError::DimensionMismatch {
            op: "in",
            lhs: Dims::LENGTH,
            rhs: Dims::MASS_FLOW,
            ..
        }
    ));

    let bad_list_elem = r#"arcl 0.1.0
pub part nozzle() {
    let offsets = [0, 20, 80] mm
    let bad = offsets[0] + 1 kg
}
"#;
    assert!(matches!(
        check_err("bad_list_elem", bad_list_elem),
        CheckError::DimensionMismatch {
            op: "+",
            lhs: Dims::LENGTH,
            rhs: Dims::MASS,
            ..
        }
    ));

    let bad_nested_elem = r#"arcl 0.1.0
pub part nozzle() {
    let pts = [[0, 0], [60, 0], [0, 60]] mm
    let bad = pts[1][0] + 1 s
}
"#;
    assert!(matches!(
        check_err("bad_nested_elem", bad_nested_elem),
        CheckError::DimensionMismatch {
            op: "+",
            lhs: Dims::LENGTH,
            rhs: Dims::TIME,
            ..
        }
    ));

    let bad_factored_unit_kind = r#"arcl 0.1.0
pub part nozzle() {
    let bad = ["a", "b"] mm
}
"#;
    assert!(matches!(
        check_err("bad_factored_unit_kind", bad_factored_unit_kind),
        CheckError::TypeMismatch { .. }
    ));
}

#[test]
fn grouped_join_and_inline_placed_expr_typecheck() {
    let ok_src = r#"//! Grouped join and inline placement.
arcl 0.1.0

pub part ring(tall: Length) {
    invariant tall > 0 mm
}

pub part sleeve() {
    invariant true
}

pub part housing() {
    let body = sleeve {}
    let seal = ring(tall: 2.5 mm) on body#groove_1
    join on body#start {
        ring(tall: 2.5 mm) { align = 0 }
        sleeve {}
    }
    let _check: ring = seal
}
"#;
    check_ok("join_placed_ok", ok_src);

    let bad_placed_option = r#"arcl 0.1.0
pub part ring(tall: Length) {
    invariant tall > 0 mm
}
pub part sleeve() {
    invariant true
}
pub part housing() {
    let body = sleeve {}
    let seal = ring(tall: 2.5 mm) on body#groove_1 {
        offset = 1 m + 1 kg
    }
}
"#;
    assert!(matches!(
        check_err("bad_placed_option", bad_placed_option),
        CheckError::DimensionMismatch {
            op: "+",
            lhs: Dims::LENGTH,
            rhs: Dims::MASS,
            ..
        }
    ));

    let bad_join_entry_option = r#"arcl 0.1.0
pub part ring(tall: Length) {
    invariant tall > 0 mm
}
pub part sleeve() {
    invariant true
}
pub part housing() {
    let body = sleeve {}
    join on body#start {
        ring(tall: 2.5 mm) { preload = 1 N + 1 m }
    }
}
"#;
    assert!(matches!(
        check_err("bad_join_entry_option", bad_join_entry_option),
        CheckError::DimensionMismatch {
            op: "+",
            lhs: Dims::FORCE,
            rhs: Dims::LENGTH,
            ..
        }
    ));
}

#[test]
fn math_constants_builtins_and_rational_exponents_typecheck() {
    let ok_src = r#"//! Math constants and SI-8 math builtins.
arcl 0.1.0

pub part calc() {
    let c1 = pi
    let c2 = PI
    let c3 = Pi
    let c4 = tau
    let c5 = TAU
    let c6 = Tau
    let c7 = e
    let c8 = E
    let s: Ratio = sin(30 deg)
    let c: Ratio = cos(16.2 deg)
    let t: Ratio = tan(pi / 4)
    let a1: Angle = asin(0.5)
    let a2: Angle = acos(0.5)
    let a3: Angle = atan(1)
    let a4: Angle = atan2(30 mm, 40 mm)
    let a5: Angle = atan2(10 mm, 0)
    let h1: Ratio = sinh(0.2)
    let h2: Ratio = cosh(0.2)
    let h3: Ratio = tanh(0.2)
    let l1: Ratio = ln(e)
    let l2: Ratio = log10(100)
    let e1: Ratio = exp(1)
    let r1: Length = sqrt(4 m^2)
    let r2: Length = cbrt(27 m^3)
    let r3: Length = (8 m^3) ^ (1 / 3)
    let p1: Ratio = (120 kN / 26 kN) ^ (10 / 3)
    let p2 = (120 / 26) ^ (10 / 3)
    let k1: Length = abs(-5 mm)
    let k2: Length = floor(1.7 m)
    let k3: Length = ceil(1.2 m)
    let k4: Length = round(1.5 m)
    let m1: Length = min(10 mm, 20 mm)
    let m2: Length = max(10 mm, 20 mm)
    let m3: Length = clamp(15 mm, 10 mm, 20 mm)
    let m4: Length = hypot(30 mm, 40 mm)
    let piped_s: Ratio = 30 deg |> sin
    let piped_c: Length = 15 mm |> clamp(10 mm, 20 mm)
    invariant c4 == 2 * c1 && c1 == c2 && c2 == c3 && c4 == c5 && c5 == c6 && c7 == c8
    invariant s + c + t + h1 + h2 + h3 + l1 + l2 + e1 + p1 + piped_s >= 0
    invariant a1 + a2 + a3 + a4 + a5 >= 0 rad
    invariant r1 + r2 + r3 + k1 + k2 + k3 + k4 + m1 + m2 + m3 + m4 + piped_c >= 0 m
    invariant p2 >= 0
}
"#;
    check_ok("math_builtins_ok", ok_src);

    let bad_sin = r#"arcl 0.1.0
pub part bad() {
    let x = sin(5 mm)
}
"#;
    assert!(matches!(
        check_err("bad_sin", bad_sin),
        CheckError::DimensionMismatch {
            op: "sin",
            lhs: Dims::LENGTH,
            rhs: Dims::ANGLE,
            ..
        }
    ));

    let bad_atan2 = r#"arcl 0.1.0
pub part bad() {
    let x = atan2(5 mm, 3 kg)
}
"#;
    assert!(matches!(
        check_err("bad_atan2", bad_atan2),
        CheckError::DimensionMismatch {
            op: "atan2",
            lhs: Dims::LENGTH,
            rhs: Dims::MASS,
            ..
        }
    ));

    let bad_ln = r#"arcl 0.1.0
pub part bad() {
    let x = ln(5 m)
}
"#;
    assert!(matches!(
        check_err("bad_ln", bad_ln),
        CheckError::DimensionMismatch {
            op: "ln",
            lhs: Dims::LENGTH,
            rhs: Dims::DIMENSIONLESS,
            ..
        }
    ));

    let bad_asin = r#"arcl 0.1.0
pub part bad() {
    let x = asin(1 rad)
}
"#;
    assert!(matches!(
        check_err("bad_asin", bad_asin),
        CheckError::DimensionMismatch {
            op: "asin",
            lhs: Dims::ANGLE,
            rhs: Dims::DIMENSIONLESS,
            ..
        }
    ));

    let bad_hypot = r#"arcl 0.1.0
pub part bad() {
    let x = hypot(3 mm, 4 s)
}
"#;
    assert!(matches!(
        check_err("bad_hypot", bad_hypot),
        CheckError::DimensionMismatch {
            op: "hypot",
            lhs: Dims::LENGTH,
            rhs: Dims::TIME,
            ..
        }
    ));

    let bad_clamp = r#"arcl 0.1.0
pub part bad() {
    let x = clamp(15 mm, 10 mm, 20 kg)
}
"#;
    assert!(matches!(
        check_err("bad_clamp", bad_clamp),
        CheckError::DimensionMismatch {
            op: "clamp",
            lhs: Dims::LENGTH,
            rhs: Dims::MASS,
            ..
        }
    ));

    let bad_sqrt = r#"arcl 0.1.0
pub part bad() {
    let x = sqrt(5 m^(1/2))
}
"#;
    assert!(matches!(
        check_err("bad_sqrt", bad_sqrt),
        CheckError::UnknownUnit { .. }
    ));

    let bad_rat_pow = r#"arcl 0.1.0
pub part bad() {
    let x = (8 m) ^ (1 / 4)
}
"#;
    assert!(matches!(
        check_err("bad_rat_pow", bad_rat_pow),
        CheckError::UnknownUnit { .. }
    ));
}

#[test]
fn hex_literals_supported_in_zero_check_exponents_and_termination() {
    let ok_src = r#"arcl 0.1.0

pub part hex_stage(count: u32) {
    let z: Length = 1 m + 0x0
    let z2: Length = 1 m + 0X0_0
    let area: Area = (2 m) ^ 0x2
    let inv: f64 = 0x10
    if count > 0x0 {
        let next = hex_stage(count - 0x1)
    }
    invariant z > 0x0 && z2 > 0x0 && area > 0 m^2 && inv > 0
}
"#;
    check_ok("hex_ok", ok_src);

    let bad_zero = r#"arcl 0.1.0

pub part bad_hex_add() {
    let x: Length = 1 m + 0x1
}
"#;
    assert!(matches!(
        check_err("bad_hex_add", bad_zero),
        CheckError::DimensionMismatch {
            op: "+",
            lhs: Dims::LENGTH,
            rhs: Dims::DIMENSIONLESS,
            ..
        }
    ));

    let bad_term = r#"arcl 0.1.0

pub part bad_hex_rec(count: u32) {
    if count > 0x0 {
        let next = bad_hex_rec(count - 0x0)
    }
}
"#;
    assert!(matches!(
        check_err("bad_hex_rec", bad_term),
        CheckError::NonDecreasingRecursion { ref part, .. } if part == "bad_hex_rec"
    ));
}
