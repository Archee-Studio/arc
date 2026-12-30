use std::fs;

use arc_machine::machine;
use arc_kernel::solid::V3;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");

#[test]
fn a_round_on_a_long_edge_goes_on_round_the_corners_of_a_wide_flange() -> Result<(), String> {
    let read = |name: &str| fs::read_to_string(format!("{DATA}{name}")).ok();
    let made = machine("rim.arcl", &read, None).map_err(|err| err.to_string())?;
    let own = made.bodies.iter().find(|own| own.path == "rim").ok_or("no rim")?;
    let low = own.bounds().map(|span| span.low).ok_or("nothing is drawn")?;
    let there = |x: f64, y: f64, z: f64| own.contains(V3::new(low.x + x, low.y + y, low.z + z));
    assert!(there(469.0, 160.0, 8.0));
    assert!(!there(469.0, 0.3, 15.8));
    assert!(!there(469.0, 321.7, 15.8));
    assert!(there(469.0, 0.3, 8.0));
    Ok(())
}
