use arc_compiler::eval::{EvalConfig, EvalError, EvaluatedPart, Value, eval_program};

fn built(members: &str) -> Result<EvaluatedPart, EvalError> {
    let source = format!("part Vessel(p: Pressure = 10 MPa, r: Length = 200 mm) {{\n{members}\n}}\n");
    let read = move |path: &str| (path == "vessel.arcl").then(|| source.clone());
    let config = EvalConfig { fail_on_invariant: true, ..EvalConfig::default() };
    eval_program("vessel.arcl", "Vessel", &[], &read, &config)
}

fn holds(members: &str, wanted: &[(&str, f64)]) -> Result<(), String> {
    let part = built(members).map_err(|err| err.to_string())?;
    for (name, want) in wanted {
        match part.fields.get(*name) {
            Some(Value::Qty(got)) if (got.base - want).abs() <= want.abs() * 1.0e-8 => {}
            other => return Err(format!("{name}: {other:?}, want {want}")),
        }
    }
    Ok(())
}

fn refused(members: &str, said: &str) -> Result<(), String> {
    match built(members) {
        Err(err) if err.to_string().contains(said) => Ok(()),
        other => Err(format!("{:?}, want {said}", other.map(|part| part.fields))),
    }
}

#[test]
fn one_equation_settles_one_unknown() -> Result<(), String> {
    holds(
        "wall: Length in 2 mm..40 mm\nstress = p * r / wall\nmass_side = wall * 2\nrequire stress == 160 MPa\nrequire wall > 5 mm",
        &[("wall", 0.0125), ("mass_side", 0.025)],
    )
}

#[test]
fn a_chain_settles_in_order() -> Result<(), String> {
    holds(
        "a: Length in 1 mm..100 mm\nb: Length in 1 mm..100 mm\nrequire a * b == 600 mm^2\nrequire b * 2 == 60 mm",
        &[("a", 0.02), ("b", 0.03)],
    )
}

#[test]
fn equations_settle_together() -> Result<(), String> {
    holds(
        "ra: Force in 0 N..20 kN\nrb: Force in 0 N..20 kN\nrequire ra + rb == 12 kN\nrequire ra * 0.3 m == rb * 0.6 m",
        &[("ra", 8000.0), ("rb", 4000.0)],
    )?;
    holds(
        "x: Ratio in 0.5..4.0\ny: Ratio in 0.5..4.0\nrequire x ^ 2 + y ^ 2 == 13.0\nrequire x * 3.0 == y * 2.0",
        &[("x", 2.0), ("y", 3.0)],
    )
}

#[test]
fn what_cannot_be_settled_stops_the_build() -> Result<(), String> {
    refused("wall: Length in 1 mm..9 mm\nrequire p * r / wall == 160 MPa", "no value in its range")?;
    refused("wall: Length\nrequire wall * 2 == 8 mm", "give it a range")?;
    refused("wall: Length in 1 mm..9 mm", "no `require a == b` names it")?;
    refused("n: Count in 1..9\nrequire n * 2 == 8", "whole numbers")?;
    refused("x: Ratio in -3.0..3.0\nrequire x ^ 2 == 4.0", "2 values in its range")?;
    refused("a: Length in 1 mm..9 mm\nb: Length in 1 mm..9 mm\nrequire a + b == 8 mm", "1 equations for 2 unknowns")?;
    refused("wall: Length in 2 mm..40 mm\nrequire p * r / wall == 160 MPa\nrequire wall > 20 mm, \"too thin\"", "too thin")
}

#[test]
fn the_text_of_a_rule_carries_its_numbers() -> Result<(), String> {
    refused(
        "wall = 3 mm\nrequire wall >= 5 mm, \"the wall is ${wall / (1 mm)} mm and needs 5 mm\"",
        "the wall is 3 mm and needs 5 mm",
    )?;
    refused("wall = 6 mm\nrequire wall >= 5 mm, \"the wall is ${wall}\"", "size with a unit")
}
