#![expect(clippy::panic_in_result_fn, reason = "integration tests use assert macros with Result")]

use std::fs;

use arc_compiler::air::SemVer;
use arc_compiler::check::compile_unit;
use arc_compiler::link::{WorkspacePolicy, link_machine};
use arc_machine::{Machine, machine};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");

fn made(file: &str, (old, new): (&str, &str)) -> Result<Machine, String> {
    let read = |name: &str| {
        let text = fs::read_to_string(format!("{DATA}{name}")).ok()?;
        Some(text.replace(old, new))
    };
    machine(file, &read, None).map_err(|err| err.to_string())
}

fn back(made: &Machine) -> Result<Machine, String> {
    let unit = compile_unit("lid", SemVer::new(0, 1, 0), &[("lid.arcl", "pub part Lid() {}\n")])
        .map_err(|err| err.to_string())?;
    let units = [unit.packet.bytes.as_slice()];
    let air = link_machine(&units, &WorkspacePolicy::default(), Some(made.pack()))
        .map_err(|err| err.to_string())?;
    Machine::from_air(&air.packet.bytes).map_err(|err| err.to_string())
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

fn filled(made: &Machine, path: &str, at: (f64, f64, f64)) -> bool {
    let point = arc_kernel::solid::V3::new(at.0, at.1, at.2);
    let mut own = made.bodies.iter().filter(|body| body.path == path);
    own.any(|body| body.contains(point))
}

#[test]
fn a_part_bound_with_let_is_metal_of_its_host() -> Result<(), String> {
    let wall = made("wall.arcl", ("", ""))?;
    assert_eq!(paths(&wall), ["wall.boss.plug", "wall"]);
    assert!(filled(&wall, "wall", (100.0, 20.0, 20.0)));
    assert!(!filled(&wall, "wall", (100.0, 0.0, 20.0)));
    assert!(!filled(&wall, "wall", (100.0, 0.0, 0.0)));
    let parts = wall.parts();
    let plug = parts.iter().find(|part| part.name == "Plug");
    assert_eq!(plug.map(|part| part.on.clone()), Some(vec!["wall"]));
    let own = parts.iter().find(|part| part.name == "Wall");
    let sizes = own.map(|part| part.sizes.iter().any(|size| size.name == "boss.body.d"));
    assert_eq!(sizes, Some(true));
    let apart = made("wall.arcl", ("let boss", "boss")).err();
    assert!(apart.is_some_and(|said| said.contains("a part of its own")));
    Ok(())
}

#[test]
fn metal_joined_on_a_part_belongs_to_that_part() -> Result<(), String> {
    let cover = made("cover.arcl", ("", ""))?;
    assert_eq!(paths(&cover), ["cover.lid"]);
    assert!(filled(&cover, "cover.lid", (100.0, 0.0, 20.0)));
    assert_eq!(back(&cover)?, cover);
    Ok(())
}

#[test]
fn an_empty_list_of_places_places_none() -> Result<(), String> {
    let bare = made("bracket.arcl", ("[15 mm, 65 mm]", "[]"))?;
    assert_eq!((leaves(&bare, ".dowel"), leaves(&bare, ".base")), (0, 1));
    Ok(())
}

#[test]
fn a_cut_that_removes_nothing_is_refused() -> Result<(), String> {
    assert!(made("clamp.arcl", ("", "")).is_ok());
    for miss in ["bottom = 45 mm", "bottom = 40 mm"] {
        let said = made("clamp.arcl", ("bottom = 20 mm", miss)).err();
        let said = said.unwrap_or_default();
        assert!(said.contains("`clamp.split` removes nothing"), "{said}");
    }
    let inside = made("clamp.arcl", ("d: 12 mm", "d: 8 mm")).err();
    assert!(inside.is_some_and(|said| said.contains("`clamp.ream` removes nothing")));
    Ok(())
}

#[test]
fn metal_joined_in_a_cut_stands_in_it_in_any_order() -> Result<(), String> {
    let boss = "    boss = cylinder(d: 30 mm, length: 20 mm)\n";
    let room = "    room = cut(block(length: 130 mm, width: 70 mm, height: 65 mm))\n";
    let (one, two) = (format!("{boss}{room}"), format!("{room}{boss}"));
    for change in [("", ""), (one.as_str(), two.as_str())] {
        let pillow = made("pillow.arcl", change)?;
        let span = pillow.bodies.first().and_then(arc_kernel::solid::Body::bounds);
        let floor = span.map_or(0.0, |span| span.low.z) + 15.0;
        assert!(filled(&pillow, "pillow", (90.0, 0.0, floor + 19.0)));
        assert!(!filled(&pillow, "pillow", (80.0, 0.0, floor + 19.0)));
        assert!(!filled(&pillow, "pillow", (90.0, 0.0, floor + 21.0)));
        assert!(!filled(&pillow, "pillow", (110.0, 0.0, floor + 1.0)));
    }
    Ok(())
}

#[test]
fn a_boss_meets_the_floor_of_a_rounded_room_with_a_round() -> Result<(), String> {
    let room = ("height: 65 mm)", "height: 65 mm, round: 10 mm, start_round: 10 mm, end_round: 10 mm)");
    let read = |name: &str| {
        let text = fs::read_to_string(format!("{DATA}{name}")).ok()?;
        let foot = "join boss in room.bottom { centred = true, round = 4 mm }";
        Some(text.replace(room.0, room.1).replace("join boss in room.bottom { centred = true }", foot))
    };
    let pillow = machine("pillow.arcl", &read, None).map_err(|err| err.to_string())?;
    let span = pillow.bodies.first().and_then(arc_kernel::solid::Body::bounds);
    let floor = span.map_or(0.0, |span| span.low.z) + 15.0;
    assert!(filled(&pillow, "pillow", (95.5, 0.0, floor + 0.5)));
    assert!(!filled(&pillow, "pillow", (98.0, 0.0, floor + 2.0)));
    assert!(filled(&pillow, "pillow", (16.0, 0.0, floor + 1.0)));
    assert!(!filled(&pillow, "pillow", (26.0, 0.0, floor + 1.0)));
    Ok(())
}

#[test]
fn a_list_of_parts_is_joined_in_one_join() -> Result<(), String> {
    let ribs = made("ribs.arcl", ("", ""))?;
    assert_eq!(paths(&ribs), ["ribs"]);
    let from = ribs.bodies.first().and_then(arc_kernel::solid::Body::bounds).map(|span| span.low);
    let from = from.ok_or("nothing is drawn")?;
    let there = |x: f64, y: f64, z: f64| filled(&ribs, "ribs", (from.x + x, from.y + y, from.z + z));
    for (x, high) in [(24.0, 40.0), (84.0, 60.0), (154.0, 70.0)] {
        assert!(there(x, 87.0, 8.0 + high) && !there(x, 87.0, 14.0 + high), "{x}");
    }
    assert!(!there(54.5, 20.0, 6.0) && there(56.0, 20.0, 6.0));
    assert!(!there(156.0, 20.0, 6.0) && there(158.0, 20.0, 6.0));
    let short = made("ribs.arcl", ("left = [50 mm, 150 mm]", "left = [50 mm]")).err();
    let said = short.unwrap_or_default();
    assert!(said.contains("`left` gives 1 places for the 2 parts of `holes`"), "{said}");
    let apart = made("ribs.arcl", ("let ribs", "ribs"))?;
    assert_eq!(paths(&apart).len(), 4);
    Ok(())
}

#[test]
fn a_hollow_half_dome_is_joined_whole() -> Result<(), String> {
    let cover = made("cover_whole.arcl", ("", ""))?;
    let span = |path: &str| {
        let body = cover.bodies.iter().find(|body| body.path == path);
        body.and_then(arc_kernel::solid::Body::bounds).ok_or(format!("no {path} in {:?}", paths(&cover)))
    };
    let (base, lid) = (span("cover_whole")?, span("cover_whole.lid")?);
    assert!((lid.low.z - base.high.z).abs() < 1e-6, "{lid:?}");
    assert!((lid.high.z - lid.low.z - 60.0).abs() < 1e-6, "{lid:?}");
    assert!((lid.low.x - base.low.x).abs() < 1e-6 && (lid.low.y - base.low.y).abs() < 1e-6, "{lid:?}");
    Ok(())
}

fn probe(file: &str, body: &str, swap: (&str, &str)) -> Result<impl Fn(f64, f64, f64) -> bool, String> {
    let machine = made(file, swap)?;
    let own = machine.bodies.iter().find(|own| own.path == body).cloned();
    let own = own.ok_or(format!("no {body} in {:?}", paths(&machine)))?;
    let low = own.bounds().map(|span| span.low).ok_or("nothing is drawn")?;
    Ok(move |x: f64, y: f64, z: f64| {
        own.contains(arc_kernel::solid::V3::new(low.x + x, low.y + y, low.z + z))
    })
}

#[test]
fn a_leaned_boss_melts_into_its_flange_and_runs_out_at_the_edge() -> Result<(), String> {
    let there = probe("lug.arcl", "lug", ("", ""))?;
    for x in [79.0, 161.0] {
        assert!(there(x, 30.0, 14.5), "{x}");
        assert!(!there(x, 30.0, 17.0), "{x}");
    }
    for x in [75.5, 164.5] {
        assert!(!there(x, 30.0, 14.5), "{x}");
    }
    assert!(!there(120.0, -0.1, 14.5) && !there(79.0, 1.0, 14.5));
    assert!(there(120.0, 10.0, 53.0) && !there(120.0, 4.0, 53.5));
    let bare = probe("lug.arcl", "lug", ("        round = 4 mm\n", ""))?;
    assert!(!bare(79.0, 30.0, 14.5));
    Ok(())
}

#[test]
fn an_eye_plate_melts_into_a_round_lid() -> Result<(), String> {
    let there = probe("eye.arcl", "eye", ("", ""))?;
    let far = 120.0 / 2.0_f64.sqrt();
    let at = |out: f64| (120.0 - (120.0 + out) / 2.0_f64.sqrt(), (120.0 + out) / 2.0_f64.sqrt());
    assert!(there(120.0 - far + 5.0, 60.0, far - 5.0));
    let ((x, z), (wide, high)) = (at(-3.0), at(3.0));
    assert!(there(x, 49.0, z), "the round of the plate fills the corner on the lid");
    assert!(!there(wide, 48.0, high));
    let bare = probe("eye.arcl", "eye", ("        round = 6 mm\n", ""))?;
    assert!(there(x, 49.0, z) && bare(x, 60.0, z));
    Ok(())
}

#[test]
fn the_round_of_a_leaned_end_follows_it_and_spares_the_neighbour() -> Result<(), String> {
    let there = probe("lean.arcl", "lean", ("", ""))?;
    let lean = 8.0_f64.to_radians().tan();
    assert!(there(80.0, 20.0 * lean + 0.3, 40.0) && !there(80.0, 20.0 * lean - 0.3, 40.0));
    assert!(!there(80.0, 60.0 - 49.0 * lean - 0.8, 69.5));
    assert!(there(80.0, 60.0 - 49.0 * lean - 6.0, 69.5));
    assert!(there(80.0, 49.0 * lean + 0.8, 69.5));
    for z in [30.0, 50.0, 79.0] {
        assert!(there(120.5, 59.5, z), "{z}");
    }
    Ok(())
}

#[test]
fn a_round_with_no_room_anywhere_is_still_refused() {
    let wide = made("lug.arcl", ("round = 4 mm", "round = 60 mm")).err().unwrap_or_default();
    assert!(wide.contains("a round of 60 mm does not fit"), "{wide}");
}

#[test]
fn a_wall_flush_with_the_rounded_end_of_its_foot_leaves_no_notch() -> Result<(), String> {
    let there = probe("foot.arcl", "foot", ("", ""))?;
    for x in [0.3, 130.0, 259.7] {
        assert!(there(x, 80.0, 29.5) && there(x, 38.0, 30.2), "{x}");
        assert!(!there(x, 32.0, 32.5), "{x}");
    }
    assert!(!there(0.3, 20.0, 29.5) && there(6.0, 20.0, 29.5));
    Ok(())
}

#[test]
fn a_round_runs_on_behind_a_rib_that_stands_across_it() -> Result<(), String> {
    let there = probe("rib.arcl", "rib", ("", ""))?;
    for x in [60.0, 74.5, 76.0, 84.0, 85.5, 100.0] {
        assert!(there(x, 57.0, 16.5), "{x}");
    }
    Ok(())
}

#[test]
fn a_boss_at_the_border_of_a_rounded_flange_keeps_its_rounds() -> Result<(), String> {
    let there = probe("brim.arcl", "brim", ("", ""))?;
    for x in [79.0, 161.0] {
        assert!(there(x, 30.0, 14.5) && !there(x, 30.0, 17.0), "{x}");
    }
    assert!(!there(120.0, 0.3, 13.7) && !there(120.0, 3.9, 14.5));
    assert!(there(120.0, 5.0, 14.5));
    Ok(())
}

#[test]
fn a_cast_part_gets_its_inner_rounds_by_itself() -> Result<(), String> {
    let there = probe("cast.arcl", "bracket", ("", ""))?;
    for (x, y, z) in [(39.5, 70.0, 14.5), (94.5, 20.0, 14.5), (99.0, 39.5, 74.5), (94.5, 39.5, 40.0)] {
        assert!(there(x, y, z), "{x} {y} {z}");
    }
    assert!(!there(36.9, 70.0, 14.5) && !there(99.0, 39.5, 77.1));
    let bare = probe("cast.arcl", "bracket", ("kind: \"cast\"", "kind: \"part\""))?;
    assert!(!bare(39.5, 70.0, 14.5) && !bare(94.5, 20.0, 14.5));
    let off = probe("cast.arcl", "bracket", ("left = 40 mm", "left = 40 mm\n        round = 0 mm"))?;
    assert!(!off(39.5, 70.0, 14.5) && off(94.5, 20.0, 14.5));
    let own = probe("cast.arcl", "bracket", ("left = 40 mm", "left = 40 mm\n        round = 8 mm"))?;
    assert!(own(33.9, 70.0, 14.05) && own(39.9, 70.0, 20.0));
    Ok(())
}

#[test]
fn a_cast_round_is_closed_at_both_ends_or_not_made() -> Result<(), String> {
    let there = probe("gusset.arcl", "gusset", ("", ""))?;
    for (x, y, z) in [
        (85.3, 57.5, 205.0),
        (85.5, 8.6, 16.5),
        (125.5, 57.5, 110.0),
        (85.5, 55.88, 18.12),
    ] {
        assert!(there(x, y, z), "{x} {y} {z}");
    }
    for (x, y, z) in [(85.3, 57.5, 209.6), (85.5, 7.5, 16.5), (80.0, 7.5, 16.5)] {
        assert!(!there(x, y, z), "{x} {y} {z}");
    }
    let foot = "back = 0 mm\n        bottom = 0 mm";
    let typed = format!("{foot}\n        round = 8 mm");
    let typed = probe("gusset.arcl", "gusset", (foot, &typed))?;
    assert!(typed(85.5, 54.95, 19.05) && typed(20.0, 55.8, 18.2) && !there(20.0, 55.8, 18.2));
    Ok(())
}

#[test]
fn a_foot_round_that_cannot_close_beside_a_flush_plate_is_not_made() -> Result<(), String> {
    let there = probe("hood.arcl", "hood", ("", ""))?;
    assert!(there(180.0, 90.0, 100.0) && there(10.0, 90.0, 14.0));
    assert!(there(64.4, 101.0, 85.56));
    for y in [80.5, 90.0, 99.5] {
        assert!(!there(29.0, y, 16.0) && !there(331.0, y, 16.0), "{y}");
    }
    Ok(())
}

fn box_of(made: &Machine) -> Vec<f64> {
    let spans = made.bodies.iter().filter_map(arc_kernel::solid::Body::bounds);
    let all: Vec<_> = spans.flat_map(|span| [span.low, span.high]).collect();
    let fold = |pick: fn(f64, f64) -> f64, at: fn(&arc_kernel::solid::V3) -> f64, start: f64| {
        all.iter().map(at).fold(start, pick)
    };
    vec![
        fold(f64::min, |p| p.x, f64::MAX),
        fold(f64::min, |p| p.y, f64::MAX),
        fold(f64::min, |p| p.z, f64::MAX),
        fold(f64::max, |p| p.x, f64::MIN),
        fold(f64::max, |p| p.y, f64::MIN),
        fold(f64::max, |p| p.z, f64::MIN),
    ]
}

#[test]
fn the_rounds_of_a_cast_part_do_not_change_its_box() -> Result<(), String> {
    let with = made("cast.arcl", ("", ""))?;
    let without = made("cast.arcl", ("kind: \"cast\"", "kind: \"part\""))?;
    let grown = |made: &Machine| made.bodies.iter().map(|body| body.leaves.len()).sum::<usize>();
    assert!(grown(&with) > grown(&without));
    for (a, b) in box_of(&with).iter().zip(box_of(&without)) {
        assert!((a - b).abs() < 1e-6, "{a} {b}");
    }
    Ok(())
}

#[test]
fn what_lies_wholly_inside_the_metal_is_told() -> Result<(), String> {
    assert!(made("slot.arcl", ("", "")).is_ok());
    let deep = made("slot.arcl", ("lift = 0 mm", "lift = -8 mm")).err().unwrap_or_default();
    assert!(deep.contains("`slot.slot` is shut in on all sides inside the metal of `slot`"), "{deep}");
    let thin = made("slot.arcl", ("d: 50 mm", "d: 30 mm")).err().unwrap_or_default();
    assert!(thin.contains("`slot.collar` adds nothing: it lies inside the metal of `slot`"), "{thin}");
    Ok(())
}

#[test]
fn a_part_with_a_view_stands_on_a_slanted_face_and_leads_a_row() -> Result<(), String> {
    let slant = made("slant.arcl", ("", ""))?;
    let wall = slant.bodies.iter().find(|body| body.path == "slant");
    let span = wall.and_then(arc_kernel::solid::Body::bounds).ok_or("no wall")?;
    let spot = |far: f64| {
        let at = 60.0 + far / 2.0_f64.sqrt();
        (span.low.x + at, f64::midpoint(span.low.y, span.high.y), span.low.z + at)
    };
    assert!(filled(&slant, "slant.stick", spot(4.0)), "{:?}", spot(4.0));
    assert!(filled(&slant, "slant.stick", spot(-30.0)));
    assert!(!filled(&slant, "slant.stick", spot(6.5)));
    let row = made("row.arcl", ("", ""))?;
    let span = row.bodies.first().and_then(arc_kernel::solid::Body::bounds).ok_or("no row")?;
    assert!((span.high.y - span.low.y - 60.0).abs() < 1e-6, "{span:?}");
    let turned = made("row.arcl", ("join end, seal, front", "join seal, end, front")).err();
    assert_eq!(turned, None);
    Ok(())
}

#[test]
fn a_key_fills_the_slots_of_its_shaft_and_its_hub() -> Result<(), String> {
    let keyed = made("keyed.arcl", ("", ""))?;
    let solid = |path: &str, x: f64, r: f64| {
        [(0.0, r), (0.0, -r), (r, 0.0), (-r, 0.0)]
            .into_iter()
            .filter(|(y, z)| filled(&keyed, path, (x, *y, *z)))
            .count()
    };
    assert_eq!((solid("keyed.axle", 27.0, 16.0), solid("keyed.axle", 55.0, 16.0)), (3, 4));
    assert_eq!((solid("keyed.key", 27.0, 16.0), solid("keyed.key", 55.0, 16.0)), (1, 0));
    assert_eq!((solid("keyed.wheel.body", 27.0, 21.0), solid("keyed.key", 27.0, 21.0)), (3, 1));
    assert_eq!((solid("keyed.axle", 66.0, 17.3), solid("keyed.axle", 70.0, 17.3)), (0, 4));
    assert!(keyed.parts().iter().any(|part| part.name == "Parallel key 10 x 8 x 45"));
    Ok(())
}

#[test]
fn an_option_that_would_do_nothing_is_refused() -> Result<(), String> {
    let post = "    base = block(length: 10 mm, width: 80 mm, height: 80 mm)\n    pin = cylinder(d: 6 mm, length: 5 mm)\n    join pin on";
    let sides = |options: &str| {
        let text = format!("use std.mcad.shape.{{block, cylinder}}\n\npub part Post() {{\n{post} {options}\n}}\n");
        let read = move |name: &str| (name == "post.arcl").then(|| text.clone());
        machine("post.arcl", &read, None).map_err(|err| err.to_string())
    };
    let one = sides("base.end { r = 25 mm }")?;
    assert!((leaves(&one, "pin"), reaches(&one)) == (1, 15.0));
    assert!(filled(&one, "post", (12.0, 25.0, 0.0)) != filled(&one, "post", (12.0, 0.0, 25.0)));
    assert_eq!(leaves(&sides("base.end { grid = [2, 3], step = [30 mm, 20 mm] }")?, "pin"), 6);
    for (options, said) in [
        ("base.end { grid = [2, 3], step = [30 mm, 20 mm], at = 5 mm }", "`at` does nothing beside `grid`"),
        ("base.end { r = 25 mm, count = 3, across = 5 mm }", "`across` does nothing beside `r`"),
        ("base.end { step = [30 mm, 20 mm] }", "`step` does nothing without `grid`"),
        ("base.end { grid = [2, 3] }", "`grid` needs `step`"),
        ("base.top { centred = true, r = 25 mm }", "`r` does nothing beside a side"),
    ] {
        let err = sides(options).err().unwrap_or_default();
        assert!(err.contains(said), "{options}: {err}");
    }
    Ok(())
}

#[test]
fn an_overlap_is_stated_by_true_or_by_the_name_of_the_other_part() -> Result<(), String> {
    let stated = made("press.arcl", ("", ""))?.design;
    assert_eq!(stated.overlaps, [("ov.stud".to_owned(), "ov.plate".to_owned())]);
    let named = made("press.arcl", ("overlap = true", "overlap = plate"))?.design;
    assert_eq!((named.overlaps.len(), named.shared), (0, vec![vec!["ov.stud".to_owned(), "ov.plate".to_owned()]]));
    Ok(())
}
