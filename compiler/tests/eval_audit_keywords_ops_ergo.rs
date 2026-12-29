use arc_compiler::eval::{EvalConfig, EvalError, Value, eval_expr_source, eval_part_source};
use arc_kernel::units::Dims;

fn eval_ok(file_src: &str, expr_src: &str) -> Value {
    let cfg = EvalConfig::default();
    match eval_expr_source(file_src, expr_src, &cfg) {
        Ok(val) => val,
        Err(err) => {
            unreachable!("unexpected eval error for '{expr_src}': {err}");
        }
    }
}

fn eval_err(file_src: &str, expr_src: &str) -> EvalError {
    let cfg = EvalConfig::default();
    match eval_expr_source(file_src, expr_src, &cfg) {
        Ok(val) => {
            unreachable!("expected error for '{expr_src}', got {val:?}");
        }
        Err(err) => err,
    }
}

fn assert_qty(val: &Value, expected_base: f64, expected_dims: Dims, eps: f64) {
    assert!(
        matches!(val, Value::Qty(q) if (q.base - expected_base).abs() <= eps && q.dims == expected_dims),
        "expected Qty({expected_base}, {expected_dims:?}), got {val:?}"
    );
}

#[test]
fn polymorphic_linear_zero_comparisons_and_arithmetic() {
    let empty = "arcl 0.1.0\n";
    assert_eq!(eval_ok(empty, "0 N == 0"), Value::Bool(true));
    assert_eq!(eval_ok(empty, "0 == 0 N"), Value::Bool(true));
    assert_eq!(eval_ok(empty, "10 N == 0"), Value::Bool(false));
    assert_eq!(eval_ok(empty, "10 N != 0"), Value::Bool(true));
    assert_eq!(eval_ok(empty, "10 N >= 0"), Value::Bool(true));
    assert_eq!(eval_ok(empty, "0 <= 10 N"), Value::Bool(true));
    assert_eq!(eval_ok(empty, "-5 N < 0"), Value::Bool(true));
    assert_eq!(eval_ok(empty, "0 > -5 N"), Value::Bool(true));

    assert_qty(&eval_ok(empty, "12 N + 0"), 12.0, Dims::FORCE, 1e-12);
    assert_qty(&eval_ok(empty, "0 + 12 N"), 12.0, Dims::FORCE, 1e-12);
    assert_qty(&eval_ok(empty, "12 N - 0"), 12.0, Dims::FORCE, 1e-12);
    assert_qty(&eval_ok(empty, "0 - 12 N"), -12.0, Dims::FORCE, 1e-12);

    assert!(matches!(eval_err(empty, "20 degC == 0"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "0 == 20 degC"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "20 degC >= 0"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "20 degC + 0"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "0 - 20 degC"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "0 K == 0"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "10 N == 1"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "10 N >= 5"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "10 N + 1"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "10 N - 1"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "1 - 10 N"), EvalError::Unit(_)));
}

#[test]
fn factored_units_scale_ranges_lists_and_nested_coords() {
    let empty = "arcl 0.1.0\n";
    let flow = eval_ok(empty, "38..46 kg/s");
    assert!(matches!(
        flow,
        Value::Range {
            lo,
            hi,
            inclusive: false,
            dims: Some(Dims::MASS_FLOW),
        } if (lo - 38.0).abs() < 1e-12 && (hi - 46.0).abs() < 1e-12
    ));
    assert_eq!(eval_ok(empty, "40 kg/s in 38..46 kg/s"), Value::Bool(true));
    assert_eq!(eval_ok(empty, "46 kg/s in 38..46 kg/s"), Value::Bool(false));
    assert_eq!(eval_ok(empty, "46 kg/s in 38..=46 kg/s"), Value::Bool(true));
    assert!(matches!(
        eval_err(empty, "40 m in 38..46 kg/s"),
        EvalError::Unit(_)
    ));

    let flat = eval_ok(empty, "[0, 20, 80] mm");
    match flat {
        Value::List(items) => {
            assert_eq!(items.len(), 3);
            if let [a, b, c] = items.as_slice() {
                assert_qty(a, 0.0, Dims::LENGTH, 1e-12);
                assert_qty(b, 0.02, Dims::LENGTH, 1e-12);
                assert_qty(c, 0.08, Dims::LENGTH, 1e-12);
            } else {
                unreachable!("expected 3 items");
            }
        }
        other => unreachable!("expected list, got {other:?}"),
    }

    let nested = eval_ok(empty, "[[0, 0], [60, 0], [0, 60]] mm");
    match nested {
        Value::List(rows) => {
            assert_eq!(rows.len(), 3);
            if let [
                Value::List(r0),
                Value::List(r1),
                Value::List(r2),
            ] = rows.as_slice()
                && let ([x0, y0], [x1, y1], [x2, y2]) =
                    (r0.as_slice(), r1.as_slice(), r2.as_slice())
            {
                assert_qty(x0, 0.0, Dims::LENGTH, 1e-12);
                assert_qty(y0, 0.0, Dims::LENGTH, 1e-12);
                assert_qty(x1, 0.06, Dims::LENGTH, 1e-12);
                assert_qty(y1, 0.0, Dims::LENGTH, 1e-12);
                assert_qty(x2, 0.0, Dims::LENGTH, 1e-12);
                assert_qty(y2, 0.06, Dims::LENGTH, 1e-12);
            } else {
                unreachable!("expected 3x2 coordinate list");
            }
        }
        other => unreachable!("expected nested list, got {other:?}"),
    }
}

