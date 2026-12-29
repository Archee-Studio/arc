use std::collections::BTreeSet;

use arc_kernel::units::{Dims, Quantity};

use crate::mid::eval::{
    EvalConfig, EvalError, EvaluatedPart, Value, derive_part_topo_id, eval_expr_source,
    eval_part_source,
};

fn collect_paths_and_ids(part: &EvaluatedPart, paths: &mut Vec<String>, ids: &mut BTreeSet<String>) {
    paths.push(part.path.clone());
    let _ = ids.insert(part.topo_id.to_hex());
    for child in part.children.values() {
        collect_paths_and_ids(child, paths, ids);
    }
}

#[test]
fn lox_turbopump_three_stages_expands_recursively_with_deterministic_topo_ids() {
    let source = r#"
arcl 0.1.0

fn tip_velocity(omega: AngularVelocity, radius: Length) -> Velocity {
    omega * radius / 1 rad
}

part Turbopump(stages: Int, omega: AngularVelocity, radius: Length) {
    tip_speed = tip_velocity(omega, radius)
    max_tip_speed = 250 m/s
    stage_index = stages
    pressure_gain = stages * 4.5 MPa
    invariant tip_speed < max_tip_speed, "impeller tip speed within alloy limit"
    if stages > 1 {
        next = Turbopump(stages - 1, omega, radius)
    }
}
"#;
    let omega = Value::Qty(Quantity::new(3000.0, Dims::ANGULAR_VELOCITY, false).unwrap_or(Quantity {
        base: 0.0,
        dims: Dims::DIMENSIONLESS,
        is_affine: false,
    }));
    let radius = Value::Qty(Quantity::new(0.06, Dims::LENGTH, false).unwrap_or(Quantity {
        base: 0.0,
        dims: Dims::DIMENSIONLESS,
        is_affine: false,
    }));
    let cfg = EvalConfig::default();
    let root = eval_part_source(
        source,
        "Turbopump",
        &[Value::Int(3), omega.clone(), radius.clone()],
        &cfg,
    );
    assert!(root.is_ok(), "unexpected error: {root:?}");
    let Ok(root) = root else {
        return;
    };

    let mut paths = Vec::new();
    let mut ids = BTreeSet::new();
    collect_paths_and_ids(&root, &mut paths, &mut ids);
    assert_eq!(paths, vec!["turbopump", "turbopump.next", "turbopump.next.next"]);
    assert_eq!(ids.len(), 3);
    assert!(root.all_invariants_passed());

    let expected_s2 = derive_part_topo_id("turbopump.next.next", "Turbopump");
    assert!(expected_s2.is_ok());
    if let (Some(s1), Ok(exp_id)) = (root.children.get("next"), expected_s2)
        && let Some(s2) = s1.children.get("next")
    {
        assert_eq!(s2.topo_id, exp_id);
        let tip = s2.fields.get("tip_speed");
        assert!(matches!(tip, Some(Value::Qty(q)) if (q.base - 180.0).abs() < 1e-9 && q.dims == Dims::VELOCITY));
    } else {
        assert!(root.children.contains_key("next"));
    }

    let root_repeat = eval_part_source(source, "Turbopump", &[Value::Int(3), omega, radius], &cfg);
    assert!(matches!(root_repeat, Ok(ref r) if r.topo_id == root.topo_id));
}

#[test]
fn lox_turbopump_order_independent_dag_and_invariant_failure() {
    let source = r#"
arcl 0.1.0

part TurbopumpStage(omega_rad_s: AngularVelocity, tip_radius: Length) {
    safe_margin = limit - tip_speed
    tip_speed = omega_rad_s * tip_radius / 1 rad
    limit = 220 m/s
    invariant tip_speed < limit, "tip speed exceeds safe limit"
}
"#;
    let omega = Value::Qty(Quantity::new(4000.0, Dims::ANGULAR_VELOCITY, false).unwrap_or(Quantity {
        base: 0.0,
        dims: Dims::DIMENSIONLESS,
        is_affine: false,
    }));
    let radius = Value::Qty(Quantity::new(0.065, Dims::LENGTH, false).unwrap_or(Quantity {
        base: 0.0,
        dims: Dims::DIMENSIONLESS,
        is_affine: false,
    }));
    let inspect_cfg = EvalConfig::default();
    let res = eval_part_source(
        source,
        "TurbopumpStage",
        &[omega.clone(), radius.clone()],
        &inspect_cfg,
    );
    assert!(res.is_ok(), "unexpected error: {res:?}");
    if let Ok(part) = res {
        assert!(!part.all_invariants_passed());
        assert_eq!(part.invariants.len(), 1);
        assert!(matches!(part.fields.get("safe_margin"), Some(Value::Qty(q)) if (q.base - (-40.0)).abs() < 1e-9));
    }

    let strict_cfg = EvalConfig {
        fail_on_invariant: true,
        ..EvalConfig::default()
    };
    let err = eval_part_source(source, "TurbopumpStage", &[omega, radius], &strict_cfg);
    assert!(matches!(err, Err(EvalError::InvariantFailed { .. })));
}

