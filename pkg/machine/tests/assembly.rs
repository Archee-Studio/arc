use arc_kernel::mesh::AssemblyOrderReport;
use arc_machine::{Clashes, machine};

const PARTS: &str = include_str!("data/assembly.arcl");

fn judged(call: &str) -> Result<(Clashes, AssemblyOrderReport), String> {
    let text = format!("{PARTS}\npub part Bench() {{\n    it = {call}\n}}\n");
    let read = |_: &str| Some(text.clone());
    let made = machine("bench.arcl", &read, None).map_err(|why| why.to_string())?;
    let solids = made.design.solids(&made.bodies).map_err(|why| why.to_string())?;
    let clashes = solids.clashes(0.0).map_err(|why| why.to_string())?;
    let order = solids.order(None).map_err(|why| why.to_string())?;
    Ok((clashes, order))
}

fn met(call: &str) -> Result<usize, String> {
    Ok(judged(call)?.0.met.len())
}

fn blocked(call: &str) -> Result<Vec<String>, String> {
    Ok(judged(call)?.1.blocked)
}

#[test]
fn touching_is_no_clash_and_the_limit_is_one() {
    assert_eq!(met("Stack()"), Ok(0));
    assert_eq!(met("Stack(sink: 0.14 mm)"), Ok(0));
    assert_eq!(met("Stack(sink: 0.15 mm)"), Ok(1));
}

#[test]
fn a_taper_pin_fits_its_own_hole_and_no_straight_one() {
    assert_eq!(met("Pinned()"), Ok(0));
    assert_eq!(met("Pinned(tapered: false)"), Ok(1));
}

#[test]
fn a_slim_ring_springs_out_of_its_groove_and_a_plate_does_not() {
    assert_eq!(blocked("Clip()"), Ok(Vec::new()));
    assert_eq!(blocked("Clip(d: 40 mm)").map(|items| items.len()), Ok(2));
}

#[test]
fn parts_that_hold_each_other_leave_as_one_group() {
    let found = judged("Captured()");
    assert!(found.as_ref().is_ok_and(|(_, order)| {
        order.blocked.is_empty() && order.complete && order.order.iter().any(|step| step.with.len() == 2)
    }), "{found:?}");
}

#[test]
fn a_part_turns_a_corner_when_the_way_is_wide_enough() {
    let found = judged("Corner()");
    assert!(found.as_ref().is_ok_and(|(_, order)| {
        order.blocked.is_empty() && order.order.iter().any(|step| !step.first.is_empty())
    }), "{found:?}");
    assert_eq!(blocked("Corner(door: 12 mm)").map(|items| items.len()), Ok(2));
}
