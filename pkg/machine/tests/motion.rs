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

fn from_source(name: &str, source: &str) -> Result<Machine, String> {
    let owned = source.to_owned();
    let read = |path: &str| (path == name).then(|| owned.clone());
    machine(name, &read, None).map_err(|err| err.to_string())
}

fn split_gearbox_source(lean_r: &str, teeth_r: u32, spur_gap: &str) -> String {
    format!(
        "use std.mcad.bearings.rolling.{{bearing}}\n\
         use std.mcad.drives.gear.{{gear}}\n\
         use std.mcad.shape.{{cylinder}}\n\
         pub part ShaftI(lean: Angle) {{\n\
             shaft = cylinder(d: 30 mm @ k6, length: 240 mm)\n\
             ba = bearing(size: .B6206)\n\
             bb = bearing(size: .B6206)\n\
             p1l = gear(module: 2 mm, teeth: 18, helix: lean, width: 28 mm, bore: 30 mm, solid: true)\n\
             p1r = gear(module: 2 mm, teeth: 18, helix: {lean_r}, width: 28 mm, bore: 30 mm, solid: true)\n\
             join ba on shaft {{ at = 10 mm }}\n\
             join bb on shaft {{ at = 214 mm }}\n\
             join p1l on shaft {{ at = 40 mm }}\n\
             join p1r on shaft {{ at = 160 mm }}\n\
         }}\n\
         pub part ShaftII(lean: Angle) {{\n\
             shaft = cylinder(d: 30 mm @ k6, length: 240 mm)\n\
             ba = bearing(size: .B6206)\n\
             bb = bearing(size: .B6206)\n\
             w2l = gear(module: 2 mm, teeth: 81, helix: -lean, width: 28 mm, bore: 30 mm, solid: true)\n\
             w2r = gear(module: 2 mm, teeth: {teeth_r}, helix: lean, width: 28 mm, bore: 30 mm, solid: true)\n\
             p2s = gear(module: 3 mm, teeth: 25, helix: 0 deg, width: 28 mm, bore: 30 mm, solid: true)\n\
             join ba on shaft {{ at = 10 mm }}\n\
             join bb on shaft {{ at = 214 mm }}\n\
             join w2l on shaft {{ at = 40 mm }}\n\
             join w2r on shaft {{ at = 160 mm }}\n\
             join p2s on shaft {{ at = 100 mm }}\n\
         }}\n\
         pub part ShaftIII() {{\n\
             shaft = cylinder(d: 30 mm @ k6, length: 240 mm)\n\
             ba = bearing(size: .B6206)\n\
             bb = bearing(size: .B6206)\n\
             w3s = gear(module: 3 mm, teeth: 56, helix: 0 deg, width: 28 mm, bore: 30 mm, solid: true)\n\
             join ba on shaft {{ at = 10 mm }}\n\
             join bb on shaft {{ at = 214 mm }}\n\
             join w3s on shaft {{ at = 100 mm }}\n\
         }}\n\
         pub part SplitBox() {{\n\
             let lean = 37.627 deg\n\
             let a1 = 2 mm * (18 + 81) / (2 * cos(lean))\n\
             let a2 = {spur_gap}\n\
             s1 = ShaftI(lean: lean)\n\
             s2 = ShaftII(lean: lean)\n\
             s3 = ShaftIII()\n\
             join s2.shaft on s1.shaft {{\n\
                 at = 0 mm\n\
                 across = a1\n\
                 overlap = [s1.p1l, s1.p1r]\n\
             }}\n\
             join s3.shaft on s2.shaft {{\n\
                 at = 0 mm\n\
                 across = a2\n\
                 overlap = [s2.p2s]\n\
             }}\n\
         }}\n"
    )
}