#[test]
fn humanoid_arm_six_dof_recursive_kinematic_chain() {
    let source = r#"
arcl 0.1.0

part KinematicJoint(dof: Int, link_length: Length) {
    joint_index = dof
    length = link_length
    torque_budget = dof * 18 N * m
    if dof > 1 {
        next = KinematicJoint(dof - 1, link_length * 0.9)
    }
    invariant link_length > 0.05 m, "link length above actuator minimum"
}
"#;
    let link_len = Value::Qty(Quantity::new(0.32, Dims::LENGTH, false).unwrap_or(Quantity {
        base: 0.0,
        dims: Dims::DIMENSIONLESS,
        is_affine: false,
    }));
    let cfg = EvalConfig::default();
    let arm = eval_part_source(source, "KinematicJoint", &[Value::Int(6), link_len], &cfg);
    assert!(arm.is_ok(), "unexpected error: {arm:?}");
    let Ok(arm) = arm else {
        return;
    };
    assert_eq!(arm.part_count(), 6);
    assert!(arm.all_invariants_passed());

    let mut paths = Vec::new();
    let mut ids = BTreeSet::new();
    collect_paths_and_ids(&arm, &mut paths, &mut ids);
    assert_eq!(paths.len(), 6);
    assert_eq!(ids.len(), 6);
    assert_eq!(paths.first().map(String::as_str), Some("kinematicjoint"));
    assert_eq!(
        paths.last().map(String::as_str),
        Some("kinematicjoint.next.next.next.next.next")
    );
}

#[test]
fn pure_fn_calls_and_provide_cryo_lox_layer_lookup() {
    let source = r#"
arcl 0.1.0

trait CryoPropellant {
    density: Density
    temp: Temperature
}

layer CryoLOX: CryoPropellant {
    density = 1141 kg/m^3
    temp = 90.2 K
}

layer CryoLH2: CryoPropellant {
    density = 70.85 kg/m^3
    temp = 20.3 K
}

fn hydrostatic_head(rho: Density, height: Length) -> Pressure {
    rho * 9.80665 m/s^2 * height
}

fn lox_head(height: Length) -> Pressure {
    provide { CryoLOX } {
        hydrostatic_head(density, height)
    }
}

fn nested_override_density() -> Density {
    provide { CryoLOX } {
        provide { CryoLH2 } {
            density
        }
    }
}

fn lox_explicit_layer() -> Temperature {
    provide { CryoLOX } {
        CryoLOX.temp
    }
}
"#;
    let cfg = EvalConfig::default();
    let head = eval_expr_source(source, "lox_head(2.0 m)", &cfg);
    assert!(head.is_ok(), "unexpected error: {head:?}");
    let expected = 1141.0 * 9.80665 * 2.0;
    assert!(matches!(head, Ok(Value::Qty(q)) if (q.base - expected).abs() < 1e-6 && q.dims == Dims::PRESSURE));

    let override_rho = eval_expr_source(source, "nested_override_density()", &cfg);
    assert!(matches!(override_rho, Ok(Value::Qty(q)) if (q.base - 70.85).abs() < 1e-9 && q.dims == Dims::DENSITY));

    let temp = eval_expr_source(source, "lox_explicit_layer()", &cfg);
    assert!(matches!(temp, Ok(Value::Qty(q)) if (q.base - 90.2).abs() < 1e-9 && q.dims == Dims::TEMPERATURE));

    let unprovided = eval_expr_source(source, "density", &cfg);
    assert!(matches!(unprovided, Err(EvalError::UnknownName { .. })));
}

#[test]
fn for_comprehensions_match_and_tolerance_intervals() {
    let source = r#"
arcl 0.1.0

enum Material {
    Inconel718,
    Ti6Al4V,
}

fn yield_strength(mat: Material) -> Pressure {
    match mat {
        .Inconel718 => 1035 MPa,
        .Ti6Al4V => 880 MPa,
        _ => 250 MPa,
    }
}

fn odd_stage_radii() -> List {
    for i in 1..=5 where i != 2 {
        i * 10 mm
    }
}
"#;
    let cfg = EvalConfig::default();
    let ys = eval_expr_source(source, "yield_strength(Material.Inconel718)", &cfg);
    assert!(matches!(ys, Ok(Value::Qty(q)) if (q.base - 1.035e9).abs() < 1e-3 && q.dims == Dims::PRESSURE));

    let radii = eval_expr_source(source, "odd_stage_radii()", &cfg);
    assert!(matches!(radii, Ok(Value::List(items)) if items.len() == 4));

    let tol = eval_expr_source(source, "10 kOhm +- 1%", &cfg);
    assert!(matches!(tol, Ok(Value::Interval(iv)) if (iv.lo() - 9900.0).abs() < 1e-6 && (iv.hi() - 10100.0).abs() < 1e-6));

    let in_band = eval_expr_source(source, "10050 in (10000 +- 1%)", &cfg);
    assert!(matches!(in_band, Ok(Value::Bool(true))));

    let out_of_band = eval_expr_source(source, "10250 in (10000 +- 1%)", &cfg);
    assert!(matches!(out_of_band, Ok(Value::Bool(false))));

    let dim_in_mismatch = eval_expr_source(source, "10050 Ohm in (10 kOhm +- 1%)", &cfg);
    assert!(matches!(dim_in_mismatch, Err(EvalError::Unit(_))));
}

