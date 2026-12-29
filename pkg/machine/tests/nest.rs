use std::fs;

use arc_machine::{Machine, machine};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");

fn made(file: &str, (old, new): (&str, &str)) -> Result<Machine, String> {
    let read = |name: &str| {
        let text = fs::read_to_string(format!("{DATA}{name}")).ok()?;
        Some(text.replace(old, new))
    };
    machine(file, &read, None).map_err(|err| err.to_string())
}

fn paths(made: &Machine) -> Vec<&str> {
    made.bodies.iter().map(|body| body.path.as_str()).collect()
}

fn leaves(made: &Machine, name: &str) -> usize {
    let all = made.bodies.iter().flat_map(|body| &body.leaves);
    all.filter(|leaf| leaf.path.ends_with(name)).count()
}

fn reaches(made: &Machine) -> f64 {
    let spans = made.bodies.iter().filter_map(arc_kernel::solid::Body::bounds);
    spans.map(|span| span.high.x).fold(0.0, f64::max)
}

#[test]
fn a_shape_inside_if_is_there_only_when_the_condition_holds() -> Result<(), String> {
    let with = made("bracket.arcl", ("", ""))?;
    assert_eq!((leaves(&with, ".dowel"), leaves(&with, ".lip")), (2, 0));
    let without = made("bracket.arcl", ("Bool = true", "Bool = false"))?;
    assert_eq!((leaves(&without, ".dowel"), leaves(&without, ".lip")), (0, 1));
    assert_eq!(leaves(&without, ".knob"), 0);
    Ok(())
}

#[test]
fn a_part_that_contains_itself_shows_every_stage() -> Result<(), String> {
    let shaft = made("shaft.arcl", ("", ""))?;
    assert_eq!(shaft.bodies.len(), 3, "{:?}", paths(&shaft));
    assert!((reaches(&shaft) - 75.0).abs() < 1e-6);
    Ok(())
}