#[test]
fn split_gearbox_three_shaft_train_ratio_thrust_and_swept_clean() -> Result<(), String> {
    let src = split_gearbox_source("-lean", 81, "3 mm * (25 + 56) / 2");
    let m = from_source("split.arcl", &src)?.motion;
    assert_eq!(m.pairs.len(), 3, "{:?}", m.pairs);
    assert!(m.swept_checks >= 3, "swept_checks={}", m.swept_checks);
    assert!(m.faults.is_empty(), "faults={:?}", m.faults);
    let r12 = m.ratio("s1", "s2").ok_or("no s1/s2 ratio")?;
    let r23 = m.ratio("s2", "s3").ok_or("no s2/s3 ratio")?;
    let r13 = m.ratio("s1", "s3").ok_or("no s1/s3 ratio")?;
    assert!((r12 + 4.5).abs() < 1e-9, "r12={r12}");
    assert!((r23 + 2.24).abs() < 1e-9, "r23={r23}");
    assert!((r13 - 10.08).abs() < 1e-9, "r13={r13}");
    assert_eq!(m.turning.len(), 3, "{:?}", m.turning);
    for spin in &m.turning {
        assert!(spin.axial.abs() < 1e-9, "axial thrust did not cancel: {:?}", spin);
        assert!(spin.force_error < 1e-9, "force residual: {:?}", spin);
        assert!(spin.moment_error < 1e-9, "moment residual: {:?}", spin);
        let ([r0, r1], ax) = spin.load_at(100.0);
        assert!(ax.abs() < 1e-7 && r0.size() > 0.0 && r1.size() > 0.0);
    }
    Ok(())
}

#[test]
fn split_gearbox_catches_hand_mismatch_and_parallel_ratio_bind() -> Result<(), String> {
    let bad_hand = split_gearbox_source("lean", 81, "3 mm * (25 + 56) / 2");
    let mh = from_source("bad_hand.arcl", &bad_hand)?.motion;
    assert!(mh.faults.iter().any(|f| f.contains("lean opposite ways")), "{:?}", mh.faults);
    let bad_env = split_gearbox_source("-lean", 80, "3 mm * (25 + 56) / 2");
    let me = from_source("bad_env.arcl", &bad_env)?.motion;
    assert!(me.faults.iter().any(|f| f.contains("swept teeth") && f.contains("collide")), "{:?}", me.faults);
    let bind = "\
        use std.mcad.drives.gear.{gear}\n\
        use std.mcad.shape.{cylinder}\n\
        pub part In() {\n\
            let lean = 15 deg\n\
            shaft = cylinder(d: 20 mm @ k6, length: 120 mm)\n\
            p1 = gear(module: 2 mm, teeth: 18, helix: lean, width: 20 mm, bore: 20 mm, solid: true)\n\
            p2 = gear(module: 2 mm, teeth: 18, helix: -lean, width: 20 mm, bore: 20 mm, solid: true)\n\
            join p1 on shaft { at = 15 mm }\n\
            join p2 on shaft { at = 75 mm }\n\
        }\n\
        pub part Out() {\n\
            let lean = 15 deg\n\
            shaft = cylinder(d: 20 mm @ k6, length: 120 mm)\n\
            w1 = gear(module: 2 mm, teeth: 81, helix: -lean, width: 20 mm, bore: 20 mm, solid: true)\n\
            w2 = gear(module: 2 mm, teeth: 80, helix: lean, width: 20 mm, bore: 20 mm, solid: true)\n\
            join w1 on shaft { at = 15 mm }\n\
            join w2 on shaft { at = 75 mm }\n\
        }\n\
        pub part Bind() {\n\
            let a = 2 mm * (18 + 81) / (2 * cos(15 deg))\n\
            s1 = In()\n\
            s2 = Out()\n\
            join s2.shaft on s1.shaft {\n\
                at = 0 mm\n\
                across = a\n\
                overlap = [s1.p1, s1.p2]\n\
            }\n\
        }\n";
    let mr = from_source("bind.arcl", bind)?.motion;
    assert!(mr.faults.iter().any(|f| f.contains("ratio mismatch")), "{:?}", mr.faults);
    Ok(())
}

#[test]
fn tight_center_distance_reports_swept_tooth_clash() -> Result<(), String> {
    let src = "\
        use std.mcad.drives.gear.{gear}\n\
        use std.mcad.shape.{cylinder}\n\
        pub part Line() {\n\
            shaft = cylinder(d: 20 mm @ k6, length: 40 mm)\n\
            wheel = gear(module: 2 mm, teeth: 24, width: 20 mm, bore: 20 mm, solid: true)\n\
            join wheel on shaft { at = 10 mm }\n\
        }\n\
        pub part Tight() {\n\
            s1 = Line()\n\
            s2 = Line()\n\
            join s2.shaft on s1.shaft {\n\
                at = 0 mm\n\
                across = 47 mm\n\
                overlap = [s1.wheel]\n\
            }\n\
        }\n";
    let m = from_source("tight.arcl", src)?.motion;
    assert!(m.swept_checks >= 1);
    assert!(m.faults.iter().any(|f| f.contains("swept teeth") && f.contains("clash")), "{:?}", m.faults);
    Ok(())
}