#[test]
fn grouped_join_and_inline_placed_expr_evaluate() {
    let src = r#"//! Ergonomic syntax eval fixture.
arcl 0.1.0

part ring(tall: Length) {
    height = tall
}

part sleeve() {
    od = 40 mm
}

part housing() {
    body = sleeve()
    seal = ring(tall: 2.5 mm) on body#groove_1
    join on body#start {
        ring(tall: 2.5 mm) { align = 0 }
        sleeve()
    }
    seal_h = seal.height
    flow = 38..46 kg/s
    pts = [[0, 0], [60, 0], [0, 60]] mm
    eq_ok = seal_h - 2.5 mm == 0
}
"#;
    let res = eval_part_source(src, "housing", &[], &EvalConfig::default());
    let part = match res {
        Ok(p) => p,
        Err(err) => unreachable!("housing eval failed: {err}"),
    };
    if let Some(h) = part.fields.get("seal_h") {
        assert_qty(h, 0.0025, Dims::LENGTH, 1e-12);
    } else {
        unreachable!("missing seal_h field");
    }
    assert_eq!(part.fields.get("eq_ok"), Some(&Value::Bool(true)));
    assert!(matches!(
        part.fields.get("flow"),
        Some(Value::Range {
            lo,
            hi,
            inclusive: false,
            dims: Some(Dims::MASS_FLOW),
        }) if (*lo - 38.0).abs() < 1e-12 && (*hi - 46.0).abs() < 1e-12
    ));
    assert!(matches!(
        part.fields.get("pts"),
        Some(Value::List(rows)) if rows.len() == 3
    ));
}

