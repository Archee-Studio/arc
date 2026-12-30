#![expect(clippy::panic_in_result_fn, reason = "integration tests use assert macros with Result")]

use std::fs;

use arc_kernel::mesh::Skin;
use arc_machine::{Machine, machine};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");

fn made(file: &str, (old, new): (&str, &str)) -> Result<Machine, String> {
    let read = |name: &str| {
        let text = fs::read_to_string(format!("{DATA}{name}")).ok()?;
        Some(text.replace(old, new))
    };
    machine(file, &read, None).map_err(|err| err.to_string())
}

fn skins(made: &Machine) -> Result<Vec<(String, Skin)>, String> {
    made.skins().map_err(|err| err.to_string())
}

fn own<'a>(skins: &'a [(String, Skin)], name: &str) -> Result<&'a Skin, String> {
    let found = skins.iter().find(|(path, _)| path.ends_with(name));
    found.map(|(_, skin)| skin).ok_or_else(|| format!("no `{name}`"))
}

fn crests(skin: &Skin, x: f64, tip: f64, middle: (f64, f64)) -> usize {
    let mut turns: Vec<f64> = skin
        .points
        .iter()
        .filter(|p| (p.x - x).abs() < 1e-6)
        .map(|p| (p.y - middle.0, p.z - middle.1))
        .filter(|(y, z)| y.hypot(*z) > tip - 0.05)
        .map(|(y, z)| z.atan2(y))
        .collect();
    turns.sort_by(f64::total_cmp);
    let wide = 0.045;
    let steps = turns.iter().zip(turns.iter().skip(1));
    let breaks = steps.filter(|(a, b)| *b - *a > wide).count();
    let round = turns.first().zip(turns.last());
    let seam = round.is_some_and(|(a, b)| a + std::f64::consts::TAU - b > wide);
    breaks + usize::from(seam)
}

#[test]
fn a_solid_gear_has_every_tooth_and_the_design_keeps_its_circles() -> Result<(), String> {
    let train = made("train.arcl", ("", ""))?;
    let skins = skins(&train)?;
    let away = 84.0 / 15.0_f64.to_radians().cos();
    let tip = |teeth: f64| teeth / 15.0_f64.to_radians().cos() + 2.0;
    assert_eq!(crests(own(&skins, "fast.wheel")?, 60.0, tip(24.0), (0.0, 0.0)), 24);
    let far = own(&skins, "slow.wheel")?;
    let sides = [(away, 0.0), (0.0, away), (-away, 0.0), (0.0, -away)];
    assert!(sides.into_iter().any(|side| crests(far, 60.0, tip(60.0), side) == 60));
    let smooth = train.bodies.iter().flat_map(|body| &body.leaves);
    assert!(smooth.into_iter().all(|leaf| leaf.shape.outline().vertices.len() < 40));
    Ok(())
}

#[test]
fn a_bearing_is_two_rings_a_cage_and_separate_balls() -> Result<(), String> {
    let skins = skins(&made("train.arcl", ("", ""))?)?;
    let count = |part: &str| skins.iter().filter(|(path, _)| path.contains(part)).count();
    assert_eq!(count("fast.brg.balls#"), 8);
    let rest = ["fast.brg.inner", "fast.brg.outer", "fast.brg.cage"];
    assert!(rest.into_iter().all(|part| count(part) == 1));
    Ok(())
}

#[test]
fn a_fit_and_a_bearing_say_what_turns_and_tooth_counts_say_how_fast() -> Result<(), String> {
    let motion = made("train.arcl", ("", ""))?.motion;
    let speeds: Vec<Option<f64>> = motion.turning.iter().map(|spin| spin.speed).collect();
    assert_eq!(speeds, vec![Some(1.0), Some(-0.4)]);
    let first = motion.turning.first().ok_or("nothing turns")?;
    let turns = |name: &str| first.parts.iter().any(|part| part.ends_with(name));
    assert!(turns("train.fast") && turns("fast.wheel") && turns("fast.brg.inner"));
    assert!(!turns("fast.brg.outer"));
    assert!(motion.unsaid.iter().any(|part| part.ends_with("fast.brg.outer")));
    assert!(motion.faults.is_empty());
    let same = made("train.arcl", ("helix: -lean", "helix: lean"))?.motion;
    assert_eq!(same.faults.len(), 1);
    let loose = made("train.arcl", ("30 mm @ k6", "30 mm @ g6"))?.motion;
    assert!(loose.turning.iter().all(|spin| spin.speed.is_none() || spin.parts.len() == 1));
    Ok(())
}

#[test]
fn a_worm_has_a_thread_and_its_wheel_has_teeth() -> Result<(), String> {
    let screw = made("screw.arcl", ("", ""))?;
    let blank: f64 = std::f64::consts::PI * 900.0 * 80.0;
    let threaded = own(&skins(&screw)?, "screw")?.weight().volume;
    assert!((0.60..0.85).contains(&(threaded / blank)), "{threaded}");
    let wheel = made("wheel.arcl", ("", ""))?;
    let solid = skins(&wheel)?;
    assert_eq!(crests(own(&solid, "wheel")?, 0.0, 107.0, (0.0, 0.0)), 40);
    Ok(())
}

#[test]
fn a_mesh_places_a_gear_checks_a_placed_one_and_lets_the_teeth_run_in_each_other() -> Result<(), String> {
    let pair = made("mesh.arcl", ("", ""))?;
    let found = pair.motion.pairs.first().ok_or("no pair")?;
    assert_eq!(found.teeth, (24.0, 60.0));
    assert!(pair.motion.faults.is_empty());
    let wheel = pair.bodies.iter().find(|body| body.path.ends_with("wheel"));
    let span = wheel.and_then(arc_kernel::solid::Body::bounds).ok_or("no wheel")?;
    let far = 84.0 / 15.0_f64.to_radians().cos();
    let middle = (span.low + span.high) * 0.5;
    assert!((middle.x - 32.0).abs() < 1e-6 && (middle.y.hypot(middle.z) - far).abs() < 1e-3, "{middle:?}");
    assert_eq!(pair.design.shared, [["mesh.wheel", "mesh.pinion"]]);
    let hint = pair.design.root.mesh_hint("mesh.pinion", "mesh.wheel").unwrap_or_default();
    assert!(hint.ends_with("join pinion on wheel { mesh = true }"), "{hint}");
    assert_eq!(pair.design.root.mesh_hint("mesh.fast", "mesh.wheel"), None);
    let refused = |change: (&str, &str), said: &str| {
        let err = made("mesh.arcl", change).err().unwrap_or_default();
        if err.contains(said) { Ok(()) } else { Err(err) }
    };
    refused(("helix: -lean", "helix: lean"), "lean opposite ways: helix = -15 deg for `wheel`")?;
    refused(("module: 2 mm, teeth: 60", "module: 3 mm, teeth: 60"), "their modules are 3 mm and 2 mm")?;
    refused(("join wheel on slow", "join slow on fast.end {\n at = 85 mm\n }\n join wheel on slow"), "stand 85 mm apart, but 24 and 60 teeth of module 2 mm at a helix of 15 deg need 86.963 mm")?;
    refused(("join wheel on pinion", "join slow on pinion"), "`slow` has no teeth")
}
