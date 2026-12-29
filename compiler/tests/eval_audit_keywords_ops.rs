use arc_compiler::eval::{EvalConfig, EvalError, Value, eval_expr_source, eval_part_source};
use arc_kernel::units::Dims;

fn eval_ok(file_src: &str, expr_src: &str) -> Value {
    let cfg = EvalConfig::default();
    match eval_expr_source(file_src, expr_src, &cfg) {
        Ok(val) => val,
        Err(err) => {
            assert_eq!(err.to_string(), "", "unexpected eval error for '{expr_src}': {err}");
            Value::Bool(false)
        }
    }
}

fn eval_err(file_src: &str, expr_src: &str) -> EvalError {
    let cfg = EvalConfig::default();
    match eval_expr_source(file_src, expr_src, &cfg) {
        Ok(val) => {
            assert_eq!(format!("{val:?}"), "", "expected error for '{expr_src}', got {val:?}");
            EvalError::EmptyPath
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
fn short_circuit_boolean_and_unary_ops() {
    let empty = "arcl 0.1.0\n";
    let src = r#"
arcl 0.1.0

fn safe_div_check(denom: Int) -> Bool {
    denom != 0 && 10 / denom > 1
}

fn safe_or_check(flag: Bool) -> Bool {
    flag || (1 / 0 > 0)
}
"#;
    assert_eq!(eval_ok(src, "safe_div_check(0)"), Value::Bool(false));
    assert_eq!(eval_ok(src, "safe_div_check(2)"), Value::Bool(true));
    assert_eq!(eval_ok(src, "safe_div_check(20)"), Value::Bool(false));
    assert_eq!(eval_ok(src, "safe_or_check(true)"), Value::Bool(true));
    assert!(matches!(eval_err(src, "safe_or_check(false)"), EvalError::DivisionByZero));
    assert_eq!(eval_ok(empty, "false && (1 / 0 > 0)"), Value::Bool(false));
    assert_eq!(eval_ok(empty, "true || (1 / 0 > 0)"), Value::Bool(true));
    assert!(matches!(eval_err(empty, "1 && true"), EvalError::TypeMismatch { .. }));
    assert!(matches!(eval_err(empty, "true && 1"), EvalError::TypeMismatch { .. }));
    assert!(matches!(eval_err(empty, "0 || true"), EvalError::TypeMismatch { .. }));
    assert!(matches!(eval_err(empty, "false || 0"), EvalError::TypeMismatch { .. }));

    assert_eq!(eval_ok(empty, "!true"), Value::Bool(false));
    assert_eq!(eval_ok(empty, "!false"), Value::Bool(true));
    assert!(matches!(eval_err(empty, "!1"), EvalError::InvalidOperator { op: "!" }));
    assert!(matches!(eval_err(empty, "!\"hi\""), EvalError::InvalidOperator { op: "!" }));

    assert_eq!(eval_ok(empty, "-42"), Value::Int(-42));
    assert_qty(&eval_ok(empty, "-(5 m)"), -5.0, Dims::LENGTH, 1e-12);
    assert!(matches!(
        eval_ok(empty, "-(10 +- 2)"),
        Value::Interval(iv) if (iv.lo() - (-12.0)).abs() < 1e-12 && (iv.hi() - (-8.0)).abs() < 1e-12
    ));
    assert!(matches!(eval_err(empty, "-(20 degC)"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "-true"), EvalError::InvalidOperator { op: "-" }));
}

#[test]
fn arithmetic_div_zero_and_non_finite_guards() {
    let empty = "arcl 0.1.0\n";
    assert_eq!(eval_ok(empty, "2 + 3 * 4"), Value::Int(14));
    assert_eq!(eval_ok(empty, "10 - 3"), Value::Int(7));
    assert_eq!(eval_ok(empty, "10 / 2"), Value::Int(5));
    assert_eq!(
        eval_ok(empty, "1 / 2"),
        Value::Rational { num: 1, den: 2 }
    );
    assert_eq!(eval_ok(empty, "\"arc\" + \"lang\""), Value::Text("arclang".to_owned()));

    assert!(matches!(eval_err(empty, "10 / 0"), EvalError::DivisionByZero));
    assert!(matches!(eval_err(empty, "10 / 0.0"), EvalError::DivisionByZero));
    assert!(matches!(eval_err(empty, "10 m / 0"), EvalError::DivisionByZero));
    assert!(matches!(eval_err(empty, "10 / 0 mm"), EvalError::DivisionByZero));
    assert!(matches!(eval_err(empty, "10 m / 0 s"), EvalError::DivisionByZero));
    assert!(matches!(eval_err(empty, "10 / (0 +- 1)"), EvalError::DivisionByZero));
    assert!(matches!(eval_err(empty, "(5 +- 1) / (-1 +- 2)"), EvalError::DivisionByZero));
    assert!(matches!(eval_err(empty, "(10 +- 1) / (0 +- 0)"), EvalError::DivisionByZero));
    assert!(matches!(eval_err(empty, "10 m / -273.15 degC"), EvalError::Unit(_)));

    assert!(matches!(eval_err(empty, "(-1)^0.5"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "(-1)^(1/2)"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "(-4 m^2)^(1/2)"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "sqrt(-1)"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "sqrt(-4 m^2)"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "1e308 * 10"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "(1e308 +- 1) * 10"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "1e308 +- 100%"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "(2 +- 1)^1000"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "0^(-1)"), EvalError::DivisionByZero));
    assert!(matches!(eval_err(empty, "(0 m)^(-1)"), EvalError::DivisionByZero));
    assert!(matches!(eval_err(empty, "(-1 +- 1)^(-1)"), EvalError::DivisionByZero));
    assert!(matches!(eval_err(empty, "0^(-0.5)"), EvalError::DivisionByZero));
}

#[test]
fn powers_affine_temp_and_implicit_exponent_units() {
    let empty = "arcl 0.1.0\n";
    let inv_len = Dims::LENGTH.try_pow_int(-1).unwrap_or(Dims::DIMENSIONLESS);
    assert_eq!(eval_ok(empty, "0^0"), Value::Int(1));
    assert_qty(&eval_ok(empty, "0.0^0.0"), 1.0, Dims::DIMENSIONLESS, 1e-12);
    assert_eq!(eval_ok(empty, "2^(-1)"), Value::Rational { num: 1, den: 2 });
    assert_eq!(eval_ok(empty, "2^(-3)"), Value::Rational { num: 1, den: 8 });
    assert_qty(&eval_ok(empty, "4^(1/2)"), 2.0, Dims::DIMENSIONLESS, 1e-12);
    assert_qty(&eval_ok(empty, "(2 m)^(-1)"), 0.5, inv_len, 1e-12);
    assert_qty(&eval_ok(empty, "(4 m^2)^(1/2)"), 2.0, Dims::LENGTH, 1e-12);
    assert_qty(&eval_ok(empty, "(8 m^3)^(1/3)"), 2.0, Dims::LENGTH, 1e-12);
    assert_qty(&eval_ok(empty, "(2 m)^2.0"), 4.0, Dims::AREA, 1e-12);
    assert_qty(&eval_ok(empty, "(3 m)^0"), 1.0, Dims::DIMENSIONLESS, 1e-12);
    assert_qty(&eval_ok(empty, "(4 m^2)^0.5"), 2.0, Dims::LENGTH, 1e-12);
    assert!(matches!(
        eval_ok(empty, "(4 +- 0)^0.5"),
        Value::Interval(iv) if (iv.lo() - 2.0).abs() < 1e-9 && (iv.hi() - 2.0).abs() < 1e-9
    ));
    assert!(matches!(eval_err(empty, "(20 degC)^2"), EvalError::Unit(_)));

    assert_eq!(eval_ok(empty, "20 degC - 10 degC == 10 dK"), Value::Bool(true));
    assert_eq!(eval_ok(empty, "20 degC + 10 dK == 30 degC"), Value::Bool(true));
    assert!(matches!(eval_err(empty, "20 degC + 10 degC"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "10 dK - 20 degC"), EvalError::Unit(_)));
    assert!(matches!(eval_err(empty, "abs(-10 degC)"), EvalError::Unit(_)));
    assert_qty(&eval_ok(empty, "abs(-10 dK)"), 10.0, Dims::TEMPERATURE, 1e-12);

    assert_qty(&eval_ok(empty, "3 m2"), 3.0, Dims::AREA, 1e-12);
    assert_qty(&eval_ok(empty, "500 mm2"), 5e-4, Dims::AREA, 1e-12);
    assert_qty(&eval_ok(empty, "2 m3"), 2.0, Dims::VOLUME, 1e-12);
    assert_qty(&eval_ok(empty, "4 s2"), 4.0, Dims::TIME.try_pow_int(2).unwrap_or(Dims::DIMENSIONLESS), 1e-12);
    assert_qty(&eval_ok(empty, "12 Nm"), 12.0, Dims::TORQUE, 1e-12);
    assert_qty(&eval_ok(empty, "9.8 m/s^2"), 9.8, Dims::ACCELERATION, 1e-12);
    assert_qty(&eval_ok(empty, "1000 kg/m3"), 1000.0, Dims::DENSITY, 1e-12);
}

#[test]
fn tolerance_fit_ranges_pipe_and_comparisons() {
    let src = r#"
arcl 0.1.0

enum Alloy {
    Inconel,
    Ti64,
}

fn add_one(x: Int) -> Int {
    x + 1
}

fn add(x: Int, y: Int) -> Int {
    x + y
}

fn scale_add(x: Int, factor: Int) -> Int {
    x * factor
}
"#;
    assert!(matches!(
        eval_ok(src, "10 kOhm +- 1%"),
        Value::Interval(iv) if (iv.lo() - 9900.0).abs() < 1e-6 && (iv.hi() - 10100.0).abs() < 1e-6
    ));
    assert!(matches!(
        eval_ok(src, "40 mm +- 0.05 mm"),
        Value::Interval(iv) if (iv.lo() - 0.03995).abs() < 1e-12 && (iv.hi() - 0.04005).abs() < 1e-12
    ));
    assert!(matches!(eval_err(src, "10 kOhm +- (-1)%"), EvalError::InvalidOperator { op: "+-" }));
    assert!(matches!(eval_err(src, "40 mm +- (-0.05 mm)"), EvalError::InvalidOperator { op: "+-" }));
    assert!(matches!(eval_err(src, "10 +- (-1)"), EvalError::InvalidOperator { op: "+-" }));
    assert!(matches!(eval_err(src, "40 mm +- 0.05"), EvalError::Unit(_)));
    assert!(matches!(eval_err(src, "40 mm +- 0.05 kg"), EvalError::Unit(_)));
    assert!(matches!(eval_err(src, "100 degC +- 1%"), EvalError::Unit(_)));
    assert!(matches!(eval_err(src, "100 degC +- 1 degC"), EvalError::Unit(_)));
    assert!(matches!(
        eval_ok(src, "100 degC +- 1 dK"),
        Value::Interval(iv) if (iv.lo() - 372.15).abs() < 1e-9 && (iv.hi() - 374.15).abs() < 1e-9
    ));

    assert_qty(&eval_ok(src, "40 mm @ H7/k6").bare(), 0.04, Dims::LENGTH, 1e-12);
    assert_qty(&eval_ok(src, "40 mm @ H7").bare(), 0.04, Dims::LENGTH, 1e-12);

    assert_eq!(eval_ok(src, "1 in 1..5"), Value::Bool(true));
    assert_eq!(eval_ok(src, "4 in 1..5"), Value::Bool(true));
    assert_eq!(eval_ok(src, "5 in 1..5"), Value::Bool(false));
    assert_eq!(eval_ok(src, "5 in 1..=5"), Value::Bool(true));
    assert_eq!(eval_ok(src, "0 in 1..=5"), Value::Bool(false));
    assert_eq!(eval_ok(src, "5 mm in 1 mm..10 mm"), Value::Bool(true));
    assert_eq!(eval_ok(src, "10 mm in 1 mm..10 mm"), Value::Bool(false));
    assert_eq!(eval_ok(src, "10 mm in 1 mm..=10 mm"), Value::Bool(true));
    assert_eq!(eval_ok(src, "0.01 m in 1 mm..=10 mm"), Value::Bool(true));
    assert!(matches!(eval_err(src, "0.005 in 1 mm..10 mm"), EvalError::Unit(_)));
    assert!(matches!(eval_err(src, "5 kg in 1 mm..10 mm"), EvalError::Unit(_)));
    assert!(matches!(eval_err(src, "5 m in 1..10"), EvalError::Unit(_)));
    assert!(matches!(eval_err(src, "1 mm..10"), EvalError::Unit(_)));
    assert_qty(&eval_ok(src, "(1 mm..=5 mm).hi"), 0.005, Dims::LENGTH, 1e-12);
    assert_eq!(eval_ok(src, "(1 mm..=5 mm).inclusive"), Value::Bool(true));
    assert_eq!(eval_ok(src, "(1 mm..5 mm).inclusive"), Value::Bool(false));

    assert_eq!(eval_ok(src, "5 |> add_one"), Value::Int(6));
    assert_eq!(eval_ok(src, "5 |> (add_one)"), Value::Int(6));
    assert_eq!(eval_ok(src, "5 |> add(3)"), Value::Int(8));
    assert_eq!(eval_ok(src, "5 |> add(3) |> scale_add(4)"), Value::Int(32));

    assert_eq!(eval_ok(src, "1000 mm == 1 m"), Value::Bool(true));
    assert_eq!(eval_ok(src, "999 mm != 1 m"), Value::Bool(true));
    assert_eq!(eval_ok(src, "999 mm < 1 m"), Value::Bool(true));
    assert_eq!(eval_ok(src, "1000 mm <= 1 m"), Value::Bool(true));
    assert_eq!(eval_ok(src, "1001 mm > 1 m"), Value::Bool(true));
    assert_eq!(eval_ok(src, "1000 mm >= 1 m"), Value::Bool(true));
    assert!(matches!(eval_err(src, "1 m == 1 kg"), EvalError::Unit(_)));
    assert!(matches!(eval_err(src, "1 m < 1 kg"), EvalError::Unit(_)));
    assert_eq!(eval_ok(src, "1 == 1"), Value::Bool(true));
    assert_eq!(eval_ok(src, "true != false"), Value::Bool(true));
    assert_eq!(eval_ok(src, "\"a\" < \"b\""), Value::Bool(true));
    assert_eq!(eval_ok(src, ".Inconel == Alloy.Inconel"), Value::Bool(true));
    assert_eq!(eval_ok(src, ".Inconel != .Ti64"), Value::Bool(true));
}

#[test]
fn control_flow_keywords_layers_dag_origins_and_recursion() {
    let src = r#"
arcl 0.1.0

enum Mode {
    Nominal,
    Safe,
    Abort,
}

trait Env {
    g: Acceleration
    rho: Density
}

layer Earth: Env {
    g = 9.81 m/s^2
    rho = 1.225 kg/m^3
}

layer SelfCycle: Env {
    g = SelfCycle.g
    rho = 1.0 kg/m^3
}

fn branch(flag: Bool) -> Int {
    if flag { 10 } else { 1 / 0 }
}

fn classify(m: Mode) -> Int {
    match m {
        .Nominal => 1,
        .Safe => 2,
        _ => 0,
    }
}

fn match_lit(x: Int) -> Text {
    match x {
        0 => "zero",
        other => "other",
    }
}

fn sum_range() -> List {
    let r = 1..=5;
    for x in r where x != 3 {
        x * 2
    }
}

fn excl_range() -> List {
    for x in 1..4 {
        x
    }
}

fn with_bad_layer() -> Int {
    provide { UnknownLayer } { 1 }
}

fn layer_err() -> Acceleration {
    provide { Earth } {
        let boom = 1 / 0;
        g
    }
}

part OriginPump(p: Pressure = 10 bar given "spec") {
    let temp = 90 K measured "sensor"
    let margin = 1.5 assumed "baseline"
    let wall = 4 mm per "ASME"
    area = 2 m2
    force = p * area
    if false {
        bad = 1 / 0
    }
    invariant force > 0 N given "req", "positive force"
}

part CyclicLayerHolder() {
    v = provide { SelfCycle } { SelfCycle.g }
}
"#;
    assert_eq!(eval_ok(src, "branch(true)"), Value::Int(10));
    assert!(matches!(eval_err(src, "branch(false)"), EvalError::DivisionByZero));

    assert_eq!(eval_ok(src, "classify(.Nominal)"), Value::Int(1));
    assert_eq!(eval_ok(src, "classify(Mode.Safe)"), Value::Int(2));
    assert_eq!(eval_ok(src, "classify(.Abort)"), Value::Int(0));
    assert_eq!(eval_ok(src, "match_lit(0)"), Value::Text("zero".to_owned()));
    assert_eq!(eval_ok(src, "match_lit(7)"), Value::Text("other".to_owned()));

    assert_eq!(
        eval_ok(src, "sum_range()"),
        Value::List(vec![Value::Int(2), Value::Int(4), Value::Int(8), Value::Int(10)])
    );
    assert_eq!(
        eval_ok(src, "excl_range()"),
        Value::List(vec![Value::Int(1), Value::Int(2), Value::Int(3)])
    );

    assert!(matches!(eval_err(src, "with_bad_layer()"), EvalError::UnknownLayer { .. }));
    assert!(matches!(eval_err(src, "layer_err()"), EvalError::DivisionByZero));
    assert!(matches!(eval_err(src, "g"), EvalError::UnknownName { .. }));

    let cfg = EvalConfig::default();
    let pump = eval_part_source(src, "OriginPump", &[], &cfg);
    assert!(matches!(
        pump,
        Ok(ref p)
            if p.all_invariants_passed()
                && p.invariants.first().and_then(|i| i.origin.as_deref()) == Some("given \"req\"")
                && matches!(p.fields.get("force"), Some(Value::Qty(q)) if (q.base - 2.0e6).abs() < 1e-3)
                && matches!(p.fields.get("temp"), Some(Value::Qty(q)) if (q.base - 90.0).abs() < 1e-9)
                && matches!(p.fields.get("margin"), Some(Value::Qty(q)) if (q.base - 1.5).abs() < 1e-9)
                && matches!(p.fields.get("wall"), Some(Value::Qty(q)) if (q.base - 0.004).abs() < 1e-12)
    ));

    let cyc = eval_part_source(src, "CyclicLayerHolder", &[], &cfg);
    assert!(matches!(cyc, Err(EvalError::CyclicBinding { .. })));

    let rec_src = r#"
arcl 0.1.0
part Chain(n: Int) {
    if n > 0 {
        next = Chain(n - 1)
    }
}
"#;
    assert!(matches!(
        eval_part_source(rec_src, "Chain", &[Value::Int(10)], &EvalConfig { max_depth: 3, ..EvalConfig::default() }),
        Err(EvalError::RecursionLimit { max_depth: 3, .. })
    ));
    assert!(matches!(
        eval_part_source(rec_src, "Chain", &[Value::Int(10)], &EvalConfig { max_steps: 5, ..EvalConfig::default() }),
        Err(EvalError::StepLimit { max_steps: 5, .. })
    ));
}

#[test]
fn arcl_010_new_exprs_patterns_and_part_members() {
    let src = r#"
arcl 0.1.0

unit Bar = 100000 Pa

fn match_low(n: Int) -> Text {
    match n {
        ..0 => "neg",
        1..=5 if n == 3 => "three",
        1..=5 => "low",
        x if x > 100 => "huge",
        _ => "mid",
    }
}

fn tuple_and_record() -> Int {
    let (a, b) = (10, 32);
    let { lo, hi } = 2..=6;
    if lo == 2.0 && hi == 6.0 { a + b } else { 0 }
}

part Shaft() {
    diam = 40 mm
}

part Joined() {
    @doc("inner")
    let (p, q) = (3, 4)
    a = Shaft()
    b = Shaft()
    join a, b on a { align = 0 }
    case Nominal { x = 1 }
    sweep s in 1..3 { y = s }
    sum = p + q
    tip = a#end
    sym = housing#bore
}
"#;
    assert_eq!(eval_ok(src, r#"r"raw\nstr""#), Value::Text(r"raw\nstr".to_owned()));

    assert!(matches!(
        eval_ok(src, "40 mm (+0.025 mm / -0.005 mm)"),
        Value::Interval(iv) if iv.lo() <= 0.039995 && (0.039995 - iv.lo()) < 1e-12
            && iv.hi() >= 0.040025 && (iv.hi() - 0.040025) < 1e-12
    ));
    assert!(matches!(eval_err(src, "40 mm (+0.005 mm / +0.025 mm)"), EvalError::InvalidOperator { .. }));
    assert!(matches!(eval_err(src, "40 mm (+0.025 mm / -0.005 kg)"), EvalError::Unit(_)));
    assert!(matches!(eval_err(src, "100 degC (+5 degC / -5 degC)"), EvalError::Unit(_)));

    assert_qty(&eval_ok(src, "1000 mm as m"), 1.0, Dims::LENGTH, 1e-12);
    assert!(matches!(eval_err(src, "1000 mm as kg"), EvalError::Unit(arc_kernel::units::UnitError::DimensionMismatch { .. })));

    assert_eq!(eval_ok(src, "forall x in 1..=5 { x > 0 }"), Value::Bool(true));
    assert_eq!(eval_ok(src, "forall x in 1..=5 { if x == 2 { false } else { x < 3 || (1 / 0 > 0) } }"), Value::Bool(false));
    assert_eq!(eval_ok(src, "exists x in 1..=5 { x == 4 }"), Value::Bool(true));
    assert_eq!(eval_ok(src, "exists x in 1..=5 { if x == 2 { true } else { x < 3 || (1 / 0 > 0) } }"), Value::Bool(true));
    assert_eq!(eval_ok(src, "exists x in 1..=5 where x > 10 { true }"), Value::Bool(false));

    assert_eq!(eval_ok(src, "match_low(-2)"), Value::Text("neg".to_owned()));
    assert_eq!(eval_ok(src, "match_low(3)"), Value::Text("three".to_owned()));
    assert_eq!(eval_ok(src, "match_low(4)"), Value::Text("low".to_owned()));
    assert_eq!(eval_ok(src, "match_low(50)"), Value::Text("mid".to_owned()));
    assert_eq!(eval_ok(src, "match_low(200)"), Value::Text("huge".to_owned()));
    assert_eq!(eval_ok(src, "tuple_and_record()"), Value::Int(42));

    let part = eval_part_source(src, "Joined", &[], &EvalConfig::default());
    assert!(matches!(
        part,
        Ok(ref p)
            if p.fields.get("sum") == Some(&Value::Int(7))
                && p.fields.get("tip") == Some(&Value::Text("joined.a#end".to_owned()))
                && p.fields.get("sym") == Some(&Value::Text("housing#bore".to_owned()))
    ));
}