#[test]
fn exact_rationals_and_rational_powers() {
    let empty = "arcl 0.1.0\n";
    assert_eq!(
        eval_ok(empty, "10 / 3"),
        Value::Rational { num: 10, den: 3 }
    );
    assert_eq!(
        eval_ok(empty, "-10 / -3"),
        Value::Rational { num: 10, den: 3 }
    );
    assert_eq!(
        eval_ok(empty, "10 / -3"),
        Value::Rational { num: -10, den: 3 }
    );
    assert_eq!(
        eval_ok(empty, "20 / 6"),
        Value::Rational { num: 10, den: 3 }
    );
    assert_eq!(eval_ok(empty, "10 / 3 == 20 / 6"), Value::Bool(true));
    assert_eq!(eval_ok(empty, "1 / 3 + 2 / 3"), Value::Int(1));
    assert_eq!(eval_ok(empty, "1 / 3 + 2 / 3 == 1"), Value::Bool(true));
    assert_eq!(
        eval_ok(empty, "5 / 6 - 1 / 2"),
        Value::Rational { num: 1, den: 3 }
    );
    assert_eq!(
        eval_ok(empty, "(2 / 3) * (9 / 4)"),
        Value::Rational { num: 3, den: 2 }
    );
    assert_eq!(
        eval_ok(empty, "(2 / 3) / (4 / 9)"),
        Value::Rational { num: 3, den: 2 }
    );
    assert_eq!(
        eval_ok(empty, "-(1 / 3)"),
        Value::Rational { num: -1, den: 3 }
    );
    assert_eq!(eval_ok(empty, "1 / 3 < 1 / 2"), Value::Bool(true));
    assert_eq!(eval_ok(empty, "1 / 2 == 0.5"), Value::Bool(true));
    assert_eq!(
        eval_ok(empty, "(2 / 3) ^ 2"),
        Value::Rational { num: 4, den: 9 }
    );
    assert_eq!(
        eval_ok(empty, "(2 / 3) ^ -2"),
        Value::Rational { num: 9, den: 4 }
    );
    assert_eq!(eval_ok(empty, "floor(10 / 3)"), Value::Int(3));
    assert_eq!(eval_ok(empty, "floor(-1 / 3)"), Value::Int(-1));
    assert_eq!(eval_ok(empty, "ceil(10 / 3)"), Value::Int(4));
    assert_eq!(eval_ok(empty, "ceil(-1 / 3)"), Value::Int(0));
    assert_eq!(eval_ok(empty, "round(10 / 3)"), Value::Int(3));
    assert_eq!(eval_ok(empty, "round(11 / 3)"), Value::Int(4));
    assert_eq!(
        eval_ok(empty, "abs(-7 / 3)"),
        Value::Rational { num: 7, den: 3 }
    );

    let expected_pow = (120.0_f64 / 26.0_f64).powf(10.0_f64 / 3.0_f64);
    assert_qty(
        &eval_ok(empty, "(120 / 26) ^ (10 / 3)"),
        expected_pow,
        Dims::DIMENSIONLESS,
        1e-9,
    );
    assert_qty(
        &eval_ok(empty, "(120 kN / 26 kN) ^ (10 / 3)"),
        expected_pow,
        Dims::DIMENSIONLESS,
        1e-9,
    );
    assert_qty(&eval_ok(empty, "(8 m^3) ^ (1 / 3)"), 2.0, Dims::LENGTH, 1e-12);
    assert_qty(
        &eval_ok(empty, "(-8 m^3) ^ (1 / 3)"),
        -2.0,
        Dims::LENGTH,
        1e-12,
    );
    assert_eq!(eval_ok(empty, "(8 m^3) ^ (1 / 3) == 2 m"), Value::Bool(true));
    assert!(matches!(
        eval_ok(empty, "(9 +- 0) ^ (1 / 2)"),
        Value::Interval(iv) if (iv.lo() - 3.0).abs() < 1e-12 && (iv.hi() - 3.0).abs() < 1e-12
    ));
    assert!(matches!(
        eval_ok(empty, "(8 +- 0) ^ (1 / 3)"),
        Value::Interval(iv) if (iv.lo() - 2.0).abs() < 1e-12 && (iv.hi() - 2.0).abs() < 1e-12
    ));
    assert_eq!(
        eval_ok(empty, "(1 / 2) in 0..1"),
        Value::Bool(true)
    );
    assert_qty(
        &eval_ok(empty, "(1 / 2) * 1 mm"),
        0.0005,
        Dims::LENGTH,
        1e-12,
    );
    match eval_ok(empty, "[1 / 2, 3 / 2] mm") {
        Value::List(items) => {
            if let [a, b] = items.as_slice() {
                assert_qty(a, 0.0005, Dims::LENGTH, 1e-12);
                assert_qty(b, 0.0015, Dims::LENGTH, 1e-12);
            } else {
                unreachable!("expected 2 items");
            }
        }
        other => unreachable!("expected list, got {other:?}"),
    }
}

