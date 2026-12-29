use arc_compiler::air::SemVer;
use arc_compiler::check::{CheckError, compile_unit, layer_gaps};
use arc_compiler::eval::{EvalConfig, EvalError, EvaluatedPart, Value, eval_program};

const FLUID_ENV: &str = include_str!("../../std/env/fluid.arcl");
const PIPES: &str = include_str!("../../std/physics/fluid.arcl");

fn reader(entry: &str) -> impl Fn(&str) -> Option<String> {
    let entry = entry.to_owned();
    move |path: &str| match path {
        "unit.arcl" => Some(entry.clone()),
        "std/env/fluid.arcl" => Some(FLUID_ENV.to_owned()),
        "std/physics/fluid.arcl" => Some(PIPES.to_owned()),
        _ => None,
    }
}

fn built(source: &str) -> Result<EvaluatedPart, EvalError> {
    eval_program(
        "unit.arcl",
        "PowerUnit",
        &[],
        &reader(source),
        &EvalConfig::default(),
    )
}

fn number(part: &EvaluatedPart, name: &str) -> Result<f64, String> {
    match part.fields.get(name) {
        Some(Value::Qty(quantity)) => Ok(quantity.base),
        other => Err(format!("{name}: {other:?}")),
    }
}

fn near(got: f64, want: f64) -> Result<(), String> {
    if (got - want).abs() <= want.abs() * 1.0e-6 {
        Ok(())
    } else {
        Err(format!("got {got}, want {want}"))
    }
}

#[test]
fn a_std_pipe_reads_the_chosen_fluid() -> Result<(), String> {
    let source = "use std.env.fluid.{FluidEnv, MineralOilIsoVg46, Water20C}\nuse std.physics.fluid.{PipeSegment}\n\npart Line() needs { FluidEnv } {\n    pipe = PipeSegment(diameter: 38 mm, velocity: 3 m/s)\n    re = pipe.reynolds\n    drop = pipe.pressure_drop\n}\n\npart PowerUnit() {\n    water = provide { Water20C } { Line().re }\n    oil = provide { MineralOilIsoVg46 } { Line().re }\n    nearest = provide { Water20C } { provide { MineralOilIsoVg46 } { Line().re } }\n    water_drop = provide { Water20C } { Line().drop }\n    oil_drop = provide { MineralOilIsoVg46 } { Line().drop }\n}\n";
    let gaps = layer_gaps("unit.arcl", &reader(source));
    if !gaps.is_empty() {
        return Err(format!("{gaps:?}"));
    }
    let unit = built(source).map_err(|err| err.to_string())?;
    near(number(&unit, "water")?, 998.2 * 3.0 * 0.038 / 0.001_002)?;
    near(number(&unit, "oil")?, 870.0 * 3.0 * 0.038 / 0.040)?;
    near(number(&unit, "nearest")?, 870.0 * 3.0 * 0.038 / 0.040)?;
    let head = 0.025 * (2.0 / 0.038) * 0.5 * 9.0;
    near(number(&unit, "water_drop")?, head * 998.2)?;
    near(number(&unit, "oil_drop")?, head * 870.0)
}

#[test]
fn a_missing_layer_is_reported_at_the_caller() -> Result<(), String> {
    let source = "use std.physics.fluid.{PipeSegment}\n\npart PowerUnit() {\n    line = PipeSegment()\n}\n";
    let gaps = layer_gaps("unit.arcl", &reader(source));
    let [gap] = gaps.as_slice() else {
        return Err(format!("{gaps:?}"));
    };
    let CheckError::MissingLayer {
        caller,
        what,
        wanted,
        layers,
        span,
        ..
    } = gap
    else {
        return Err(gap.to_string());
    };
    let said = gap.to_string();
    let right = (caller.as_ref(), what.as_ref(), wanted.as_str())
        == ("PowerUnit", "PipeSegment", "FluidEnv")
        && layers.iter().any(|name| name == "Water20C")
        && span.line_col(source).0 == 4
        && said.contains("provide {")
        && said.contains("`needs`");
    if !right {
        return Err(said);
    }
    match built(source) {
        Err(EvalError::MissingLayer { target, .. }) if target == "PipeSegment" => Ok(()),
        other => Err(format!("{other:?}")),
    }
}

#[test]
fn needs_spread_until_a_caller_provides() {
    let env = "trait Shop { rate: Ratio }\nlayer Day: Shop { rate = 2 }\nfn cost() -> Ratio needs { Shop } { Shop.rate }\n";
    let wrong = [
        "fn twice() -> Ratio { 2 * cost() }\n",
        "part Job() { total = cost() }\n",
        "part Job() { require cost() > 1 }\n",
        "test \"bare\" { require cost() == 2 }\n",
        "part Job() { let a = provide { Day } { cost() }\n let b = cost() }\n",
        "fn bare() -> Ratio { Shop.rate }\n",
    ];
    for tail in wrong {
        let source = format!("{env}{tail}");
        let result = compile_unit("unit", SemVer::new(0, 1, 0), &[("unit.arcl", &source)]);
        assert!(
            matches!(result, Err(CheckError::MissingLayer { .. })),
            "{tail}: {:?}",
            result.err()
        );
    }
    let right = [
        "fn twice() -> Ratio needs { Shop } { 2 * cost() }\n",
        "part Job() needs { Shop } { total = cost() }\n",
        "test \"day\" { require provide { Day } { cost() } == 2 }\n",
    ];
    for tail in right {
        let source = format!("{env}{tail}");
        let result = compile_unit("unit", SemVer::new(0, 1, 0), &[("unit.arcl", &source)]);
        assert!(result.is_ok(), "{tail}: {:?}", result.err());
    }
}

#[test]
fn an_unknown_that_nothing_determines_stops_the_build() -> Result<(), String> {
    let source = "part PowerUnit() {\n    wall: Length in 1 mm..9 mm\n    require wall * 2 == 8 mm\n}\n";
    match built(source) {
        Err(EvalError::Unsolved { name, .. }) if name == "wall" => Ok(()),
        other => Err(format!("{other:?}")),
    }
}
