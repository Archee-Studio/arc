#![expect(clippy::panic_in_result_fn, reason = "integration tests use assert macros with Result")]

use std::fs;

use arc_kernel::solid::{Body, V3};
use arc_machine::machine;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");

fn solid(file: &str) -> Result<(Body, V3), String> {
    let read = |name: &str| fs::read_to_string(format!("{DATA}{name}")).ok();
    let made = machine(file, &read, None).map_err(|err| err.to_string())?;
    let own = made.bodies.first().cloned().ok_or("no body")?;
    let low = own.bounds().map(|span| span.low).ok_or("nothing is drawn")?;
    Ok((own, low))
}

#[test]
fn a_round_on_a_long_edge_goes_on_round_the_corners_of_a_wide_flange() -> Result<(), String> {
    let (own, low) = solid("rim.arcl")?;
    let there = |x: f64, y: f64, z: f64| own.contains(low + V3::new(x, y, z));
    assert!(there(469.0, 160.0, 8.0));
    assert!(!there(469.0, 0.3, 15.8));
    assert!(!there(469.0, 321.7, 15.8));
    assert!(there(469.0, 0.3, 8.0));
    Ok(())
}

#[test]
fn a_round_ends_where_the_next_edge_that_was_not_named_has_no_room() -> Result<(), String> {
    let (own, low) = solid("ledge.arcl")?;
    let there = |x: f64, y: f64, z: f64| own.contains(low + V3::new(x, y, z));
    assert!(!there(0.3, 161.0, 15.8));
    assert!(!there(11.9, 11.9, 15.8));
    assert!(there(469.0, 0.3, 15.8));
    Ok(())
}