#[test]
fn builtin_constants_and_si8_math_functions() {
    let empty = "arcl 0.1.0\n";
    let pi = core::f64::consts::PI;
    let tau = core::f64::consts::TAU;
    let e = core::f64::consts::E;

    assert_qty(&eval_ok(empty, "pi"), pi, Dims::DIMENSIONLESS, 1e-15);
    assert_qty(&eval_ok(empty, "PI"), pi, Dims::DIMENSIONLESS, 1e-15);
    assert_qty(&eval_ok(empty, "Pi"), pi, Dims::DIMENSIONLESS, 1e-15);
    assert_qty(&eval_ok(empty, "tau"), tau, Dims::DIMENSIONLESS, 1e-15);
    assert_qty(&eval_ok(empty, "TAU"), tau, Dims::DIMENSIONLESS, 1e-15);
    assert_qty(&eval_ok(empty, "Tau"), tau, Dims::DIMENSIONLESS, 1e-15);
    assert_qty(&eval_ok(empty, "e"), e, Dims::DIMENSIONLESS, 1e-15);
    assert_qty(&eval_ok(empty, "E"), e, Dims::DIMENSIONLESS, 1e-15);
    assert_eq!(eval_ok(empty, "tau == 2 * pi"), Value::Bool(true));

    assert_qty(
        &eval_ok(empty, "cos(16.2 deg)"),
        16.2_f64.to_radians().cos(),
        Dims::DIMENSIONLESS,
        1e-12,
    );
    assert_qty(
        &eval_ok(empty, "sin(30 deg)"),
        0.5,
        Dims::DIMENSIONLESS,
        1e-12,
    );
    assert_qty(
        &eval_ok(empty, "tan(45 deg)"),
        1.0,
        Dims::DIMENSIONLESS,
        1e-12,
    );
    assert_qty(
        &eval_ok(empty, "asin(0.5)"),
        0.5_f64.asin(),
        Dims::ANGLE,
        1e-12,
    );
    assert_qty(
        &eval_ok(empty, "acos(0.5)"),
        0.5_f64.acos(),
        Dims::ANGLE,
        1e-12,
    );
    assert_qty(
        &eval_ok(empty, "atan(1)"),
        pi / 4.0,
        Dims::ANGLE,
        1e-12,
    );
    assert_qty(
        &eval_ok(empty, "atan2(30 mm, 40 mm)"),
        30.0_f64.atan2(40.0),
        Dims::ANGLE,
        1e-12,
    );
    assert_qty(
        &eval_ok(empty, "sinh(0.5)"),
        0.5_f64.sinh(),
        Dims::DIMENSIONLESS,
        1e-12,
    );
    assert_qty(
        &eval_ok(empty, "cosh(0.5)"),
        0.5_f64.cosh(),
        Dims::DIMENSIONLESS,
        1e-12,
    );
    assert_qty(
        &eval_ok(empty, "tanh(0.5)"),
        0.5_f64.tanh(),
        Dims::DIMENSIONLESS,
        1e-12,
    );
    assert_qty(&eval_ok(empty, "ln(e)"), 1.0, Dims::DIMENSIONLESS, 1e-12);
    assert_qty(
        &eval_ok(empty, "log10(100)"),
        2.0,
        Dims::DIMENSIONLESS,
        1e-12,
    );
    assert_qty(&eval_ok(empty, "exp(1)"), e, Dims::DIMENSIONLESS, 1e-12);
    assert_qty(&eval_ok(empty, "sqrt(4 m^2)"), 2.0, Dims::LENGTH, 1e-12);
    assert_qty(&eval_ok(empty, "cbrt(27 m^3)"), 3.0, Dims::LENGTH, 1e-12);
    assert_eq!(eval_ok(empty, "cbrt(27 m^3) == 3 m"), Value::Bool(true));
    assert_qty(&eval_ok(empty, "cbrt(-8 m^3)"), -2.0, Dims::LENGTH, 1e-12);
    assert_qty(
        &eval_ok(empty, "hypot(30 mm, 40 mm)"),
        0.05,
        Dims::LENGTH,
        1e-12,
    );
    assert_eq!(
        eval_ok(empty, "hypot(30 mm, 40 mm) == 50 mm"),
        Value::Bool(true)
    );
    assert_eq!(
        eval_ok(empty, "clamp(15 mm, 10 mm, 20 mm) == 15 mm"),
        Value::Bool(true)
    );
    assert_eq!(
        eval_ok(empty, "clamp(5 mm, 10 mm, 20 mm) == 10 mm"),
        Value::Bool(true)
    );
    assert_eq!(
        eval_ok(empty, "clamp(25 mm, 10 mm, 20 mm) == 20 mm"),
        Value::Bool(true)
    );
    assert_qty(&eval_ok(empty, "floor(1.9 m)"), 1.0, Dims::LENGTH, 1e-12);
    assert_qty(&eval_ok(empty, "ceil(1.1 m)"), 2.0, Dims::LENGTH, 1e-12);
    assert_qty(&eval_ok(empty, "round(1.6 m)"), 2.0, Dims::LENGTH, 1e-12);
    assert_qty(&eval_ok(empty, "30 deg |> sin"), 0.5, Dims::DIMENSIONLESS, 1e-12);

    assert!(matches!(eval_err(empty, "sin(5 mm)"), EvalError::Unit(_)));
    assert!(matches!(
        eval_err(empty, "atan2(5 mm, 3 kg)"),
        EvalError::Unit(_)
    ));
    assert!(matches!(
        eval_err(empty, "asin(2)"),
        EvalError::InvalidOperator { op: "asin" }
    ));
    assert!(matches!(
        eval_err(empty, "acos(-1.5)"),
        EvalError::InvalidOperator { op: "acos" }
    ));
    assert!(matches!(
        eval_err(empty, "ln(0)"),
        EvalError::InvalidOperator { op: "ln" }
    ));
    assert!(matches!(
        eval_err(empty, "log10(-10)"),
        EvalError::InvalidOperator { op: "log10" }
    ));
    assert!(matches!(
        eval_err(empty, "floor(20 degC)"),
        EvalError::Unit(_)
    ));
    assert!(matches!(
        eval_err(empty, "ceil(20 degC)"),
        EvalError::Unit(_)
    ));
    assert!(matches!(
        eval_err(empty, "round(20 degC)"),
        EvalError::Unit(_)
    ));
    assert!(matches!(
        eval_err(empty, "hypot(3 mm, 4 s)"),
        EvalError::Unit(_)
    ));
}
