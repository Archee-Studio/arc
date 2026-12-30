use std::fs;

use arc_compiler::air::SemVer;
use arc_compiler::check::compile_unit;
use arc_compiler::link::{LinkedOutput, WorkspacePolicy, link_machine};
use arc_machine::{Machine, machine};
use arc_paper::drawn;

const KIT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../std/kits/gearbox/");
const PIN: &str = "use std.mcad.shape.cylinder

pub part Pin(d: length = 20 mm per \"order 7\", long: length = 60 mm) {
  shank = cylinder(d: d @ h7, length: long)
  head = cylinder(d: 2 * d, length: 8 mm)
  join head.start on shank.end
}
";

fn linked(source: &str, machine: &Machine) -> Result<LinkedOutput, String> {
    let unit = compile_unit("design", SemVer::new(0, 1, 0), &[("design.arcl", source)])
        .map_err(|err| err.to_string())?;
    let units = [unit.packet.bytes.as_slice()];
    link_machine(&units, &WorkspacePolicy::default(), Some(machine.pack()))
        .map_err(|err| err.to_string())
}

fn pin(source: &str) -> Result<Machine, String> {
    machine("pin.arcl", &|_| Some(source.to_owned()), None).map_err(|err| err.to_string())
}

fn svg(machine: Machine) -> Result<String, String> {
    Ok(drawn(machine).map_err(|err| err.to_string())?.draw().svg())
}

fn same(made: Machine, air: &[u8]) -> Result<(), String> {
    let back = Machine::from_air(air).map_err(|err| err.to_string())?;
    if back != made || back.pack() != made.pack() {
        return Err("the machine changed on its way through .air".to_owned());
    }
    if svg(back)? != svg(made)? {
        return Err("the drawing changed on its way through .air".to_owned());
    }
    Ok(())
}

fn check(ok: bool, msg: impl FnOnce() -> String) -> Result<(), String> {
    if ok { Ok(()) } else { Err(msg()) }
}

#[test]
fn a_small_part_comes_back_whole_and_another_size_is_another_digest() -> Result<(), String> {
    let first = linked(PIN, &pin(PIN)?)?;
    let again = linked(PIN, &pin(PIN)?)?;
    let longer = linked(PIN, &pin(&PIN.replace("60 mm", "61 mm"))?)?;
    check(first.packet.bytes == again.packet.bytes, || "packet bytes differ".to_owned())?;
    check(first.world_digest != longer.world_digest, || "world digest did not change".to_owned())?;
    check(
        first.packet.header.body_id != longer.packet.header.body_id,
        || "body id did not change".to_owned(),
    )?;
    same(pin(PIN)?, &first.packet.bytes)
}

#[test]
fn a_gearbox_comes_back_whole() -> Result<(), String> {
    let read = |file: &str| fs::read_to_string(format!("{KIT}{file}")).ok();
    let made = machine("golden.arcl", &read, None).map_err(|err| err.to_string())?;
    let air = linked(PIN, &made)?.packet.bytes;
    same(made, &air)
}

#[test]
fn a_part_tells_its_sizes_limits_and_reasons() -> Result<(), String> {
    let made = pin(PIN)?;
    let parts = made.parts();
    let part = parts.first().ok_or("no part")?;
    let given = part.sizes.iter().find(|size| size.name == "d");
    check(
        given.and_then(|size| size.per) == Some("per \"order 7\""),
        || format!("unexpected reason: {:?}", given.and_then(|size| size.per)),
    )?;
    let shank = part.sizes.iter().find(|size| size.name == "shank.d");
    check(
        shank.and_then(|size| size.limits) == Some((0.0, -0.021)),
        || format!("unexpected limits: {:?}", shank.and_then(|size| size.limits)),
    )?;
    let order: Vec<(&str, usize)> = made
        .design
        .order
        .iter()
        .map(|step| (step.path.as_str(), step.on.len()))
        .collect();
    check(
        order == [("pin.shank", 0), ("pin.head", 1)],
        || format!("unexpected order: {order:?}"),
    )?;
    check(part.joins.len() == 1, || format!("unexpected joins: {}", part.joins.len()))?;
    Ok(())
}

#[test]
fn a_damaged_file_is_refused() -> Result<(), String> {
    let mut air = linked(PIN, &pin(PIN)?)?.packet.bytes;
    if let Some(byte) = air.last_mut() {
        *byte ^= 1;
    }
    check(Machine::from_air(&air).is_err(), || "damaged file was accepted".to_owned())?;
    Ok(())
}