#[test]
fn rejects_cyclic_bindings_and_runaway_recursion() {
    let cyclic_source = r#"
arcl 0.1.0

part CyclicTurbopump() {
    a = b + 1
    b = a + 1
}
"#;
    let cfg = EvalConfig::default();
    let cyclic = eval_part_source(cyclic_source, "CyclicTurbopump", &[], &cfg);
    assert!(matches!(cyclic, Err(EvalError::CyclicBinding { .. })));

    let runaway_source = r#"
arcl 0.1.0

part RunawayPump(stage: Int) {
    next = RunawayPump(stage + 1)
}
"#;
    let bounded_cfg = EvalConfig {
        max_depth: 5,
        ..EvalConfig::default()
    };
    let runaway = eval_part_source(runaway_source, "RunawayPump", &[Value::Int(0)], &bounded_cfg);
    assert!(matches!(
        runaway,
        Err(EvalError::RecursionLimit { max_depth: 5, .. })
    ));

    let low_fuel_cfg = EvalConfig {
        max_depth: 64,
        max_steps: 4,
        fail_on_invariant: false,
    };
    let starved = eval_part_source(runaway_source, "RunawayPump", &[Value::Int(0)], &low_fuel_cfg);
    assert!(matches!(starved, Err(EvalError::StepLimit { .. })));

    let three_cycle_source = r#"
arcl 0.1.0

part ThreeCycleTurbopump() {
    head = pressure + 1
    pressure = flow + 1
    flow = head + 1
}
"#;
    let three_cycle = eval_part_source(three_cycle_source, "ThreeCycleTurbopump", &[], &cfg);
    assert!(matches!(three_cycle, Err(EvalError::CyclicBinding { .. })));
}

#[test]
fn rejects_si8_dimension_mismatch() {
    let source = r#"
arcl 0.1.0

fn bad_sum() -> Length {
    12 m + 4 kg
}
"#;
    let cfg = EvalConfig::default();
    let res = eval_expr_source(source, "bad_sum()", &cfg);
    assert!(matches!(res, Err(EvalError::Unit(_))));
}

#[test]
fn qualified_layer_method_pins_receiver_layer_with_shadowed_field() {
    let source = r#"
arcl 0.1.0

trait Scale {
    factor: Int
    derived: Int
    fn get_factor() -> Int
    fn scaled(x: Int) -> Int
}

layer Outer: Scale {
    factor = 10
    derived = factor * 2
    fn get_factor() -> Int {
        factor
    }
    fn scaled(x: Int) -> Int {
        x * factor
    }
}

layer Inner: Scale {
    factor = 20
    derived = factor * 2
    fn get_factor() -> Int {
        factor
    }
    fn scaled(x: Int) -> Int {
        x * factor
    }
}

fn read_both() -> List {
    provide { Outer } {
        provide { Inner } {
            [
                Outer.get_factor(),
                Inner.get_factor(),
                Outer.scaled(3),
                Inner.scaled(3),
                Outer.derived,
                Inner.derived,
                factor,
            ]
        }
    }
}
"#;
    let cfg = EvalConfig::default();
    let res = eval_expr_source(source, "read_both()", &cfg);
    assert_eq!(
        res,
        Ok(Value::List(vec![
            Value::Int(10),
            Value::Int(20),
            Value::Int(30),
            Value::Int(60),
            Value::Int(20),
            Value::Int(40),
            Value::Int(20),
        ]))
    );
}

#[test]
fn evaluates_hex_integer_literals() {
    let source = r#"
arcl 0.1.0

fn flags() -> Int {
    0xFF_00 + 0x0a
}
"#;
    let cfg = EvalConfig::default();
    assert_eq!(eval_expr_source(source, "flags()", &cfg), Ok(Value::Int(0xFF0A)));
    assert_eq!(eval_expr_source(source, "-0x10", &cfg), Ok(Value::Int(-16)));
    assert!(matches!(
        eval_expr_source(source, "0x8000000000000000", &cfg),
        Err(EvalError::InvalidLiteral { .. })
    ));
}
